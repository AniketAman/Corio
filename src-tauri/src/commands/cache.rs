use crate::commands::config::Provider;
use crate::services::paths;
use crate::commands::github::PRMetadata;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedReview {
    pub key: String,
    pub review_text: String,
    pub pr_metadata: PRMetadata,
    pub timestamp: String,
}

fn cache_filename(
    owner: &str,
    repo: &str,
    number: u32,
    preset: &str,
    provider: &str,
    model: &str,
    sha: &str,
) -> String {
    let short_sha = if sha.len() >= 7 { &sha[..7] } else { sha };
    format!(
        "{}-{}-{}-{}-{}-{}-{}.json",
        owner, repo, number, preset, provider, model, short_sha
    )
}

fn legacy_cache_filename(owner: &str, repo: &str, number: u32, preset: &str, sha: &str) -> String {
    let short_sha = if sha.len() >= 7 { &sha[..7] } else { sha };
    format!("{}-{}-{}-{}-{}.json", owner, repo, number, preset, short_sha)
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Claude => "claude",
        Provider::Codex => "codex",
    }
}

#[tauri::command]
pub async fn get_cached_review(
    owner: String,
    repo: String,
    number: u32,
    preset: String,
    sha: String,
    provider: Provider,
    model: String,
) -> Result<Option<CachedReview>, String> {
    let filename = cache_filename(
        &owner,
        &repo,
        number,
        &preset,
        provider_name(provider),
        &model,
        &sha,
    );
    let cache_path = paths::cache_dir().join(&filename);

    let cache_path = if cache_path.exists() {
        cache_path
    } else if provider == Provider::Claude {
        let legacy_path = paths::cache_dir().join(legacy_cache_filename(
            &owner, &repo, number, &preset, &sha,
        ));
        if legacy_path.exists() {
            legacy_path
        } else {
            return Ok(None);
        }
    } else {
        return Ok(None);
    };

    let content = fs::read_to_string(&cache_path)
        .map_err(|e| format!("Failed to read cache: {}", e))?;

    let cached: CachedReview = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse cache: {}", e))?;

    Ok(Some(cached))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn save_cached_review(
    owner: String,
    repo: String,
    number: u32,
    preset: String,
    sha: String,
    provider: Provider,
    model: String,
    review_text: String,
    pr_metadata: PRMetadata,
) -> Result<(), String> {
    let short_sha = if sha.len() >= 7 { &sha[..7] } else { &sha };
    let provider_name = provider_name(provider);
    let key = format!(
        "{}/{}#{}:{}:{}:{}:{}",
        owner, repo, number, preset, provider_name, model, short_sha
    );
    let filename = cache_filename(
        &owner,
        &repo,
        number,
        &preset,
        provider_name,
        &model,
        &sha,
    );
    let cache_path = paths::cache_dir().join(&filename);

    let cached = CachedReview {
        key,
        review_text,
        pr_metadata,
        timestamp: chrono::Utc::now().to_rfc3339(),
    };

    let content = serde_json::to_string_pretty(&cached)
        .map_err(|e| format!("Failed to serialize cache: {}", e))?;

    fs::write(&cache_path, content)
        .map_err(|e| format!("Failed to write cache: {}", e))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cache_filename;

    #[test]
    fn cache_filename_includes_provider_and_model() {
        assert_eq!(
            cache_filename(
                "acme",
                "widget",
                42,
                "review",
                "codex",
                "openai.gpt-5.6-terra",
                "abcdef123"
            ),
            "acme-widget-42-review-codex-openai.gpt-5.6-terra-abcdef1.json"
        );
    }
}
