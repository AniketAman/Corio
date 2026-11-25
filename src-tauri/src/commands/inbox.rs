use crate::services::process::run_command;
use serde::{Deserialize, Serialize};

const RESULT_LIMIT: &str = "50";
const JSON_FIELDS: &str =
    "number,title,repository,author,updatedAt,isDraft,url,labels,commentsCount";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxPR {
    pub owner: String,
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub author: String,
    pub updated_at: String,
    pub is_draft: bool,
    pub url: String,
    pub labels: Vec<String>,
    pub comments_count: u32,
}

/// The `gh search prs` flag for a list name. Only these names are accepted, so
/// nothing the user types reaches the command line.
pub fn list_flag(list: &str) -> Option<&'static str> {
    match list {
        "review-requested" => Some("--review-requested=@me"),
        "authored" => Some("--author=@me"),
        "reviewed-by-me" => Some("--reviewed-by=@me"),
        _ => None,
    }
}

/// Reads `gh search prs --json` output. Items without a number, URL or repository
/// cannot be opened and are dropped. Invalid JSON gives an empty list.
pub fn parse_inbox(json: &str) -> Vec<InboxPR> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let text = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();

    items
        .iter()
        .filter_map(|item| {
            let number = u32::try_from(item["number"].as_u64()?).ok()?;
            let url = item["url"].as_str().filter(|u| !u.is_empty())?.to_string();
            let (owner, repo) = item["repository"]["nameWithOwner"].as_str()?.split_once('/')?;
            Some(InboxPR {
                owner: owner.to_string(),
                repo: repo.to_string(),
                number,
                title: text(&item["title"]),
                author: text(&item["author"]["login"]),
                updated_at: text(&item["updatedAt"]),
                is_draft: item["isDraft"].as_bool().unwrap_or(false),
                url,
                labels: item["labels"]
                    .as_array()
                    .map(|l| l.iter().filter_map(|x| x["name"].as_str().map(str::to_string)).collect())
                    .unwrap_or_default(),
                comments_count: item["commentsCount"].as_u64().unwrap_or(0) as u32,
            })
        })
        .collect()
}

/// PRs for one inbox list: "review-requested", "authored" or "reviewed-by-me".
#[tauri::command]
pub async fn search_inbox(list: String) -> Result<Vec<InboxPR>, String> {
    let flag = list_flag(&list).ok_or_else(|| format!("Unknown inbox list: {}", list))?;
    tauri::async_runtime::spawn_blocking(move || {
        let result = run_command(
            "gh",
            &["search", "prs", flag, "--state=open", "--limit", RESULT_LIMIT, "--json", JSON_FIELDS],
            None,
        )?;
        if result.exit_code != 0 {
            return Err(format!("gh command failed: {}", result.stderr.trim()));
        }
        Ok(parse_inbox(&result.stdout))
    })
    .await
    .map_err(|e| format!("Inbox task failed: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_flag_accepts_only_known_lists() {
        assert_eq!(list_flag("review-requested"), Some("--review-requested=@me"));
        assert_eq!(list_flag("authored"), Some("--author=@me"));
        assert_eq!(list_flag("reviewed-by-me"), Some("--reviewed-by=@me"));
        assert_eq!(list_flag("--owner=evil"), None);
        assert_eq!(list_flag(""), None);
    }

    #[test]
    fn parse_inbox_reads_a_full_result() {
        let json = r#"[{
            "number": 12119, "title": "Fix crash", "url": "https://github.com/Alation/alation-ui/pull/12119",
            "repository": {"name": "alation-ui", "nameWithOwner": "Alation/alation-ui"},
            "author": {"login": "dev", "is_bot": false},
            "updatedAt": "2026-01-02T03:04:05Z", "isDraft": true, "commentsCount": 4,
            "labels": [{"name": "bug", "color": "d73a4a"}, {"name": "ui"}]
        }]"#;
        assert_eq!(
            parse_inbox(json),
            vec![InboxPR {
                owner: "Alation".into(),
                repo: "alation-ui".into(),
                number: 12119,
                title: "Fix crash".into(),
                author: "dev".into(),
                updated_at: "2026-01-02T03:04:05Z".into(),
                is_draft: true,
                url: "https://github.com/Alation/alation-ui/pull/12119".into(),
                labels: vec!["bug".into(), "ui".into()],
                comments_count: 4,
            }]
        );
    }

    #[test]
    fn parse_inbox_skips_items_it_cannot_open_and_survives_junk() {
        let json = r#"[
            {"title": "no number", "url": "u", "repository": {"nameWithOwner": "a/b"}},
            {"number": 1, "title": "no url", "repository": {"nameWithOwner": "a/b"}},
            {"number": 2, "title": "no repo", "url": "u"},
            {"number": 3, "url": "https://github.com/a/b/pull/3", "repository": {"nameWithOwner": "a/b"}}
        ]"#;
        let items = parse_inbox(json);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].number, 3);
        assert_eq!(items[0].title, "");
        assert_eq!(items[0].author, "");
        assert!(items[0].labels.is_empty());
        assert!(parse_inbox("[]").is_empty());
        assert!(parse_inbox("not json").is_empty());
        assert!(parse_inbox("{}").is_empty());
    }
}
