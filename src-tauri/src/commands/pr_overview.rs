use crate::services::process::run_command;
use serde::{Deserialize, Serialize};

const SOURCE_CAP: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewLabel {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewReview {
    pub author: String,
    pub state: String,
    pub submitted_at: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewCheck {
    pub name: String,
    pub status: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewCommit {
    pub sha: String,
    pub headline: String,
    pub author: String,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewComment {
    pub author: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverviewInlineComment {
    pub author: String,
    pub path: String,
    pub line: u32,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PROverview {
    pub state: String,
    pub is_draft: bool,
    pub created_at: String,
    pub author_login: String,
    pub labels: Vec<OverviewLabel>,
    pub mergeable: String,
    pub merge_state_status: String,
    pub review_decision: String,
    pub reviews: Vec<OverviewReview>,
    pub checks: Vec<OverviewCheck>,
    pub commits: Vec<OverviewCommit>,
    pub commits_truncated: bool,
    pub comments: Vec<OverviewComment>,
    pub comments_truncated: bool,
    pub inline_comments: Vec<OverviewInlineComment>,
}

fn text(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn lower(v: &serde_json::Value) -> String {
    text(v).to_lowercase()
}

fn items(v: &serde_json::Value) -> Vec<&serde_json::Value> {
    v.as_array().map(|a| a.iter().collect()).unwrap_or_default()
}

fn review_state(raw: &str) -> String {
    raw.to_lowercase()
}

fn check_run_status(status: &str, conclusion: &str) -> &'static str {
    if status != "COMPLETED" {
        return "pending";
    }
    match conclusion {
        "SUCCESS" => "success",
        "FAILURE" | "TIMED_OUT" | "STARTUP_FAILURE" | "ACTION_REQUIRED" => "failure",
        "CANCELLED" => "cancelled",
        _ => "skipped",
    }
}

fn status_context_status(state: &str) -> &'static str {
    match state {
        "SUCCESS" => "success",
        "FAILURE" | "ERROR" => "failure",
        _ => "pending",
    }
}

/// Turns `gh pr view --json ...` output and the inline-comment lines into an overview.
/// Every field is optional: missing data gives empty values, never a panic.
pub fn parse_overview(pr: &serde_json::Value, inline_lines: &str) -> PROverview {
    let commit_items = items(&pr["commits"]);
    let comment_items = items(&pr["comments"]);

    PROverview {
        state: lower(&pr["state"]),
        is_draft: pr["isDraft"].as_bool().unwrap_or(false),
        created_at: text(&pr["createdAt"]),
        author_login: text(&pr["author"]["login"]),
        labels: items(&pr["labels"])
            .iter()
            .map(|l| OverviewLabel {
                name: text(&l["name"]),
                color: text(&l["color"]),
            })
            .collect(),
        mergeable: text(&pr["mergeable"]),
        merge_state_status: text(&pr["mergeStateStatus"]),
        review_decision: text(&pr["reviewDecision"]),
        reviews: items(&pr["reviews"])
            .iter()
            .map(|r| OverviewReview {
                author: text(&r["author"]["login"]),
                state: review_state(r["state"].as_str().unwrap_or("")),
                submitted_at: text(&r["submittedAt"]),
                body: text(&r["body"]),
            })
            .collect(),
        checks: items(&pr["statusCheckRollup"])
            .iter()
            .map(|c| {
                if c["__typename"].as_str() == Some("StatusContext") {
                    OverviewCheck {
                        name: text(&c["context"]),
                        status: status_context_status(c["state"].as_str().unwrap_or("")).to_string(),
                        url: text(&c["targetUrl"]),
                    }
                } else {
                    OverviewCheck {
                        name: text(&c["name"]),
                        status: check_run_status(
                            c["status"].as_str().unwrap_or(""),
                            c["conclusion"].as_str().unwrap_or(""),
                        )
                        .to_string(),
                        url: text(&c["detailsUrl"]),
                    }
                }
            })
            .collect(),
        commits_truncated: commit_items.len() >= SOURCE_CAP,
        commits: commit_items
            .iter()
            .take(SOURCE_CAP)
            .map(|c| {
                let author = &c["authors"][0];
                OverviewCommit {
                    sha: text(&c["oid"]).chars().take(7).collect(),
                    headline: text(&c["messageHeadline"]),
                    author: if author["login"].is_string() {
                        text(&author["login"])
                    } else {
                        text(&author["name"])
                    },
                    date: text(&c["committedDate"]),
                }
            })
            .collect(),
        comments_truncated: comment_items.len() >= SOURCE_CAP,
        comments: comment_items
            .iter()
            .take(SOURCE_CAP)
            .map(|c| OverviewComment {
                author: text(&c["author"]["login"]),
                body: text(&c["body"]),
                created_at: text(&c["createdAt"]),
            })
            .collect(),
        inline_comments: inline_lines
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .filter_map(|c| {
                Some(OverviewInlineComment {
                    author: c["author"].as_str().unwrap_or("").to_string(),
                    path: c["path"].as_str()?.to_string(),
                    line: u32::try_from(c["line"].as_u64()?).ok()?,
                    body: c["body"].as_str().unwrap_or("").to_string(),
                    created_at: c["created_at"].as_str().unwrap_or("").to_string(),
                })
            })
            .collect(),
    }
}

/// Everything the Summary shows beyond `PRMetadata`. Runs beside the review; never blocks it.
#[tauri::command]
pub async fn fetch_pr_overview(
    owner: String,
    repo: String,
    number: u32,
) -> Result<PROverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let number_str = number.to_string();
        let repo_arg = format!("{}/{}", owner, repo);
        let view = run_command(
            "gh",
            &[
                "pr",
                "view",
                &number_str,
                "--repo",
                &repo_arg,
                "--json",
                "state,isDraft,createdAt,author,labels,mergeable,mergeStateStatus,reviewDecision,reviews,statusCheckRollup,commits,comments",
            ],
            None,
        )?;
        if view.exit_code != 0 {
            return Err(format!("gh command failed: {}", view.stderr));
        }
        let pr: serde_json::Value = serde_json::from_str(&view.stdout)
            .map_err(|e| format!("Failed to parse gh output: {}", e))?;

        let endpoint = format!("repos/{}/{}/pulls/{}/comments", owner, repo, number);
        let jq = ".[] | {path, line: (.line // .original_line), body, author: .user.login, created_at}";
        let inline = match run_command("gh", &["api", &endpoint, "--paginate", "--jq", jq], None) {
            Ok(r) if r.exit_code == 0 => r.stdout,
            _ => String::new(),
        };

        Ok(parse_overview(&pr, &inline))
    })
    .await
    .map_err(|e| format!("Overview task failed: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_overview_reads_a_full_pr() {
        let pr = json!({
            "state": "OPEN",
            "isDraft": false,
            "createdAt": "2026-01-01T00:00:00Z",
            "author": {"login": "alice", "name": "Alice", "is_bot": false},
            "labels": [{"name": "bug", "color": "d73a4a", "description": ""}],
            "mergeable": "MERGEABLE",
            "mergeStateStatus": "CLEAN",
            "reviewDecision": "APPROVED",
            "reviews": [{"author": {"login": "bob"}, "state": "APPROVED", "submittedAt": "2026-01-02T00:00:00Z", "body": "lgtm"}],
            "statusCheckRollup": [{"__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "detailsUrl": "https://ci/1"}],
            "commits": [{"oid": "0123456789abcdef0123456789abcdef01234567", "messageHeadline": "Add thing", "authors": [{"login": "alice"}], "committedDate": "2026-01-01T01:00:00Z"}],
            "comments": [{"author": {"login": "carol"}, "body": "nice", "createdAt": "2026-01-03T00:00:00Z"}]
        });
        let inline = r#"{"path":"a.rs","line":3,"body":"x","author":"bob","created_at":"2026-01-02T00:00:00Z"}"#;
        let o = parse_overview(&pr, inline);
        assert_eq!(o.state, "open");
        assert!(!o.is_draft);
        assert_eq!(o.created_at, "2026-01-01T00:00:00Z");
        assert_eq!(o.author_login, "alice");
        assert_eq!(o.labels, vec![OverviewLabel { name: "bug".into(), color: "d73a4a".into() }]);
        assert_eq!(o.mergeable, "MERGEABLE");
        assert_eq!(o.merge_state_status, "CLEAN");
        assert_eq!(o.review_decision, "APPROVED");
        assert_eq!(o.reviews.len(), 1);
        assert_eq!(o.reviews[0].author, "bob");
        assert_eq!(o.reviews[0].state, "approved");
        assert_eq!(o.checks, vec![OverviewCheck { name: "build".into(), status: "success".into(), url: "https://ci/1".into() }]);
        assert_eq!(o.commits[0].sha, "0123456");
        assert_eq!(o.commits[0].headline, "Add thing");
        assert_eq!(o.commits[0].author, "alice");
        assert_eq!(o.comments[0].author, "carol");
        assert_eq!(o.inline_comments.len(), 1);
        assert_eq!(o.inline_comments[0].path, "a.rs");
        assert_eq!(o.inline_comments[0].line, 3);
        assert_eq!(o.inline_comments[0].created_at, "2026-01-02T00:00:00Z");
    }

    #[test]
    fn parse_overview_survives_missing_fields() {
        for pr in [json!({}), json!({"author": null, "statusCheckRollup": null, "labels": null, "commits": null})] {
            let o = parse_overview(&pr, "not json\n");
            assert_eq!(o.state, "");
            assert_eq!(o.author_login, "");
            assert!(o.labels.is_empty() && o.reviews.is_empty() && o.checks.is_empty());
            assert!(o.commits.is_empty() && o.comments.is_empty() && o.inline_comments.is_empty());
        }
    }

    #[test]
    fn parse_overview_normalises_checks() {
        let run = |status: &str, conclusion: &str| json!({"__typename": "CheckRun", "name": "n", "status": status, "conclusion": conclusion});
        let ctx = |state: &str| json!({"__typename": "StatusContext", "context": "ci/x", "state": state, "targetUrl": "u"});
        let pr = json!({"statusCheckRollup": [
            run("COMPLETED", "FAILURE"), run("COMPLETED", "TIMED_OUT"), run("COMPLETED", "CANCELLED"),
            run("COMPLETED", "SKIPPED"), run("COMPLETED", "NEUTRAL"), run("IN_PROGRESS", ""),
            ctx("SUCCESS"), ctx("ERROR"), ctx("PENDING")
        ]});
        let statuses: Vec<String> = parse_overview(&pr, "").checks.into_iter().map(|c| c.status).collect();
        assert_eq!(statuses, vec!["failure", "failure", "cancelled", "skipped", "skipped", "pending", "success", "failure", "pending"]);
        let o = parse_overview(&pr, "");
        assert_eq!(o.checks[6].name, "ci/x");
        assert_eq!(o.checks[6].url, "u");
    }

    #[test]
    fn parse_overview_flags_truncation_at_100() {
        let commit = json!({"oid": "0123456789", "messageHeadline": "m", "authors": [], "committedDate": "d"});
        let comment = json!({"author": {"login": "a"}, "body": "b", "createdAt": "d"});
        let full = json!({"commits": vec![commit.clone(); 100], "comments": vec![comment.clone(); 100]});
        let almost = json!({"commits": vec![commit; 99], "comments": vec![comment; 99]});
        let (f, a) = (parse_overview(&full, ""), parse_overview(&almost, ""));
        assert!(f.commits_truncated && f.comments_truncated);
        assert!(!a.commits_truncated && !a.comments_truncated);
        assert_eq!(f.commits[0].author, "");
    }
}
