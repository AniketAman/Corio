use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

pub const MAX_DIFF_BYTES: usize = 150_000;
pub const MAX_ITEMS: usize = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FocusTier {
    High,
    Medium,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusItem {
    pub file: String,
    pub start: u32,
    pub end: u32,
    pub tier: FocusTier,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct NumberedDiff {
    pub text: String,
    pub added: HashMap<String, BTreeSet<u32>>,
    pub skipped: Vec<String>,
}

struct FileSection {
    path: String,
    deleted: bool,
    binary: bool,
    hunk_lines: Vec<String>,
}

fn split_sections(diff: &str) -> Vec<FileSection> {
    let mut sections: Vec<FileSection> = Vec::new();
    let mut in_hunk = false;
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            let path = rest.rsplit_once(" b/").map(|(_, p)| p).unwrap_or(rest);
            sections.push(FileSection {
                path: path.to_string(),
                deleted: false,
                binary: false,
                hunk_lines: Vec::new(),
            });
            in_hunk = false;
            continue;
        }
        let Some(section) = sections.last_mut() else {
            continue;
        };
        if line.starts_with("@@") {
            in_hunk = true;
        }
        if in_hunk {
            section.hunk_lines.push(line.to_string());
        } else if let Some(target) = line.strip_prefix("+++ ") {
            if target.trim() == "/dev/null" {
                section.deleted = true;
            } else {
                let target = target.trim();
                section.path = target.strip_prefix("b/").unwrap_or(target).to_string();
            }
        } else if line.starts_with("Binary files") {
            section.binary = true;
        }
    }
    sections
}

fn should_skip(section: &FileSection) -> bool {
    if section.deleted || section.binary {
        return true;
    }
    let path = section.path.as_str();
    let name = path.rsplit('/').next().unwrap_or(path);
    const LOCKFILES: [&str; 5] = [
        "package-lock.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "Cargo.lock",
        "go.sum",
    ];
    LOCKFILES.contains(&name)
        || name.ends_with(".lock")
        || name.ends_with(".min.js")
        || name.ends_with(".min.css")
        || path.starts_with("dist/")
        || path.contains("/dist/")
}

fn render_section(section: &FileSection) -> (String, BTreeSet<u32>) {
    let hunk_header = regex::Regex::new(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@").unwrap();
    let mut text = format!("=== {} ===\n", section.path);
    let mut added = BTreeSet::new();
    let mut new_line: u32 = 0;
    for line in &section.hunk_lines {
        if line.starts_with("@@") {
            new_line = hunk_header
                .captures(line)
                .and_then(|c| c[1].parse().ok())
                .unwrap_or(0);
            text.push_str(line);
            text.push('\n');
            continue;
        }
        if new_line == 0 {
            continue;
        }
        if let Some(code) = line.strip_prefix('+') {
            added.insert(new_line);
            text.push_str(&format!("{new_line}+ {code}\n"));
            new_line += 1;
        } else if let Some(code) = line.strip_prefix('-') {
            text.push_str(&format!("-  {code}\n"));
        } else if line.starts_with('\\') {
            // "\ No newline at end of file": not a content line.
        } else {
            let code = line.strip_prefix(' ').unwrap_or(line);
            text.push_str(&format!("{new_line}  {code}\n"));
            new_line += 1;
        }
    }
    (text, added)
}

/// Renders a unified diff for the model: every new-file line carries its line
/// number, removed lines stay visible without one. Files that cannot hold
/// implementation (deleted, binary, lockfiles, generated) and files past the
/// size cap are listed in `skipped`. `added` holds the added line numbers per file.
pub fn number_diff(diff: &str, max_bytes: usize) -> NumberedDiff {
    let mut out = NumberedDiff::default();
    for section in split_sections(diff) {
        if should_skip(&section) {
            out.skipped.push(section.path);
            continue;
        }
        let (rendered, added) = render_section(&section);
        if out.text.len() + rendered.len() > max_bytes {
            out.skipped.push(section.path);
            continue;
        }
        out.text.push_str(&rendered);
        if !added.is_empty() {
            out.added.insert(section.path, added);
        }
    }
    out
}

pub fn build_focus_prompt(
    title: &str,
    body: &str,
    review_text: &str,
    numbered_diff: &str,
) -> String {
    let body = if body.trim().is_empty() {
        "(No description provided)"
    } else {
        body
    };
    format!(
        r#"You help a reviewer who does not know this codebase. Pick the added code that deserves the most attention: where the real implementation and behaviour change happen.

Skip declarations, interfaces, type definitions, imports, renames, formatting and boilerplate. Small changes in error handling, auth, concurrency, money or data paths are important even when they are short.

PR title: {title}

PR description:
{body}

Review of this PR (use it as your understanding of the intent):
{review_text}

Numbered diff. Lines marked `N+` are added at new-file line N. Lines marked `N ` are unchanged context. Lines marked `-` were removed and have no number. Each file starts with `=== path ===`.
{numbered_diff}

Return ONLY a JSON array, no prose, no markdown. Each element:
{{"file": "<path exactly as in the === header>", "start": <first added line number>, "end": <last added line number>, "tier": "high" | "medium", "reason": "<one short line: why this matters>"}}

Rules:
- "high" = the core change; "medium" = important supporting logic.
- Use only line numbers of lines marked `N+`.
- At most {max} elements, most important first. Return [] if nothing needs special attention."#,
        max = MAX_ITEMS
    )
}

fn item_from_value(value: &serde_json::Value) -> Option<FocusItem> {
    let line = |key: &str| -> Option<u32> {
        let v = &value[key];
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u64))
            .and_then(|n| u32::try_from(n).ok())
    };
    let tier = match value["tier"].as_str()?.trim().to_lowercase().as_str() {
        "high" => FocusTier::High,
        "medium" => FocusTier::Medium,
        _ => return None,
    };
    Some(FocusItem {
        file: value["file"].as_str()?.to_string(),
        start: line("start")?,
        end: line("end")?,
        tier,
        reason: value["reason"].as_str().unwrap_or("").to_string(),
    })
}

fn items_from_json(text: &str) -> Option<Vec<FocusItem>> {
    let values = serde_json::from_str::<Vec<serde_json::Value>>(text).ok()?;
    Some(values.iter().filter_map(item_from_value).collect())
}

/// Reads the model answer: a JSON array, optionally wrapped in prose or a code fence.
/// A bad element is dropped; the good ones stay.
pub fn parse_focus_items(raw: &str) -> Option<Vec<FocusItem>> {
    let raw = raw.trim();
    if let Some(items) = items_from_json(raw) {
        return Some(items);
    }
    let starts: Vec<usize> = raw.match_indices('[').map(|(i, _)| i).collect();
    let ends: Vec<usize> = raw.match_indices(']').map(|(i, _)| i).collect();
    for &start in &starts {
        for &end in ends.iter().rev() {
            if end > start {
                if let Some(items) = items_from_json(&raw[start..=end]) {
                    return Some(items);
                }
            }
        }
    }
    None
}

fn resolve_file(raw: &str, added: &HashMap<String, BTreeSet<u32>>) -> Option<String> {
    let cleaned = raw.trim().trim_matches(|c| c == '`' || c == '"' || c == '\'');
    let candidates = [
        Some(cleaned),
        cleaned.strip_prefix("./"),
        cleaned.strip_prefix("a/"),
        cleaned.strip_prefix("b/"),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|c| added.contains_key(*c))
        .map(|c| c.to_string())
}

/// Keeps only added lines of known files. A range over gaps splits into runs.
/// High items come first; at most `max` are returned.
pub fn clamp_items(
    items: Vec<FocusItem>,
    added: &HashMap<String, BTreeSet<u32>>,
    max: usize,
) -> Vec<FocusItem> {
    let mut out: Vec<FocusItem> = Vec::new();
    for it in items {
        let Some(file) = resolve_file(&it.file, added) else {
            continue;
        };
        let (lo, hi) = if it.start <= it.end {
            (it.start, it.end)
        } else {
            (it.end, it.start)
        };
        let mut run: Option<(u32, u32)> = None;
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &line in added[&file].range(lo..=hi) {
            run = match run {
                Some((s, e)) if line == e + 1 => Some((s, line)),
                Some(done) => {
                    runs.push(done);
                    Some((line, line))
                }
                None => Some((line, line)),
            };
        }
        runs.extend(run);
        for (s, e) in runs {
            out.push(FocusItem {
                file: file.clone(),
                start: s,
                end: e,
                tier: it.tier,
                reason: it.reason.clone(),
            });
        }
    }
    out.sort_by_key(|i| i.tier != FocusTier::High);
    out.truncate(max);
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusResult {
    pub items: Vec<FocusItem>,
    pub skipped_files: Vec<String>,
}

/// FNV-1a 64-bit, 16 hex chars. `DefaultHasher` is not stable across Rust versions.
pub fn stable_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn focus_cache_filename(
    owner: &str,
    repo: &str,
    number: u32,
    sha: &str,
    model: &str,
    review_hash: &str,
) -> String {
    let short_sha = if sha.len() >= 7 { &sha[..7] } else { sha };
    format!("focus-{owner}-{repo}-{number}-{short_sha}-{model}-{review_hash}.json")
}

/// CLI `--model` value for a Focus model setting. `haiku` is pinned to 5.5
/// because the CLI alias resolves to 4.5. Other aliases pass through.
pub fn focus_model_arg(alias: &str) -> String {
    match alias {
        "haiku" => crate::commands::config::HAIKU_MODEL_ID.to_string(),
        other => other.to_string(),
    }
}

const ALLOWED_FOCUS_MODELS: [&str; 3] = ["haiku", "sonnet", "opus"];

fn run_claude_once(prompt: &str, model: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let path_env = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let extended_path = format!(
        "{}/.superset/bin:{}/.local/bin:{}/.cargo/bin:/usr/local/bin:/opt/homebrew/bin:{}",
        home, home, home, path_env
    );

    let mut cmd = Command::new("claude");
    cmd.args(["-p", "--model", model, "--output-format", "json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", &extended_path)
        .env("HOME", &home);
    for key in [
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

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn claude: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(prompt.as_bytes())
            .map_err(|e| format!("Failed to write prompt: {}", e))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed to read output: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Claude exited with code: {:?}. {}",
            output.status.code(),
            stderr
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let text = match serde_json::from_str::<serde_json::Value>(&stdout) {
        Ok(v) => v["result"].as_str().map(|s| s.to_string()),
        Err(_) => None,
    };
    Ok(text.unwrap_or(stdout))
}

/// Picks the most important added line ranges of a finished review.
/// Uses the Claude CLI like `convert_to_a2ui`; results are cached on disk.
#[tauri::command]
pub async fn run_focus(
    pr: crate::commands::github::PRMetadata,
    diff: String,
    review_text: String,
    focus_model: String,
    force: bool,
) -> Result<FocusResult, String> {
    if !ALLOWED_FOCUS_MODELS.contains(&focus_model.as_str()) {
        return Err(format!("Unknown focus model: {}", focus_model));
    }
    // Context doc sections have their own panel; keep them out of the prompt.
    let review_text = super::context_docs::parse_context_sections(&review_text).rest;

    let model_arg = focus_model_arg(&focus_model);
    let cache_path = crate::services::paths::cache_dir().join(focus_cache_filename(
        &pr.owner,
        &pr.repo,
        pr.number,
        &pr.head_sha,
        &model_arg,
        &stable_hash(&review_text),
    ));
    if !force {
        if let Ok(content) = std::fs::read_to_string(&cache_path) {
            if let Ok(cached) = serde_json::from_str::<FocusResult>(&content) {
                return Ok(cached);
            }
        }
    }

    let numbered = number_diff(&diff, MAX_DIFF_BYTES);
    if numbered.added.is_empty() {
        return Ok(FocusResult {
            items: Vec::new(),
            skipped_files: numbered.skipped,
        });
    }
    let prompt = build_focus_prompt(&pr.title, &pr.body, &review_text, &numbered.text);

    let raw = tauri::async_runtime::spawn_blocking(move || run_claude_once(&prompt, &model_arg))
        .await
        .map_err(|e| format!("Focus task failed: {}", e))??;

    let items = parse_focus_items(&raw).ok_or_else(|| "Focus answer could not be parsed".to_string())?;
    let result = FocusResult {
        items: clamp_items(items, &numbered.added, MAX_ITEMS),
        skipped_files: numbered.skipped,
    };

    if let Ok(content) = serde_json::to_string(&result) {
        let _ = std::fs::write(&cache_path, content);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_model_arg_maps_haiku_to_5_5_and_passes_others() {
        assert_eq!(
            focus_model_arg("haiku"),
            "global.anthropic.claude-haiku-5-5"
        );
        assert_eq!(focus_model_arg("sonnet"), "sonnet");
        assert_eq!(focus_model_arg("opus"), "opus");
    }

    #[test]
    fn focus_cache_filename_includes_all_key_parts() {
        assert_eq!(
            focus_cache_filename("acme", "widget", 42, "abcdef123", "haiku", "00ff00ff00ff00ff"),
            "focus-acme-widget-42-abcdef1-haiku-00ff00ff00ff00ff.json"
        );
    }

    #[test]
    fn stable_hash_is_deterministic_and_differs_by_input() {
        assert_eq!(stable_hash("review one"), stable_hash("review one"));
        assert_ne!(stable_hash("review one"), stable_hash("review two"));
        assert_eq!(stable_hash("review one").len(), 16);
        // FNV-1a 64 of the empty string is the offset basis.
        assert_eq!(stable_hash(""), "cbf29ce484222325");
    }

    fn set(lines: &[u32]) -> BTreeSet<u32> {
        lines.iter().copied().collect()
    }

    fn item(file: &str, start: u32, end: u32, tier: FocusTier) -> FocusItem {
        FocusItem {
            file: file.to_string(),
            start,
            end,
            tier,
            reason: "r".to_string(),
        }
    }

    #[test]
    fn number_diff_numbers_added_and_context_lines() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -10,3 +10,4 @@\n ctx\n+added\n-gone\n tail\n";
        let n = number_diff(diff, MAX_DIFF_BYTES);
        assert_eq!(n.added["src/a.rs"], set(&[11]));
        assert!(n.text.contains("11+ added"), "{}", n.text);
        assert!(n.text.contains("10  ctx"), "{}", n.text);
        assert!(n.text.contains("12  tail"), "{}", n.text);
        assert!(n.text.contains("-  gone"), "{}", n.text);
    }

    #[test]
    fn number_diff_skips_deleted_binary_lockfile_and_generated() {
        let diff = "diff --git a/old.rs b/old.rs\ndeleted file mode 100644\n--- a/old.rs\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-x\n\
diff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ\n\
diff --git a/Cargo.lock b/Cargo.lock\n--- a/Cargo.lock\n+++ b/Cargo.lock\n@@ -1,1 +1,2 @@\n a\n+b\n\
diff --git a/app.min.js b/app.min.js\n--- a/app.min.js\n+++ b/app.min.js\n@@ -1,1 +1,1 @@\n-a\n+b\n\
diff --git a/src/ok.rs b/src/ok.rs\n--- a/src/ok.rs\n+++ b/src/ok.rs\n@@ -1,1 +1,2 @@\n a\n+b\n";
        let n = number_diff(diff, MAX_DIFF_BYTES);
        let mut skipped = n.skipped.clone();
        skipped.sort();
        assert_eq!(skipped, vec!["Cargo.lock", "app.min.js", "img.png", "old.rs"]);
        assert_eq!(n.added.keys().collect::<Vec<_>>(), vec!["src/ok.rs"]);
    }

    #[test]
    fn number_diff_ignores_no_newline_marker() {
        let diff = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1,1 +1,2 @@\n a\n+b\n\\ No newline at end of file\n+c\n";
        let n = number_diff(diff, MAX_DIFF_BYTES);
        assert_eq!(n.added["a.txt"], set(&[2, 3]));
        assert!(!n.text.contains("No newline"), "{}", n.text);
    }

    #[test]
    fn number_diff_stops_at_size_cap() {
        let one = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,1 +1,2 @@\n a\n+b\n";
        let two = "diff --git a/b.rs b/b.rs\n--- a/b.rs\n+++ b/b.rs\n@@ -1,1 +1,2 @@\n a\n+b\n";
        let diff = format!("{one}{two}");
        let first_only = number_diff(one, MAX_DIFF_BYTES).text.len();
        let n = number_diff(&diff, first_only + 5);
        assert!(n.added.contains_key("a.rs"));
        assert!(!n.added.contains_key("b.rs"));
        assert_eq!(n.skipped, vec!["b.rs"]);
    }

    const ONE: &str = r#"[{"file":"src/a.rs","start":11,"end":12,"tier":"high","reason":"core logic"}]"#;

    #[test]
    fn parse_accepts_fence_prose_and_empty() {
        let expected = vec![item_with_reason("src/a.rs", 11, 12, FocusTier::High, "core logic")];
        assert_eq!(parse_focus_items(ONE), Some(expected.clone()));
        assert_eq!(
            parse_focus_items(&format!("```json\n{ONE}\n```")),
            Some(expected.clone())
        );
        assert_eq!(
            parse_focus_items(&format!("Here you go:\n{ONE}\nHope it helps")),
            Some(expected)
        );
        assert_eq!(parse_focus_items("[]"), Some(vec![]));
        assert_eq!(parse_focus_items("no json here"), None);
    }

    fn item_with_reason(file: &str, start: u32, end: u32, tier: FocusTier, reason: &str) -> FocusItem {
        FocusItem {
            reason: reason.to_string(),
            ..item(file, start, end, tier)
        }
    }


    #[test]
    fn parse_keeps_good_items_when_some_are_bad() {
        let raw = r#"[
            {"file":"a.rs","start":1,"end":2,"tier":"high","reason":"x"},
            {"file":"a.rs","start":3,"end":3,"tier":"High","reason":"y"},
            {"file":"a.rs","start":4,"end":4,"tier":"low","reason":"z"},
            {"file":"a.rs","start":5,"end":5,"tier":"medium"},
            {"file":"a.rs","start":"6","end":6,"tier":"high","reason":"w"}
        ]"#;
        assert_eq!(
            parse_focus_items(raw),
            Some(vec![
                item_with_reason("a.rs", 1, 2, FocusTier::High, "x"),
                item_with_reason("a.rs", 3, 3, FocusTier::High, "y"),
                item_with_reason("a.rs", 5, 5, FocusTier::Medium, ""),
            ])
        );
        assert_eq!(parse_focus_items(r#"[{"foo":1}]"#), Some(vec![]));
    }

    #[test]
    fn parse_survives_brackets_after_the_array() {
        let raw = format!("{ONE}\nSee [1] for details");
        assert_eq!(parse_focus_items(&raw).map(|v| v.len()), Some(1));
    }

    #[test]
    fn number_diff_keeps_top_level_b_directory() {
        let diff = "diff --git a/b/main.rs b/b/main.rs\n--- a/b/main.rs\n+++ b/b/main.rs\n@@ -1,1 +1,2 @@\n a\n+b\n";
        let n = number_diff(diff, MAX_DIFF_BYTES);
        assert_eq!(n.added.keys().collect::<Vec<_>>(), vec!["b/main.rs"]);
    }

    #[test]
    fn number_diff_skips_a_first_file_over_the_cap() {
        let diff = "diff --git a/big.rs b/big.rs\n--- a/big.rs\n+++ b/big.rs\n@@ -1,1 +1,3 @@\n a\n+bbbbbbbbbbbbbbbbbbbb\n+cccccccccccccccccccc\n";
        let n = number_diff(diff, 20);
        assert!(n.text.is_empty());
        assert!(n.added.is_empty());
        assert_eq!(n.skipped, vec!["big.rs"]);
    }

    #[test]
    fn clamp_normalises_paths() {
        let mut added = HashMap::new();
        added.insert("src/a.rs".to_string(), set(&[11]));
        for raw in ["b/src/a.rs", "./src/a.rs", "`src/a.rs`", "a/src/a.rs"] {
            let out = clamp_items(vec![item(raw, 11, 11, FocusTier::High)], &added, MAX_ITEMS);
            assert_eq!(out.len(), 1, "path {raw}");
            assert_eq!(out[0].file, "src/a.rs");
        }
    }

    #[test]
    fn clamp_swaps_and_trims_to_added_lines() {
        let mut added = HashMap::new();
        added.insert("src/a.rs".to_string(), set(&[11, 12, 15]));
        let out = clamp_items(vec![item("src/a.rs", 16, 10, FocusTier::High)], &added, MAX_ITEMS);
        assert_eq!(
            out,
            vec![
                item("src/a.rs", 11, 12, FocusTier::High),
                item("src/a.rs", 15, 15, FocusTier::High),
            ]
        );
    }

    #[test]
    fn clamp_drops_unknown_files_and_caps_count() {
        let mut added = HashMap::new();
        added.insert("src/a.rs".to_string(), (1..=40).collect::<BTreeSet<u32>>());
        let mut items = vec![item("nope.rs", 1, 1, FocusTier::High)];
        for i in 0..20u32 {
            let tier = if i < 10 { FocusTier::Medium } else { FocusTier::High };
            items.push(item("src/a.rs", 2 * i + 1, 2 * i + 1, tier));
        }
        let out = clamp_items(items, &added, 15);
        assert_eq!(out.len(), 15);
        assert!(out.iter().all(|i| i.file == "src/a.rs"));
        assert!(out[..10].iter().all(|i| i.tier == FocusTier::High));
        assert!(out[10..].iter().all(|i| i.tier == FocusTier::Medium));
    }

    #[test]
    fn prompt_contains_inputs_and_importance_rule() {
        let p = build_focus_prompt("My title", "My body", "My review", "11+ added");
        for part in ["My title", "My body", "My review", "11+ added"] {
            assert!(p.contains(part), "missing {part}");
        }
        assert!(p.contains("error handling"));
        assert!(p.contains("concurrency"));
    }
}
