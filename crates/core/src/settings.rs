//! User settings: the chat model and provider API keys, stored as TOML in the
//! config folder. The file holds keys, so it is written readable by the user only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::notebook::ChatStyle;
use crate::ocr::OcrScript;
use crate::search::{ImageBackend, SearchSettings};
use crate::secrets::Secrets;
use crate::{Error, Result};

/// Overrides where settings live, e.g. for tests. The older `STUDYBOT_CONFIG`
/// still works.
pub const CONFIG_ENV: &str = "MADDYLAB_CONFIG";
const LEGACY_CONFIG_ENV: &str = "STUDYBOT_CONFIG";

/// How much reasoning to ask a thinking model for. `Default` sends nothing,
/// leaving the model's own default alone and staying compatible with models
/// that reject reasoning options.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Thinking {
    #[default]
    Default,
    Off,
    Low,
    Medium,
    High,
}

impl Thinking {
    pub fn is_default(&self) -> bool {
        matches!(self, Thinking::Default)
    }

    pub fn into_effort(self) -> Option<genai::chat::ReasoningEffort> {
        use genai::chat::ReasoningEffort;
        match self {
            Thinking::Default => None,
            Thinking::Off => Some(ReasoningEffort::Zero),
            Thinking::Low => Some(ReasoningEffort::Low),
            Thinking::Medium => Some(ReasoningEffort::Medium),
            Thinking::High => Some(ReasoningEffort::High),
        }
    }
}

/// A named model + thinking preset that can be switched in one click.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelProfile {
    pub name: String,
    pub model: String,
    /// Always written, so a reader can tell a profile that asks for the
    /// model's own default from one that says nothing about thinking.
    #[serde(default)]
    pub thinking: Thinking,
}

/// A Google Drive connection. The client secret and OAuth tokens are secrets:
/// they go to the OS keychain when one is available (SB-065) and otherwise sit
/// in `settings.toml`, readable only by the user's account.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleAuth {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client_secret: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    /// When the access token stops working, in seconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    /// The account the tokens belong to, so Settings can name it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
}

impl GoogleAuth {
    /// A refresh token means the connection can be used and renewed.
    pub fn connected(&self) -> bool {
        self.refresh_token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty())
    }

    /// An OAuth client is configured, so the consent flow can start.
    pub fn has_client(&self) -> bool {
        !self.client_id.trim().is_empty() && !self.client_secret.trim().is_empty()
    }
}

/// How often a scheduled digest goes out.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Cadence {
    #[default]
    Daily,
    Weekly,
}

impl Cadence {
    /// Seconds between digests. A digest goes out once this long has passed
    /// since the last one, so a restart doesn't move the schedule.
    pub fn seconds(self) -> u64 {
        match self {
            Cadence::Daily => 24 * 60 * 60,
            Cadence::Weekly => 7 * 24 * 60 * 60,
        }
    }
}

/// A scheduled email listing new chats and notes. Absent means off.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DigestConfig {
    /// One or more mailboxes, separated by commas or semicolons.
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub cadence: Cadence,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    /// Model for answers. Unset means `ask::DEFAULT_MODEL`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_model: Option<String>,
    /// Faster model used for lightweight tasks (translating search queries,
    /// picking Deep search sections, writing web research queries). Unset uses
    /// the model that writes the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helper_model: Option<String>,
    /// How much reasoning to ask a thinking model for.
    #[serde(default, skip_serializing_if = "Thinking::is_default")]
    pub thinking: Thinking,
    /// Named model presets for quick switching in Settings and notebooks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<ModelProfile>,
    /// Script recognizer used when reading scanned PDFs with OCR.
    #[serde(default, skip_serializing_if = "OcrScript::is_default")]
    pub ocr_script: OcrScript,
    /// API keys by the environment variable each provider reads, e.g.
    /// `DEEPSEEK_API_KEY`, so saved keys and environment keys line up.
    #[serde(default)]
    pub keys: BTreeMap<String, String>,
    /// How web searches for new sources run.
    #[serde(default)]
    pub search: SearchSettings,
    /// Which service finds images for Add Sources.
    #[serde(default, skip_serializing_if = "ImageBackend::is_default")]
    pub image_backend: ImageBackend,
    /// The Google Programmable Search engine id (`cx`) for image search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google_cx: Option<String>,
    /// The user's own model server, such as Ollama on another computer, LM
    /// Studio or llama.cpp. It gets the models that would go to Ollama on this
    /// device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_server: Option<String>,
    /// Google Drive, for adding Docs as sources. Absent until the reader
    /// configures an OAuth client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub google: Option<GoogleAuth>,
    /// SMTP for sending chats and notes by email. Absent until the reader
    /// configures a server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<crate::email::EmailConfig>,
    /// A scheduled email of new chats and notes. Absent until the reader
    /// turns one on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<DigestConfig>,
}

/// `$MADDYLAB_CONFIG`, else `maddylab/settings.toml` in the user's config
/// folder. The older `$STUDYBOT_CONFIG` and `studybot/settings.toml` still
/// work, so an upgrade keeps its saved keys.
pub fn path() -> PathBuf {
    if let Some(path) = crate::env_var(&[CONFIG_ENV, LEGACY_CONFIG_ENV]) {
        return path.into();
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_default();
    crate::folder_in(&base, "maddylab", "studybot").join("settings.toml")
}

static MODELS_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Puts speech models in `dir`, for apps whose data lives in their own
/// folder. Takes effect only if set before the first model is used.
pub fn use_models_dir(dir: PathBuf) {
    let _ = MODELS_DIR.set(dir);
}

/// `maddylab/models` in the user's local data folder: downloaded speech
/// models are too large for a config folder that roams between machines.
/// The older `studybot/models` keeps working, so an upgrade needn't download
/// them again.
pub fn models_dir() -> PathBuf {
    if let Some(dir) = MODELS_DIR.get() {
        return dir.clone();
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share"))
        })
        .unwrap_or_default();
    crate::folder_in(&base, "maddylab", "studybot").join("models")
}

/// Providers that take an API key, as (name, key variable), one row per
/// variable since some providers share one.
pub fn providers() -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = Vec::new();
    for kind in genai::adapter::AdapterKind::all() {
        if let Some(env) = kind.default_key_env_name()
            && !out.iter().any(|(_, e)| *e == env)
        {
            out.push((kind.as_str(), env));
        }
    }
    // genai 0.7.5 has no NVIDIA adapter. MaddyLab serves NVIDIA NIM through
    // its OpenAI-compatible API, so it gets a key row like any other provider.
    for (name, env) in crate::ask::compat_providers() {
        if !out.iter().any(|(_, e)| *e == env) {
            out.push((name, env));
        }
    }
    out
}

/// Keychain accounts for the values that must not stay in the file. They name
/// the value, never hold it.
fn key_account(env: &str) -> String {
    format!("key:{env}")
}
const GOOGLE_CLIENT_SECRET: &str = "google:client_secret";
const GOOGLE_REFRESH_TOKEN: &str = "google:refresh_token";
const GOOGLE_ACCESS_TOKEN: &str = "google:access_token";
const EMAIL_PASSWORD: &str = "email:password";

/// Moves a plaintext secret to the store and reports whether the file can
/// drop it; or fills an empty one from the store. A missing keychain leaves
/// the file alone.
fn take_secret(store: &Secrets, account: &str, value: &mut String) -> bool {
    if value.trim().is_empty() {
        if let Ok(Some(secret)) = store.get(account) {
            *value = secret;
        }
        false
    } else {
        store.set(account, value).is_ok()
    }
}

fn take_optional_secret(store: &Secrets, account: &str, value: &mut Option<String>) -> bool {
    match value.as_deref() {
        Some(secret) if !secret.trim().is_empty() => store.set(account, secret).is_ok(),
        _ => {
            if let Ok(Some(secret)) = store.get(account) {
                *value = Some(secret);
            }
            false
        }
    }
}

/// Saves a secret to the store and clears it from the copy written to disk.
/// A clear here never deletes: an empty value can also mean the store could
/// not be read, and removal is an explicit `forget_*`.
fn strip_secret(store: &Secrets, account: &str, value: &mut String) {
    if !value.trim().is_empty() && store.set(account, value).is_ok() {
        value.clear();
    }
}

fn strip_optional_secret(store: &Secrets, account: &str, value: &mut Option<String>) {
    if let Some(secret) = value.as_deref().filter(|s| !s.trim().is_empty())
        && store.set(account, secret).is_ok()
    {
        *value = None;
    }
}

impl Settings {
    /// The settings file with secrets in the OS keychain, as the apps use it.
    pub fn load() -> Result<Settings> {
        Settings::load_with(&Secrets::os(), &path())
    }

    /// The settings file as written, secrets included. Tests and headless
    /// callers that want no keychain use this.
    pub fn load_from(path: &Path) -> Result<Settings> {
        Settings::load_with(&Secrets::none(), path)
    }

    /// Reads the file, takes an empty secret from the store and moves a
    /// plaintext one into it, so a 0.2.1 file migrates on first load.
    pub fn load_with(store: &Secrets, path: &Path) -> Result<Settings> {
        let mut settings = match std::fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw).map_err(|e| Error::Toml(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(e.into()),
        };
        let mut moved = false;
        for (env, value) in &mut settings.keys {
            moved |= take_secret(store, &key_account(env), value);
        }
        if let Some(google) = &mut settings.google {
            moved |= take_secret(store, GOOGLE_CLIENT_SECRET, &mut google.client_secret);
            moved |= take_optional_secret(store, GOOGLE_REFRESH_TOKEN, &mut google.refresh_token);
            moved |= take_optional_secret(store, GOOGLE_ACCESS_TOKEN, &mut google.access_token);
        }
        if let Some(email) = &mut settings.email {
            moved |= take_secret(store, EMAIL_PASSWORD, &mut email.password);
        }
        if moved {
            settings.save_with(store, path)?;
        }
        Ok(settings)
    }

    pub fn save(&self) -> Result<()> {
        self.save_with(&Secrets::os(), &path())
    }

    /// Writes the file with secrets included. Tests use this.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        self.write(path)
    }

    /// Writes the file with every secret the store accepted left out, so the
    /// TOML holds what a keychain can't.
    pub fn save_with(&self, store: &Secrets, path: &Path) -> Result<()> {
        let mut disk = self.clone();
        for (env, value) in &mut disk.keys {
            strip_secret(store, &key_account(env), value);
        }
        if let Some(google) = &mut disk.google {
            strip_secret(store, GOOGLE_CLIENT_SECRET, &mut google.client_secret);
            strip_optional_secret(store, GOOGLE_REFRESH_TOKEN, &mut google.refresh_token);
            strip_optional_secret(store, GOOGLE_ACCESS_TOKEN, &mut google.access_token);
        }
        if let Some(email) = &mut disk.email {
            strip_secret(store, EMAIL_PASSWORD, &mut email.password);
        }
        disk.write(path)
    }

    fn write(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let raw = toml::to_string_pretty(self).map_err(|e| Error::Toml(e.to_string()))?;
        let tmp = path.with_extension("toml.tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        std::io::Write::write_all(&mut options.open(&tmp)?, raw.as_bytes())?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn chat_model(&self) -> &str {
        self.chat_model
            .as_deref()
            .unwrap_or(crate::ask::DEFAULT_MODEL)
    }

    /// The model and thinking level for work in a notebook: the notebook's
    /// own where its answer style names them, else these settings'.
    pub fn for_notebook(&self, style: &ChatStyle) -> (String, Thinking) {
        (
            style
                .model
                .clone()
                .unwrap_or_else(|| self.chat_model().to_string()),
            style.thinking.unwrap_or(self.thinking),
        )
    }

    /// The saved key for a provider, else its environment variable.
    /// OpenRouter also falls back to the common `OPENROUTER_API_KEY` name.
    pub fn key(&self, env_name: &str) -> Option<String> {
        let env_value = |name: &str| {
            std::env::var(name)
                .ok()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
        };
        self.keys
            .get(env_name)
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .or_else(|| env_value(env_name))
            .or_else(|| {
                (env_name == "OPEN_ROUTER_API_KEY")
                    .then(|| env_value("OPENROUTER_API_KEY"))
                    .flatten()
            })
    }

    /// Forgets the Google account but keeps the OAuth client, so reconnecting
    /// needn't copy the client id and secret again. The tokens are deleted from
    /// the store, or the next load would bring them back.
    pub fn disconnect_google(&mut self, store: &Secrets) {
        if let Some(google) = &mut self.google {
            google.refresh_token = None;
            google.access_token = None;
            google.expires_at = None;
            google.account = None;
            google.scopes.clear();
        }
        for account in [GOOGLE_REFRESH_TOKEN, GOOGLE_ACCESS_TOKEN] {
            let _ = store.delete(account);
        }
    }

    /// Removes the Google client as well, so a later add starts from scratch.
    pub fn forget_google(&mut self, store: &Secrets) {
        self.google = None;
        for account in [
            GOOGLE_CLIENT_SECRET,
            GOOGLE_REFRESH_TOKEN,
            GOOGLE_ACCESS_TOKEN,
        ] {
            let _ = store.delete(account);
        }
    }

    /// Removes the SMTP configuration and its saved password. A scheduled
    /// digest has nowhere to go without one, so it goes with it.
    pub fn forget_email(&mut self, store: &Secrets) {
        self.email = None;
        self.digest = None;
        let _ = store.delete(EMAIL_PASSWORD);
    }

    /// Forgets a saved provider key and its keychain entry, so removing it in
    /// Settings doesn't leave the secret in the OS store.
    pub fn forget_key(&mut self, store: &Secrets, env: &str) {
        self.keys.remove(env);
        let _ = store.delete(&key_account(env));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_load_back_and_stay_private() {
        let path = std::env::temp_dir()
            .join(format!("maddylab-settings-{}", std::process::id()))
            .join("settings.toml");
        let settings = Settings {
            chat_model: Some("claude-sonnet-5-5".into()),
            thinking: Thinking::Low,
            keys: BTreeMap::from([("ANTHROPIC_API_KEY".into(), "sk-test".into())]),
            ..Default::default()
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), settings);
        let default_path = path.with_file_name("default.toml");
        Settings::default().save_to(&default_path).unwrap();
        assert!(
            !std::fs::read_to_string(&default_path)
                .unwrap()
                .contains("thinking")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn saved_keys_win_over_the_environment_and_blank_keys_count_as_missing() {
        let mut settings = Settings::default();
        settings
            .keys
            .insert("MADDYLAB_TEST_KEY_A".into(), "saved".into());
        settings
            .keys
            .insert("MADDYLAB_TEST_KEY_B".into(), "  ".into());
        assert_eq!(
            settings.key("MADDYLAB_TEST_KEY_A").as_deref(),
            Some("saved")
        );
        assert_eq!(settings.key("MADDYLAB_TEST_KEY_B"), None);
    }

    #[test]
    fn google_tokens_round_trip_and_disconnect_forgets_them_but_keeps_the_client() {
        let path = std::env::temp_dir()
            .join(format!("maddylab-google-{}", std::process::id()))
            .join("settings.toml");
        let settings = Settings {
            google: Some(GoogleAuth {
                client_id: "id.apps.googleusercontent.com".into(),
                client_secret: "client-secret".into(),
                refresh_token: Some("refresh-token".into()),
                access_token: Some("access-token".into()),
                expires_at: Some(1_800_000_000),
                account: Some("reader@example.com".into()),
                scopes: vec!["https://www.googleapis.com/auth/drive.readonly".into()],
            }),
            ..Default::default()
        };
        settings.save_to(&path).unwrap();
        let mut loaded = Settings::load_from(&path).unwrap();
        assert_eq!(loaded, settings);
        assert!(loaded.google.as_ref().unwrap().connected());
        loaded.disconnect_google(&Secrets::none());
        let google = loaded.google.as_ref().unwrap();
        assert!(!google.connected());
        assert_eq!(google.refresh_token, None);
        assert_eq!(google.access_token, None);
        assert_eq!(google.expires_at, None);
        assert_eq!(google.account, None);
        assert!(google.scopes.is_empty());
        assert_eq!(google.client_id, "id.apps.googleusercontent.com");
        assert_eq!(google.client_secret, "client-secret");

        let plain = path.with_file_name("plain.toml");
        Settings::default().save_to(&plain).unwrap();
        assert!(!std::fs::read_to_string(plain).unwrap().contains("google"));
    }

    #[test]
    fn email_settings_round_trip_and_a_default_file_does_not_name_them() {
        let path = std::env::temp_dir()
            .join(format!("maddylab-email-{}", std::process::id()))
            .join("settings.toml");
        let settings = Settings {
            email: Some(crate::email::EmailConfig {
                host: "smtp.example.org".into(),
                port: 587,
                security: crate::email::Security::StartTls,
                username: "reader@example.org".into(),
                password: "app-password".into(),
                from: "MaddyLab <maddylab@example.org>".into(),
                reply_to: None,
            }),
            ..Default::default()
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), settings);

        let plain = path.with_file_name("plain.toml");
        Settings::default().save_to(&plain).unwrap();
        assert!(!std::fs::read_to_string(plain).unwrap().contains("email"));
    }

    #[test]
    fn digest_settings_round_trip_and_the_cadences_are_measured_in_seconds() {
        let path = temp_settings("digest-round-trip");
        let settings = Settings {
            digest: Some(DigestConfig {
                to: "reader@example.org, editor@example.org".into(),
                cadence: Cadence::Weekly,
            }),
            ..Default::default()
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), settings);

        let plain = path.with_file_name("plain.toml");
        Settings::default().save_to(&plain).unwrap();
        assert!(!std::fs::read_to_string(plain).unwrap().contains("digest"));
        assert_eq!(Cadence::Daily.seconds(), 86_400);
        assert_eq!(Cadence::Weekly.seconds(), 604_800);
    }

    fn settings_with_secrets() -> Settings {
        Settings {
            keys: BTreeMap::from([("DEEPSEEK_API_KEY".into(), "sk-deepseek".into())]),
            google: Some(GoogleAuth {
                client_id: "id.apps.googleusercontent.com".into(),
                client_secret: "client-secret".into(),
                refresh_token: Some("refresh-token".into()),
                access_token: Some("access-token".into()),
                expires_at: Some(1_800_000_000),
                account: Some("reader@example.com".into()),
                scopes: vec!["drive".into()],
            }),
            email: Some(crate::email::EmailConfig {
                host: "smtp.example.org".into(),
                port: 587,
                security: crate::email::Security::StartTls,
                username: "reader@example.org".into(),
                password: "app-password".into(),
                from: "MaddyLab <maddylab@example.org>".into(),
                reply_to: None,
            }),
            ..Default::default()
        }
    }

    fn temp_settings(name: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!("maddylab-{name}-{}", std::process::id()))
            .join("settings.toml")
    }

    #[test]
    fn a_keychain_keeps_every_secret_out_of_the_file_and_loads_it_back() {
        let path = temp_settings("keychain-round-trip");
        let settings = settings_with_secrets();
        let store = Secrets::memory();
        settings.save_with(&store, &path).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        for secret in [
            "sk-deepseek",
            "client-secret",
            "refresh-token",
            "access-token",
            "app-password",
        ] {
            assert!(!raw.contains(secret), "{secret} stayed in the file");
        }
        assert!(raw.contains("DEEPSEEK_API_KEY"));
        assert_eq!(Settings::load_with(&store, &path).unwrap(), settings);
    }

    #[test]
    fn a_plaintext_file_migrates_into_the_keychain_on_first_load() {
        let path = temp_settings("keychain-migrate");
        let settings = settings_with_secrets();
        settings.save_to(&path).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("sk-deepseek")
        );

        let store = Secrets::memory();
        assert_eq!(Settings::load_with(&store, &path).unwrap(), settings);

        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("sk-deepseek"));
        assert!(!raw.contains("client-secret"));
        assert!(!raw.contains("app-password"));
        assert_eq!(Settings::load_with(&store, &path).unwrap(), settings);
    }

    #[test]
    fn without_a_keychain_the_file_keeps_its_secrets() {
        let path = temp_settings("keychain-fallback");
        let settings = settings_with_secrets();
        let store = Secrets::none();
        settings.save_with(&store, &path).unwrap();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("sk-deepseek")
        );
        assert_eq!(Settings::load_with(&store, &path).unwrap(), settings);
    }

    #[test]
    fn disconnecting_google_removes_its_tokens_from_the_keychain() {
        let path = temp_settings("keychain-disconnect");
        let store = Secrets::memory();
        settings_with_secrets().save_with(&store, &path).unwrap();

        let mut settings = Settings::load_with(&store, &path).unwrap();
        settings.disconnect_google(&store);
        settings.save_with(&store, &path).unwrap();

        let loaded = Settings::load_with(&store, &path).unwrap();
        let google = loaded.google.unwrap();
        assert!(!google.connected());
        assert_eq!(google.refresh_token, None);
        assert_eq!(google.access_token, None);
        assert_eq!(google.client_secret, "client-secret");
    }

    #[test]
    fn forgetting_google_and_email_deletes_the_stored_secrets() {
        let path = temp_settings("keychain-forget");
        let store = Secrets::memory();
        settings_with_secrets().save_with(&store, &path).unwrap();

        let mut settings = Settings::load_with(&store, &path).unwrap();
        settings.forget_google(&store);
        settings.forget_email(&store);
        settings.save_with(&store, &path).unwrap();

        assert_eq!(store.get("google:client_secret"), Ok(None));
        assert_eq!(store.get("google:refresh_token"), Ok(None));
        assert_eq!(store.get("email:password"), Ok(None));
        let loaded = Settings::load_with(&store, &path).unwrap();
        assert!(loaded.google.is_none());
        assert!(loaded.email.is_none());
    }

    #[test]
    fn the_config_path_reads_the_new_variable_then_the_old_one() {
        let new_path = std::env::temp_dir().join("maddylab-config-new.toml");
        let old_path = std::env::temp_dir().join("maddylab-config-old.toml");
        // SAFETY: no other test reads these variables.
        unsafe {
            std::env::remove_var(CONFIG_ENV);
            std::env::remove_var(LEGACY_CONFIG_ENV);
            std::env::set_var(LEGACY_CONFIG_ENV, &old_path);
            assert_eq!(path(), old_path);
            std::env::set_var(CONFIG_ENV, &new_path);
            assert_eq!(path(), new_path);
            std::env::remove_var(CONFIG_ENV);
            std::env::remove_var(LEGACY_CONFIG_ENV);
        }
    }
}
