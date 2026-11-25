use crate::commands::config::Provider;
use crate::commands::github::{PRMetadata, PRReviewComment};
use crate::commands::presets::Preset;
use crate::commands::provider::{build_review_process, normalize_output_line, NormalizedOutput};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

fn existing_comments_section(comments: &[PRReviewComment]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let list = comments
        .iter()
        .map(|c| {
            let body = c.body.split_whitespace().collect::<Vec<_>>().join(" ");
            format!("- {}:{} (@{}): {}", c.path, c.line, c.author, body)
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "\n## Existing Review Comments\n\nOther reviewers already commented on this PR:\n\n{}\n\n\
Do NOT repeat these. If a finding matches an existing comment (same file, same issue), do not write a new finding. \
Instead write one line: `+1 @author on path:line — <one short sentence on how to address it>`. Only report findings that are new.\n\n",
        list
    )
}

fn build_review_prompt(
    pr: &PRMetadata,
    diff: &str,
    preset: &Preset,
    repo_mode: bool,
    context_block: &str,
) -> String {
    let file_instructions = if preset.parse_file_markers {
        pr.files
            .iter()
            .map(|f| {
                format!(
                    "### FILE: {}\nExplain what changed in this file and why. Note any issues, edge cases, or suggestions.",
                    f.path
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    } else {
        String::new()
    };

    let repo_context = if repo_mode {
        ". You have access to the full codebase via Read, Glob, and Grep tools"
    } else {
        ""
    };

    let repo_tool_hint = if repo_mode {
        "Use the codebase tools to read related files (imports, tests, types) for deeper context. If this repo has a `.codegraph/` directory, prefer the `mcp__codegraph__codegraph_explore` tool over Read/Glob/Grep for symbol lookups and call-path tracing — it returns verbatim source plus call paths in one call. Fall back to Read/Glob/Grep if no `.codegraph/` directory exists."
    } else {
        ""
    };

    let result = preset
        .template
        .replace("{{repoContext}}", repo_context)
        .replace("{{title}}", &pr.title)
        .replace("{{author}}", &pr.author)
        .replace("{{fileCount}}", &pr.files.len().to_string())
        .replace("{{additions}}", &pr.additions.to_string())
        .replace("{{deletions}}", &pr.deletions.to_string())
        .replace(
            "{{body}}",
            if pr.body.is_empty() {
                "(No description provided)"
            } else {
                &pr.body
            },
        )
        .replace("{{diff}}", diff)
        .replace("{{fileInstructions}}", &file_instructions)
        .replace("{{repoToolHint}}", repo_tool_hint);

    format!(
        "{}\n{}{}{}",
        result,
        existing_comments_section(&pr.existing_comments),
        context_block,
        crate::commands::presets::reviewer_discipline()
    )
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_review(
    app: AppHandle,
    pr: PRMetadata,
    diff: String,
    provider: Provider,
    model: String,
    preset_id: String,
    worktree_path: Option<String>,
    tab_id: String,
) -> Result<String, String> {
    // Get preset
    let presets = crate::commands::presets::get_all_presets().await?;
    let preset = presets
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("Preset not found: {}", preset_id))?
        .clone();

    let repo_mode = worktree_path.is_some();
    // Context doc is optional: any config or doc failure means no context block.
    let context_block = match crate::commands::config::load_config().await {
        Ok(config) => {
            let res = crate::commands::context_docs::resolve_context(
                &config.context_links,
                &pr.owner,
                &pr.repo,
            );
            for w in &res.warnings {
                eprintln!("context docs: {}", w);
            }
            match (&res.link, &res.doc) {
                (Some(link), Some(doc)) => {
                    crate::commands::context_docs::build_context_block(link, doc)
                }
                _ => String::new(),
            }
        }
        Err(e) => {
            eprintln!("context docs: could not load config: {}", e);
            String::new()
        }
    };
    let prompt = build_review_prompt(&pr, &diff, &preset, repo_mode, &context_block);

    let process = build_review_process(provider, &model, repo_mode);

    // Ensure PATH includes common locations for claude CLI
    let path_env = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let extended_path = format!(
        "{}/.superset/bin:{}/.local/bin:{}/.cargo/bin:/usr/local/bin:/opt/homebrew/bin:{}",
        home, home, home, path_env
    );

    let mut cmd = Command::new(process.program);
    cmd.args(&process.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", &extended_path)
        .env("HOME", &home);

    if provider == Provider::Claude {
        for key in &[
            "CLAUDE_CODE_USE_BEDROCK",
            "AWS_PROFILE",
            "AWS_REGION",
            "AWS_ACCESS_KEY_ID",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_SESSION_TOKEN",
            "ANTHROPIC_API_KEY",
        ] {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
    }

    if let Some(ref cwd) = worktree_path {
        cmd.current_dir(cwd);
    }

    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "Failed to spawn {}: {}. PATH={}",
            process.program, e, extended_path
        )
    })?;

    // Write prompt to stdin then close it
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .map_err(|e| format!("Failed to write prompt: {}", e))?;
        // stdin drops here, closing it
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout".to_string())?;

    let stderr = child.stderr.take();

    // Shared session_id across threads
    // Drain stderr in a separate thread to prevent pipe buffer deadlock
    let _stderr_handle = stderr.map(|se| {
        std::thread::spawn(move || {
            let reader = BufReader::new(se);
            let mut output = String::new();
            for line in reader.lines() {
                if let Ok(l) = line {
                    output.push_str(&l);
                    output.push('\n');
                }
            }
            output
        })
    });

    // Spawn a background thread to read stdout and emit Tauri events
    let app_clone = app.clone();
    let tab_id_clone = tab_id.clone();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let line = match line {
                Ok(l) => l,
                Err(_) => break,
            };

            if line.trim().is_empty() {
                continue;
            }

            // Non-JSON lines from claude (errors, login prompts) — emit as chunks so user sees them
            if !line.starts_with('{') {
                let _ = app_clone.emit(
                    "review-chunk",
                    serde_json::json!({ "tabId": tab_id_clone, "text": line }),
                );
                continue;
            }

            for output in normalize_output_line(provider, &line) {
                match output {
                    NormalizedOutput::Chunk(text) => {
                        let _ = app_clone.emit(
                            "review-chunk",
                            serde_json::json!({ "tabId": tab_id_clone, "text": text }),
                        );
                    }
                    NormalizedOutput::SessionId(session_id) => {
                        let _ = app_clone.emit(
                            "review-session-id",
                            serde_json::json!({ "tabId": tab_id_clone, "sessionId": session_id }),
                        );
                    }
                    NormalizedOutput::Cost(cost) => {
                        let _ = app_clone.emit(
                            "review-cost",
                            serde_json::json!({ "tabId": tab_id_clone, "costUsd": cost }),
                        );
                    }
                }
            }
        }

        // Wait for the claude process to finish
        let _ = child.wait();
        let _ = app_clone.emit(
            "review-complete",
            serde_json::json!({ "tabId": tab_id_clone }),
        );

        // Task 19: Send native notification when review is complete
        let _ = app_clone
            .notification()
            .builder()
            .title("Review Complete")
            .body("Your PR review is ready")
            .show();
    });

    // Return immediately — session ID is delivered via the review-session-id event
    // The frontend listens for this event and updates sessionId in context
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::build_review_prompt;
    use crate::commands::config::Provider;
    use crate::commands::github::PRMetadata;
    use crate::commands::presets::{reviewer_discipline, Preset};
    use crate::commands::provider::{
        build_review_process, normalize_output_line, NormalizedOutput,
    };

    fn sample_pr() -> PRMetadata {
        serde_json::from_value(serde_json::json!({
            "owner": "o", "repo": "r", "number": 1, "title": "T", "body": "B",
            "author": "a", "baseRef": "main", "headRef": "f", "headSha": "abc",
            "additions": 1, "deletions": 2, "files": []
        }))
        .unwrap()
    }

    fn sample_preset() -> Preset {
        Preset {
            id: "p".into(),
            name: "p".into(),
            description: "".into(),
            template: "Review {{title}} by {{author}}\n{{diff}}".into(),
            built_in: false,
            parse_file_markers: false,
        }
    }

    #[test]
    fn prompt_with_empty_context_block_matches_previous_output() {
        let pr = sample_pr();
        let got = build_review_prompt(&pr, "DIFF", &sample_preset(), false, "");
        let expected = format!("Review T by a\nDIFF\n{}", reviewer_discipline());
        assert_eq!(got, expected);
    }

    #[test]
    fn prompt_includes_context_block_before_discipline() {
        let pr = sample_pr();
        let block = "\n## Project Context\nXYZ-BLOCK\n";
        let got = build_review_prompt(&pr, "DIFF", &sample_preset(), false, block);
        let b = got.find("XYZ-BLOCK").expect("block present");
        let d = got.find(&reviewer_discipline()).expect("discipline present");
        assert!(b < d);
    }

    #[test]
    fn codex_review_process_uses_json_model_and_stdin_prompt() {
        let process = build_review_process(Provider::Codex, "openai.gpt-5.6-terra", true);

        assert_eq!(process.program, "codex");
        assert_eq!(
            process.args,
            vec![
                "exec",
                "--json",
                "--model",
                "openai.gpt-5.6-terra",
                "--sandbox",
                "read-only",
                "--skip-git-repo-check",
                "-",
            ]
        );
    }

    #[test]
    fn codex_jsonl_normalizes_thread_message_and_usage_events() {
        assert_eq!(
            normalize_output_line(
                Provider::Codex,
                r#"{"type":"thread.started","thread_id":"thread-123"}"#,
            ),
            vec![NormalizedOutput::SessionId("thread-123".to_string())],
        );
        assert_eq!(
            normalize_output_line(
                Provider::Codex,
                r#"{"type":"item.completed","item":{"type":"agent_message","text":"Review finding"}}"#,
            ),
            vec![NormalizedOutput::Chunk("Review finding".to_string())],
        );
        assert_eq!(
            normalize_output_line(
                Provider::Codex,
                r#"{"type":"turn.completed","usage":{"input_tokens":40,"output_tokens":2}}"#,
            ),
            Vec::<NormalizedOutput>::new(),
        );
        assert_eq!(
            normalize_output_line(
                Provider::Codex,
                r#"{"type":"error","message":"Codex authentication required"}"#,
            ),
            vec![NormalizedOutput::Chunk(
                "Codex authentication required".to_string()
            )],
        );
    }
}
