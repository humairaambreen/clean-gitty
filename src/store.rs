//! What Clean Gitty remembers between launches. Plain JSON in the app's config
//! folder; GitHub tokens go to the operating system's keychain, never the file.

use crate::theme::ThemeMode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub login: String,
    pub name: String,
    pub id: u64,
    pub email: String,
    pub avatar_url: String,
}

impl Account {
    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() { &self.login } else { &self.name }
    }
    pub fn noreply_email(&self) -> String {
        format!("{}+{}@users.noreply.github.com", self.id, self.login)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub path: PathBuf,
    /// Login of the account used for this project. `None` = pick automatically.
    #[serde(default)]
    pub account: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub selected: Option<PathBuf>,
    /// Email → GitHub login, learned from GitHub so avatars show for everyone.
    #[serde(default)]
    pub known_authors: std::collections::BTreeMap<String, String>,
}

pub fn dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("dev", "CleanGitty", "Clean Gitty")
}

/// Demo mode (used to film the app): everything lives in this folder and nothing touches the network.
pub fn demo_dir() -> Option<PathBuf> {
    std::env::var_os("CLEAN_GITTY_DEMO").map(PathBuf::from)
}

pub fn config_file() -> Option<PathBuf> {
    if let Some(d) = demo_dir() {
        return Some(d.join("config").join("settings.json"));
    }
    dirs().map(|d| d.config_dir().join("settings.json"))
}

pub fn cache_dir() -> PathBuf {
    if let Some(d) = demo_dir() {
        return d.join("cache");
    }
    dirs()
        .map(|d| d.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("clean-gitty"))
}

impl Settings {
    pub fn load() -> Self {
        config_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = config_file() else { return };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

// Tokens. The OS keychain asked for the login password on every launch (an
// unsigned app is a new app each build), so we don't use it. Accounts that the
// GitHub CLI knows are read from `gh` itself; tokens you paste are kept in a
// private file (owner-only permissions) next to the settings.

fn token_file() -> Option<PathBuf> {
    config_file().map(|p| p.with_file_name("tokens.json"))
}

fn read_tokens() -> std::collections::BTreeMap<String, String> {
    token_file().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn write_tokens(map: &std::collections::BTreeMap<String, String>) -> anyhow::Result<()> {
    let path = token_file().ok_or_else(|| anyhow::anyhow!("no config folder"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(map)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

pub fn store_token(login: &str, token: &str) -> anyhow::Result<()> {
    let mut m = read_tokens();
    m.insert(login.to_string(), token.to_string());
    write_tokens(&m)
}

pub fn load_token(login: &str) -> Option<String> {
    crate::github::gh_token(login).or_else(|| read_tokens().get(login).cloned())
}

pub fn forget_token(login: &str) {
    let mut m = read_tokens();
    if m.remove(login).is_some() {
        let _ = write_tokens(&m);
    }
}
