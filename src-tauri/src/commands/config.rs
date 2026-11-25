use crate::services::paths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    Codex,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContextLink {
    pub name: String,
    pub path: String,
    pub repos: Vec<String>,
    #[serde(default)]
    pub allow_updates: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub repos: HashMap<String, String>,
    #[serde(default)]
    pub defaults: ConfigDefaults,
    #[serde(default)]
    pub context_links: Vec<ContextLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigDefaults {
    #[serde(default)]
    pub provider: Provider,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_focus_model")]
    pub focus_model: String,
    #[serde(default = "default_notifications_enabled")]
    pub notifications_enabled: bool,
    #[serde(default = "default_notification_sound")]
    pub notification_sound: bool,
}

/// Haiku 5.5 on Bedrock, same ID style as the Sonnet default. The CLI alias `haiku` still means 4.5.
pub const HAIKU_MODEL_ID: &str = "global.anthropic.claude-haiku-5-5";

fn default_model() -> String {
    "global.anthropic.claude-sonnet-5-5".to_string()
}

fn default_focus_model() -> String {
    "haiku".to_string()
}

fn default_preset() -> String {
    "review".to_string()
}

fn default_notifications_enabled() -> bool {
    true
}

fn default_notification_sound() -> bool {
    false
}

impl Default for ConfigDefaults {
    fn default() -> Self {
        Self {
            provider: Provider::default(),
            model: default_model(),
            preset: default_preset(),
            focus_model: default_focus_model(),
            notifications_enabled: default_notifications_enabled(),
            notification_sound: default_notification_sound(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            repos: HashMap::new(),
            defaults: ConfigDefaults::default(),
            context_links: Vec::new(),
        }
    }
}

#[tauri::command]
pub async fn load_config() -> Result<Config, String> {
    let config_path = paths::config_file();

    if !config_path.exists() {
        return Ok(Config::default());
    }

    let content =
        fs::read_to_string(&config_path).map_err(|e| format!("Failed to read config: {}", e))?;

    let config: Config =
        serde_json::from_str(&content).map_err(|e| format!("Failed to parse config: {}", e))?;

    Ok(config)
}

#[tauri::command]
pub async fn save_config(config: Config) -> Result<(), String> {
    let config_path = paths::config_file();

    let content = serde_json::to_string_pretty(&config)
        .map_err(|e| format!("Failed to serialize config: {}", e))?;

    fs::write(&config_path, content).map_err(|e| format!("Failed to write config: {}", e))?;

    Ok(())
}

/// Looks up a registered repo path. GitHub names are case-insensitive, so
/// `alation/alation` finds a path saved as `Alation/alation`. An exact match wins.
pub fn find_repo_path(
    repos: &HashMap<String, String>,
    owner: &str,
    repo: &str,
) -> Option<String> {
    let key = format!("{}/{}", owner, repo);
    if let Some(path) = repos.get(&key) {
        return Some(path.clone());
    }
    let lower = key.to_lowercase();
    repos
        .iter()
        .filter(|(k, _)| k.to_lowercase() == lower)
        .min_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, path)| path.clone())
}

#[tauri::command]
pub async fn get_repo_path(owner: String, repo: String) -> Result<Option<String>, String> {
    let config = load_config().await?;
    Ok(find_repo_path(&config.repos, &owner, &repo))
}

#[tauri::command]
pub async fn save_repo_path(owner: String, repo: String, path: String) -> Result<(), String> {
    let mut config = load_config().await?;
    let key = format!("{}/{}", owner, repo);

    // Validate path
    let git_path = std::path::Path::new(&path).join(".git");
    if !git_path.exists() {
        return Err(format!("Path {} is not a git repository", path));
    }

    config.repos.insert(key, path);
    save_config(config).await
}

#[cfg(test)]
mod tests {
    use super::{Config, Provider};

    #[test]
    fn default_model_uses_sonnet_5_bedrock_id() {
        assert_eq!(super::default_model(), "global.anthropic.claude-sonnet-5-5");
    }

    #[test]
    fn legacy_config_defaults_provider_to_claude() {
        let config: Config = serde_json::from_str(
            r#"{
                "repos": {},
                "defaults": {
                    "model": "claude-sonnet-4-6-20250514",
                    "preset": "review",
                    "notifications_enabled": true,
                    "notification_sound": false
                }
            }"#,
        )
        .expect("legacy configuration should deserialize");

        assert_eq!(config.defaults.provider, Provider::Claude);
    }

    #[test]
    fn find_repo_path_ignores_case_and_prefers_exact() {
        let mut repos = std::collections::HashMap::new();
        repos.insert("Alation/alation-ui".to_string(), "/a".to_string());
        assert_eq!(super::find_repo_path(&repos, "alation", "ALATION-UI"), Some("/a".to_string()));
        assert_eq!(super::find_repo_path(&repos, "Alation", "other"), None);
        repos.insert("alation/alation-ui".to_string(), "/b".to_string());
        assert_eq!(super::find_repo_path(&repos, "alation", "alation-ui"), Some("/b".to_string()));
        assert_eq!(super::find_repo_path(&repos, "Alation", "alation-ui"), Some("/a".to_string()));
    }

    #[test]
    fn legacy_config_defaults_focus_model_to_haiku() {
        let config: Config = serde_json::from_str(
            r#"{
                "repos": {},
                "defaults": {
                    "model": "claude-sonnet-4-6-20250514",
                    "preset": "review",
                    "notifications_enabled": true,
                    "notification_sound": false
                }
            }"#,
        )
        .expect("legacy configuration should deserialize");

        assert_eq!(config.defaults.focus_model, "haiku");
        assert_eq!(Config::default().defaults.focus_model, "haiku");
    }

    #[test]
    fn legacy_config_without_context_links_defaults_to_empty() {
        let config: Config = serde_json::from_str(
            r#"{
                "repos": {},
                "defaults": {
                    "model": "claude-sonnet-4-6-20250514",
                    "preset": "review",
                    "notifications_enabled": true,
                    "notification_sound": false
                }
            }"#,
        )
        .expect("legacy configuration should deserialize");

        assert!(config.context_links.is_empty());
    }

    #[test]
    fn context_links_round_trip() {
        let mut config = Config::default();
        config.context_links.push(super::ContextLink {
            name: "Backend".to_string(),
            path: "/docs/CONTEXT.md".to_string(),
            repos: vec!["owner/repo".to_string()],
            allow_updates: true,
        });

        let json = serde_json::to_string(&config).unwrap();
        let parsed: Config = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.context_links, config.context_links);
        assert_eq!(parsed.context_links[0].name, "Backend");
        assert_eq!(parsed.context_links[0].repos, vec!["owner/repo".to_string()]);
        assert!(parsed.context_links[0].allow_updates);
    }
}
