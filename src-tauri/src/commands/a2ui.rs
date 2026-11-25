use std::process::{Command, Stdio};
use std::io::Write;

const A2UI_PROMPT: &str = r#"Turn the code review below into an A2UI surface that a React app renders.

Return ONLY a JSON array of messages. No prose, no markdown fence. The array has exactly these two messages, in this order:

1. {"version":"v0.9","createSurface":{"surfaceId":"review"}}
2. {"version":"v0.9","updateComponents":{"surfaceId":"review","components":[ ...components... ]}}

Each component is a flat object: {"id": "<unique string>", "component": "<Name>", "parentId": "<id of its parent>", ...props}.
The first component has id "root" and no parentId. Every other component has a parentId. Children render in array order.

Allowed components and their props. Use only these names:
- Column: layout, children stacked. Props: gap (e.g. "3").
- Row: layout, children side by side. Props: gap, align ("center").
- Text: props text, variant ("heading" | "caption" | "code").
- Badge: props text, variant ("default" | "success" | "danger" | "warning" | "info").
- Divider: no props.
- SummaryStatsRow: props stats = [{"label": "Files", "value": 4, "variant": "default" | "success" | "danger" | "warning" | "info"}].
- SeverityGauge: props score (0-100, 100 = healthy PR, low = risky), label.
- InteractiveCard: one finding. Props title, severity ("critical" | "high" | "medium" | "low" | "info"), fileLine (e.g. "src/a.rs:10"). Its children (Text components with parentId = the card id) hold the explanation.
- CollapsibleSection: props title, defaultOpen (true | false). Children hold the content.

Layout to produce:
- root Column.
- A SummaryStatsRow with the key counts of the review.
- A SeverityGauge for the overall risk.
- One InteractiveCard per finding, most severe first, inside a CollapsibleSection titled by group.
- A closing Text with the verdict or summary, if the review has one.

Example of message 2 (shape only):
{"version":"v0.9","updateComponents":{"surfaceId":"review","components":[
 {"id":"root","component":"Column","gap":"3"},
 {"id":"stats","component":"SummaryStatsRow","parentId":"root","stats":[{"label":"Issues","value":2,"variant":"warning"}]},
 {"id":"gauge","component":"SeverityGauge","parentId":"root","score":60,"label":"Risk"},
 {"id":"f1","component":"InteractiveCard","parentId":"root","title":"Missing null check","severity":"high","fileLine":"src/a.rs:10"},
 {"id":"f1-text","component":"Text","parentId":"f1","text":"The value can be null when the cache is cold."}
]}}

Review text:
{{REVIEW}}"#;

fn build_a2ui_prompt(review_text: &str) -> String {
    A2UI_PROMPT.replace("{{REVIEW}}", review_text)
}

/// The client renders only `updateComponents` messages. Anything else (for example
/// a plain list of findings) would render as an empty panel with no error.
fn validate_a2ui_payload(payload: &[serde_json::Value]) -> Result<(), String> {
    let valid_components = payload
        .iter()
        .filter_map(|msg| msg["updateComponents"]["components"].as_array())
        .flatten()
        .filter(|c| {
            c["id"].as_str().is_some_and(|s| !s.is_empty())
                && c["component"].as_str().is_some_and(|s| !s.is_empty())
        })
        .count();
    if valid_components == 0 {
        return Err("A2UI answer has no usable updateComponents message".to_string());
    }
    Ok(())
}

fn fix_a2ui_payload(raw: &str) -> Option<Vec<serde_json::Value>> {
    // Try direct parse
    if let Ok(payload) = serde_json::from_str::<Vec<serde_json::Value>>(raw) {
        return Some(payload);
    }

    // Try extracting from markdown code block
    if let Some(start) = raw.find("```json") {
        let after_marker = &raw[start + 7..];
        if let Some(end) = after_marker.find("```") {
            let json_str = &after_marker[..end];
            if let Ok(payload) = serde_json::from_str::<Vec<serde_json::Value>>(json_str.trim()) {
                return Some(payload);
            }
        }
    }

    // Try extracting any JSON array
    if let Some(start) = raw.find('[') {
        if let Some(end) = raw.rfind(']') {
            let json_str = &raw[start..=end];
            if let Ok(payload) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                return Some(payload);
            }
        }
    }

    None
}

#[tauri::command]
pub async fn convert_to_a2ui(review_text: String) -> Result<Vec<serde_json::Value>, String> {
    // Context sections are shown in their own panel; keep them out of the A2UI input.
    let review_text = super::context_docs::parse_context_sections(&review_text).rest;
    let prompt = build_a2ui_prompt(&review_text);

    let path_env = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let extended_path = format!("{}/.superset/bin:{}/.local/bin:{}/.cargo/bin:/usr/local/bin:/opt/homebrew/bin:{}", home, home, home, path_env);

    let mut cmd = Command::new("claude");
    cmd.args(&["-p", "--model", super::config::HAIKU_MODEL_ID, "--output-format", "json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", &extended_path)
        .env("HOME", &home);

    for key in &["CLAUDE_CODE_USE_BEDROCK", "AWS_PROFILE", "AWS_REGION", "AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN", "ANTHROPIC_API_KEY"] {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }

    let mut child = cmd.spawn()
        .map_err(|e| format!("Failed to spawn claude: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(prompt.as_bytes())
            .map_err(|e| format!("Failed to write prompt: {}", e))?;
    }

    let output = child.wait_with_output()
        .map_err(|e| format!("Failed to read output: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Claude exited with code: {:?}. {}", output.status.code(), stderr));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    // Try to extract result from JSON wrapper
    let raw_text = if let Ok(response) = serde_json::from_str::<serde_json::Value>(&stdout) {
        if let Some(result) = response["result"].as_str() {
            result.to_string()
        } else if let Some(content) = response["content"].as_array() {
            content.iter()
                .find(|b| b["type"] == "text")
                .and_then(|b| b["text"].as_str())
                .unwrap_or(&stdout)
                .to_string()
        } else {
            stdout
        }
    } else {
        stdout
    };

    let payload = fix_a2ui_payload(&raw_text)
        .ok_or_else(|| "Failed to parse A2UI payload from Claude response".to_string())?;
    validate_a2ui_payload(&payload)?;
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn good() -> Vec<serde_json::Value> {
        vec![
            json!({"version":"v0.9","createSurface":{"surfaceId":"review"}}),
            json!({"version":"v0.9","updateComponents":{"surfaceId":"review","components":[
                {"id":"root","component":"Column"},
                {"id":"t1","component":"Text","parentId":"root","text":"Hi"}
            ]}}),
        ]
    }

    #[test]
    fn prompt_describes_message_format_and_components() {
        let p = build_a2ui_prompt("REVIEW BODY");
        assert!(p.contains("REVIEW BODY"));
        for part in [
            "updateComponents",
            "parentId",
            "surfaceId",
            "SummaryStatsRow",
            "SeverityGauge",
            "InteractiveCard",
            "CollapsibleSection",
            "Column",
            "Text",
        ] {
            assert!(p.contains(part), "prompt misses {part}");
        }
    }

    #[test]
    fn validate_accepts_update_components_message() {
        assert!(validate_a2ui_payload(&good()).is_ok());
    }

    #[test]
    fn validate_rejects_finding_objects() {
        let payload = vec![
            json!({"type":"finding","severity":"high","file":"src/a.rs","line":10,"id":"finding-1"}),
        ];
        assert!(validate_a2ui_payload(&payload).is_err());
    }

    #[test]
    fn validate_rejects_empty_components() {
        let payload = vec![json!({"version":"v0.9","updateComponents":{"surfaceId":"review","components":[]}})];
        assert!(validate_a2ui_payload(&payload).is_err());
    }

    #[test]
    fn validate_rejects_components_without_id_or_name() {
        let payload = vec![json!({"version":"v0.9","updateComponents":{"surfaceId":"review","components":[
            {"component":"Text"},
            {"id":"x"}
        ]}})];
        assert!(validate_a2ui_payload(&payload).is_err());
    }
}
