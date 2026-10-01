use crate::commands::config::Provider;
use crate::commands::github::PRMetadata;
use crate::commands::provider::{
    build_chat_process, build_review_process, normalize_output_line, NormalizedOutput,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub async fn send_chat_message(
    app: AppHandle,
    question: String,
    session_id: String,
    provider: Provider,
    model: String,
    worktree_path: Option<String>,
    tab_id: String,
) -> Result<(), String> {
    let process = build_chat_process(provider, &model, &session_id, worktree_path.is_some());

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

    // Write question to stdin
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(question.as_bytes())
            .map_err(|e| format!("Failed to write question: {}", e))?;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout".to_string())?;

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

            for output in normalize_output_line(provider, &line) {
                if let NormalizedOutput::Chunk(text) = output {
                    let _ = app_clone.emit(
                        "chat-chunk",
                        serde_json::json!({ "tabId": tab_id_clone, "text": text }),
                    );
                }
            }
        }

        let _ = child.wait();
        let _ = app_clone.emit(
            "chat-complete",
            serde_json::json!({ "tabId": tab_id_clone }),
        );
    });

    Ok(())
}

fn build_chat_seed_prompt(pr: &PRMetadata, diff: &str, review_text: &str) -> String {
    format!(
        "You are helping a reader understand a GitHub PR. Below are the PR details, its diff, and \
the review already produced for it. The reader will now ask follow-up questions: answer them using \
this review as context, and read the repository files when you need more detail.\n\n\
## PR\n- **Title:** {}\n- **Author:** {}\n- **Branch:** {} -> {}\n\n\
## Description\n{}\n\n## Diff\n{}\n\n## Review\n{}\n\n\
Reply with only the word: Ready.",
        pr.title,
        pr.author,
        pr.head_ref,
        pr.base_ref,
        if pr.body.is_empty() { "(No description provided)" } else { &pr.body },
        diff,
        review_text
    )
}

/// Creates a chat session seeded with the review the user is looking at (used
/// when the review came from the cache, so no session exists). Emits
/// `review-session-id` and `review-complete` for the tab, but no chunks, so
/// the setup reply never shows up in the UI.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_chat_session(
    app: AppHandle,
    pr: PRMetadata,
    diff: String,
    review_text: String,
    provider: Provider,
    model: String,
    worktree_path: Option<String>,
    tab_id: String,
) -> Result<(), String> {
    let prompt = build_chat_seed_prompt(&pr, &diff, &review_text);
    let process = build_review_process(provider, &model, worktree_path.is_some());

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
        .stderr(Stdio::null())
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

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .map_err(|e| format!("Failed to write prompt: {}", e))?;
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Failed to capture stdout".to_string())?;

    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            for output in normalize_output_line(provider, &line) {
                if let NormalizedOutput::SessionId(session_id) = output {
                    let _ = app.emit(
                        "review-session-id",
                        serde_json::json!({ "tabId": tab_id, "sessionId": session_id }),
                    );
                }
            }
        }

        let _ = child.wait();
        let _ = app.emit("review-complete", serde_json::json!({ "tabId": tab_id }));
    });

    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::commands::config::Provider;
    use crate::commands::provider::build_chat_process;

    #[test]
    fn seed_prompt_contains_pr_diff_and_review() {
        let pr = crate::commands::github::PRMetadata {
            owner: "o".into(),
            repo: "r".into(),
            number: 1,
            title: "Add thing".into(),
            body: String::new(),
            author: "alice".into(),
            base_ref: "main".into(),
            head_ref: "feat".into(),
            head_sha: "abc".into(),
            additions: 1,
            deletions: 0,
            files: vec![],
            reviewers: vec![],
            approvers: vec![],
            changes_requesters: vec![],
            existing_comments: vec![],
        };
        let prompt = super::build_chat_seed_prompt(&pr, "DIFF_TEXT", "REVIEW_TEXT");
        assert!(prompt.contains("Add thing"));
        assert!(prompt.contains("DIFF_TEXT"));
        assert!(prompt.contains("REVIEW_TEXT"));
        assert!(prompt.contains("(No description provided)"));
        assert!(prompt.ends_with("Reply with only the word: Ready."));
    }

    #[test]
    fn codex_chat_process_resumes_session_with_json_model_and_stdin_prompt() {
        let process =
            build_chat_process(Provider::Codex, "openai.gpt-5.6-terra", "thread-123", true);

        assert_eq!(process.program, "codex");
        assert_eq!(
            process.args,
            vec![
                "exec",
                "resume",
                "thread-123",
                "--json",
                "--model",
                "openai.gpt-5.6-terra",
                "-",
            ]
        );
    }
}
