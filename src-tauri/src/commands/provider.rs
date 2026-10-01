use crate::commands::config::Provider;

#[derive(Debug, PartialEq, Eq)]
pub struct ProcessSpec {
    pub program: &'static str,
    pub args: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum NormalizedOutput {
    Chunk(String),
    SessionId(String),
    Cost(f64),
}

pub fn build_review_process(provider: Provider, model: &str, repo_mode: bool) -> ProcessSpec {
    match provider {
        Provider::Claude => {
            let mut args = vec![
                "-p".to_string(),
                "--model".to_string(),
                model.to_string(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--verbose".to_string(),
            ];

            if repo_mode {
                args.push("--allowedTools".to_string());
                args.push("Read,Glob,Grep,mcp__codegraph__codegraph_explore".to_string());
            }

            ProcessSpec {
                program: "claude",
                args,
            }
        }
        Provider::Codex => ProcessSpec {
            program: "codex",
            args: vec![
                "exec".to_string(),
                "--json".to_string(),
                "--model".to_string(),
                model.to_string(),
                "--sandbox".to_string(),
                "read-only".to_string(),
                "--skip-git-repo-check".to_string(),
                "-".to_string(),
            ],
        },
    }
}

pub fn build_chat_process(
    provider: Provider,
    model: &str,
    session_id: &str,
    repo_mode: bool,
) -> ProcessSpec {
    match provider {
        Provider::Claude => {
            let mut args = vec![
                "-p".to_string(),
                "--model".to_string(),
                model.to_string(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--verbose".to_string(),
                "--resume".to_string(),
                session_id.to_string(),
            ];

            if repo_mode {
                args.push("--allowedTools".to_string());
                args.push("Read,Glob,Grep,mcp__codegraph__codegraph_explore".to_string());
            }

            ProcessSpec {
                program: "claude",
                args,
            }
        }
        Provider::Codex => ProcessSpec {
            program: "codex",
            args: vec![
                "exec".to_string(),
                "resume".to_string(),
                session_id.to_string(),
                "--json".to_string(),
                "--model".to_string(),
                model.to_string(),
                "-".to_string(),
            ],
        },
    }
}

pub fn normalize_output_line(provider: Provider, line: &str) -> Vec<NormalizedOutput> {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(line) else {
        return Vec::new();
    };

    match provider {
        Provider::Claude => normalize_claude_output(&data),
        Provider::Codex => normalize_codex_output(&data),
    }
}

fn normalize_claude_output(data: &serde_json::Value) -> Vec<NormalizedOutput> {
    let mut output = Vec::new();

    if data["type"] == "system" && data["subtype"] == "init" {
        if let Some(session_id) = data["session_id"].as_str() {
            output.push(NormalizedOutput::SessionId(session_id.to_string()));
        }
    }

    if data["type"] == "assistant" {
        if let Some(content) = data["message"]["content"].as_array() {
            for block in content {
                if block["type"] == "text" {
                    if let Some(text) = block["text"].as_str() {
                        output.push(NormalizedOutput::Chunk(text.to_string()));
                    }
                }
            }
        }
    }

    if data["type"] == "content_block_delta" {
        if let Some(text) = data["delta"]["text"].as_str() {
            output.push(NormalizedOutput::Chunk(text.to_string()));
        }
    }

    if data["type"] == "result" {
        if let Some(cost) = data["total_cost_usd"].as_f64() {
            output.push(NormalizedOutput::Cost(cost));
        }
    }

    output
}

fn normalize_codex_output(data: &serde_json::Value) -> Vec<NormalizedOutput> {
    let mut output = Vec::new();

    if data["type"] == "error" || data["type"] == "turn.failed" {
        if let Some(message) = data["message"]
            .as_str()
            .or_else(|| data["error"]["message"].as_str())
        {
            output.push(NormalizedOutput::Chunk(message.to_string()));
        }
    }

    if data["type"] == "thread.started" {
        if let Some(session_id) = data["thread_id"]
            .as_str()
            .or_else(|| data["thread"]["id"].as_str())
        {
            output.push(NormalizedOutput::SessionId(session_id.to_string()));
        }
    }

    if data["type"] == "item.completed" && data["item"]["type"] == "agent_message" {
        if let Some(text) = data["item"]["text"].as_str() {
            output.push(NormalizedOutput::Chunk(text.to_string()));
        }
    }

    if let Some(cost) = data["total_cost_usd"]
        .as_f64()
        .or_else(|| data["cost_usd"].as_f64())
        .or_else(|| data["usage"]["total_cost_usd"].as_f64())
        .or_else(|| data["usage"]["cost_usd"].as_f64())
    {
        output.push(NormalizedOutput::Cost(cost));
    }

    output
}
