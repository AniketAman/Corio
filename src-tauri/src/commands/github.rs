use serde::{Deserialize, Serialize};
use crate::services::process::run_command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PRFile {
    pub path: String,
    pub additions: u32,
    pub deletions: u32,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PRReviewComment {
    pub path: String,
    pub line: u32,
    pub body: String,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PRMetadata {
    pub owner: String,
    pub repo: String,
    pub number: u32,
    pub title: String,
    pub body: String,
    pub author: String,
    pub base_ref: String,
    pub head_ref: String,
    pub head_sha: String,
    pub additions: u32,
    pub deletions: u32,
    pub files: Vec<PRFile>,
    #[serde(default)]
    pub reviewers: Vec<String>,
    #[serde(default)]
    pub approvers: Vec<String>,
    #[serde(default)]
    pub changes_requesters: Vec<String>,
    #[serde(default)]
    pub existing_comments: Vec<PRReviewComment>,
}

pub fn parse_pr_url(url: &str) -> Result<(String, String, u32), String> {
    // Full URL: https://github.com/owner/repo/pull/123
    let re_full = regex::Regex::new(r"github\.com/([a-zA-Z0-9._-]+)/([a-zA-Z0-9._-]+)/pull/(\d+)")
        .unwrap();
    if let Some(caps) = re_full.captures(url) {
        let owner = caps.get(1).unwrap().as_str().to_string();
        let repo = caps.get(2).unwrap().as_str().to_string();
        let number: u32 = caps.get(3).unwrap().as_str().parse()
            .map_err(|e| format!("Invalid PR number: {}", e))?;
        return Ok((owner, repo, number));
    }

    // Shorthand: owner/repo#123
    let re_short = regex::Regex::new(r"^([a-zA-Z0-9._-]+)/([a-zA-Z0-9._-]+)#(\d+)$")
        .unwrap();
    if let Some(caps) = re_short.captures(url) {
        let owner = caps.get(1).unwrap().as_str().to_string();
        let repo = caps.get(2).unwrap().as_str().to_string();
        let number: u32 = caps.get(3).unwrap().as_str().parse()
            .map_err(|e| format!("Invalid PR number: {}", e))?;
        return Ok((owner, repo, number));
    }

    Err("Invalid PR URL format. Use https://github.com/owner/repo/pull/123 or owner/repo#123".to_string())
}

#[tauri::command]
pub async fn fetch_pr_metadata(pr_url: String) -> Result<PRMetadata, String> {
    let (owner, repo, number) = parse_pr_url(&pr_url)?;

    let number_str = number.to_string();
    let repo_arg = format!("{}/{}", owner, repo);

    let result = run_command(
        "gh",
        &[
            "pr", "view",
            &number_str,
            "--repo", &repo_arg,
            "--json", "title,body,author,files,additions,deletions,baseRefName,headRefName,headRefOid,reviews"
        ],
        None
    )?;

    if result.exit_code != 0 {
        return Err(format!("gh command failed: {}", result.stderr));
    }

    let data: serde_json::Value = serde_json::from_str(&result.stdout)
        .map_err(|e| format!("Failed to parse gh output: {}", e))?;

    let head_sha = data["headRefOid"].as_str()
        .unwrap_or("")
        .to_string();

    let author = data["author"]["login"].as_str().unwrap_or("unknown").to_string();
    let existing_comments = fetch_existing_comments(&owner, &repo, number);
    let reviewers = list_reviewers(&data["reviews"], &existing_comments, &author);
    let (approvers, changes_requesters) = list_decisions(&data["reviews"], &author);

    Ok(PRMetadata {
        owner,
        repo,
        number,
        title: data["title"].as_str().unwrap_or("").to_string(),
        body: data["body"].as_str().unwrap_or("").to_string(),
        author,
        base_ref: data["baseRefName"].as_str().unwrap_or("").to_string(),
        head_ref: data["headRefName"].as_str().unwrap_or("").to_string(),
        head_sha,
        additions: data["additions"].as_u64().unwrap_or(0) as u32,
        deletions: data["deletions"].as_u64().unwrap_or(0) as u32,
        files: data["files"].as_array()
            .map(|arr| {
                arr.iter().filter_map(|f| {
                    Some(PRFile {
                        path: f["path"].as_str()?.to_string(),
                        additions: f["additions"].as_u64().unwrap_or(0) as u32,
                        deletions: f["deletions"].as_u64().unwrap_or(0) as u32,
                        status: f["status"].as_str().unwrap_or("modified").to_string(),
                    })
                }).collect()
            })
            .unwrap_or_default(),
        reviewers,
        approvers,
        changes_requesters,
        existing_comments,
    })
}

/// Inline review comments already on the PR. Best effort: a failure yields an
/// empty list so the review itself is never blocked.
fn fetch_existing_comments(owner: &str, repo: &str, number: u32) -> Vec<PRReviewComment> {
    let endpoint = format!("repos/{}/{}/pulls/{}/comments", owner, repo, number);
    let jq = ".[] | {path, line: (.line // .original_line), body, author: .user.login}";
    let result = match run_command(
        "gh",
        &["api", &endpoint, "--paginate", "--jq", jq],
        None,
    ) {
        Ok(r) if r.exit_code == 0 => r,
        _ => return Vec::new(),
    };

    result
        .stdout
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|c| {
            Some(PRReviewComment {
                path: c["path"].as_str()?.to_string(),
                line: c["line"].as_u64()? as u32,
                body: c["body"].as_str()?.to_string(),
                author: c["author"].as_str().unwrap_or("unknown").to_string(),
            })
        })
        .collect()
}

/// Distinct people who reviewed or commented, excluding the PR author
/// (matches the reviewer list in the GitHub UI), sorted by login.
fn list_reviewers(
    reviews: &serde_json::Value,
    comments: &[PRReviewComment],
    pr_author: &str,
) -> Vec<String> {
    let mut people: std::collections::HashSet<String> = reviews
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r["author"]["login"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    people.extend(comments.iter().map(|c| c.author.clone()));
    people.remove(pr_author);
    let mut list: Vec<String> = people.into_iter().collect();
    list.sort();
    list
}

#[tauri::command]
pub async fn fetch_pr_diff(owner: String, repo: String, number: u32) -> Result<String, String> {
    let number_str = number.to_string();
    let repo_arg = format!("{}/{}", owner, repo);

    let result = run_command(
        "gh",
        &["pr", "diff", &number_str, "--repo", &repo_arg],
        None
    )?;

    if result.exit_code != 0 {
        return Err(format!("gh command failed: {}", result.stderr));
    }

    Ok(result.stdout)
}

#[tauri::command]
pub async fn fetch_file_content(
    owner: String,
    repo: String,
    file_ref: String,
    path: String,
    repo_root: Option<String>,
) -> Result<String, String> {
    // Strategy 1: git show from local repo
    if let Some(root) = &repo_root {
        // Ensure we have latest refs
        let _ = run_command("git", &["fetch", "origin", "--quiet"], Some(root));

        // Try origin/<ref> first (works for remote branches after fetch)
        let origin_ref = format!("origin/{}:{}", file_ref, path);
        let result = run_command("git", &["show", &origin_ref], Some(root))?;
        if result.exit_code == 0 {
            return Ok(result.stdout);
        }

        // Try bare ref (works for local branches and commit SHAs)
        let ref_path = format!("{}:{}", file_ref, path);
        let result = run_command("git", &["show", &ref_path], Some(root))?;
        if result.exit_code == 0 {
            return Ok(result.stdout);
        }

        // File doesn't exist at this ref (new/deleted)
        return Ok(String::new());
    }

    // Strategy 2: gh api
    let api_path = format!("repos/{}/{}/contents/{}?ref={}", owner, repo, path, file_ref);
    let result = run_command(
        "gh",
        &["api", &api_path, "-H", "Accept: application/vnd.github.raw+json"],
        None,
    )?;

    if result.exit_code != 0 {
        if result.stderr.contains("404") {
            return Ok(String::new());
        }
        return Err(format!("Failed to fetch file: {}", result.stderr));
    }

    Ok(result.stdout)
}

/// Approvals and change requests, counted by each reviewer's latest decision
/// (`gh` lists reviews oldest first; plain comments and pending reviews do not
/// change a reviewer's decision).
fn list_decisions(reviews: &serde_json::Value, pr_author: &str) -> (Vec<String>, Vec<String>) {
    let mut latest: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
    for r in reviews.as_array().into_iter().flatten() {
        let (Some(login), Some(state)) = (r["author"]["login"].as_str(), r["state"].as_str()) else {
            continue;
        };
        if login == pr_author {
            continue;
        }
        match state {
            "APPROVED" | "CHANGES_REQUESTED" | "DISMISSED" => {
                latest.insert(login, state);
            }
            _ => {}
        }
    }
    let pick = |wanted: &str| {
        let mut names: Vec<String> = latest
            .iter()
            .filter(|(_, s)| **s == wanted)
            .map(|(l, _)| l.to_string())
            .collect();
        names.sort();
        names
    };
    (pick("APPROVED"), pick("CHANGES_REQUESTED"))
}

#[cfg(test)]
mod decision_tests {
    use super::list_decisions;
    use serde_json::json;

    #[test]
    fn latest_decision_wins_and_comments_do_not_override() {
        let reviews = json!([
            {"author": {"login": "a"}, "state": "CHANGES_REQUESTED"},
            {"author": {"login": "a"}, "state": "APPROVED"},
            {"author": {"login": "b"}, "state": "APPROVED"},
            {"author": {"login": "b"}, "state": "COMMENTED"},
            {"author": {"login": "c"}, "state": "CHANGES_REQUESTED"},
            {"author": {"login": "me"}, "state": "APPROVED"}
        ]);
        assert_eq!(
            list_decisions(&reviews, "me"),
            (vec!["a".to_string(), "b".to_string()], vec!["c".to_string()])
        );
    }
}
