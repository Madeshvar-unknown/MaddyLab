//! Settings: the chat model, provider keys and web search, with keys never sent back.

use std::collections::BTreeMap;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use maddylab_core::ask;
use maddylab_core::email::{self, Security};
use maddylab_core::ocr::OcrScript;
use maddylab_core::search::{self, ImageBackend, SearchSettings};
use maddylab_core::settings::{self, Cadence, DigestConfig, ModelProfile, Settings, Thinking};
use serde::{Deserialize, Serialize};

use crate::{ApiError, ApiResult, AppState, Body, blocking};

#[derive(Serialize)]
struct ProviderView {
    name: &'static str,
    key_env: &'static str,
    /// A key is saved in Settings or set in the environment.
    has_key: bool,
    /// The key is saved in Settings, so Settings can remove it.
    saved: bool,
}

/// Settings as the UI sees them. Keys never leave the server.
#[derive(Serialize)]
pub(crate) struct SettingsView {
    chat_model: String,
    default_model: &'static str,
    helper_model: Option<String>,
    thinking: Thinking,
    profiles: Vec<ModelProfile>,
    ocr_script: OcrScript,
    providers: Vec<ProviderView>,
    search: SearchSettings,
    /// Search services that take a key.
    search_keys: Vec<ProviderView>,
    image_backend: ImageBackend,
    google_cx: Option<String>,
    /// Image services that take a key.
    image_keys: Vec<ProviderView>,
    model_server: Option<String>,
    google: Option<GoogleView>,
    email: Option<EmailView>,
    digest: Option<DigestView>,
}

/// The scheduled digest as the UI sees it.
#[derive(Serialize)]
struct DigestView {
    to: String,
    cadence: Cadence,
}

/// The Google connection as the UI sees it: no client secret, no tokens.
#[derive(Serialize)]
struct GoogleView {
    connected: bool,
    account: Option<String>,
    expires_at: Option<u64>,
}

/// The SMTP settings as the UI sees them: the password is never sent back,
/// only whether one is stored.
#[derive(Serialize)]
struct EmailView {
    host: String,
    port: u16,
    security: Security,
    username: String,
    from: String,
    reply_to: Option<String>,
    has_password: bool,
}

pub(crate) fn settings_view(settings: &Settings) -> SettingsView {
    let view = |(name, key_env): (&'static str, &'static str)| ProviderView {
        name,
        key_env,
        has_key: settings.key(key_env).is_some(),
        saved: settings
            .keys
            .get(key_env)
            .is_some_and(|k| !k.trim().is_empty()),
    };
    SettingsView {
        chat_model: settings.chat_model().to_string(),
        default_model: ask::DEFAULT_MODEL,
        helper_model: settings.helper_model.clone(),
        thinking: settings.thinking,
        profiles: settings.profiles.clone(),
        ocr_script: settings.ocr_script,
        providers: settings::providers().into_iter().map(view).collect(),
        search: settings.search.clone(),
        search_keys: search::KEYS.into_iter().map(view).collect(),
        image_backend: settings.image_backend,
        google_cx: settings.google_cx.clone(),
        image_keys: search::IMAGE_KEYS.into_iter().map(view).collect(),
        model_server: settings.model_server.clone(),
        google: settings.google.as_ref().map(|google| GoogleView {
            connected: google.connected(),
            account: google.account.clone(),
            expires_at: google.expires_at,
        }),
        email: settings.email.as_ref().map(|email| EmailView {
            host: email.host.clone(),
            port: email.port,
            security: email.security,
            username: email.username.clone(),
            from: email.from.clone(),
            reply_to: email.reply_to.clone(),
            has_password: !email.password.trim().is_empty(),
        }),
        digest: settings.digest.as_ref().map(|digest| DigestView {
            to: digest.to.clone(),
            cadence: digest.cadence,
        }),
    }
}

pub(crate) async fn get_settings(State(state): State<AppState>) -> Json<SettingsView> {
    Json(settings_view(&state.settings()))
}

#[derive(Deserialize)]
pub(crate) struct ModelsQuery {
    provider: String,
}

#[derive(Serialize)]
pub(crate) struct ModelsView {
    provider: String,
    models: Vec<String>,
}

/// Lists available models from a provider or the user's own server.
pub(crate) async fn list_models(
    State(state): State<AppState>,
    Query(query): Query<ModelsQuery>,
) -> ApiResult<Json<ModelsView>> {
    let (provider, models) = ask::list_models(state.settings.clone(), &query.provider).await?;
    Ok(Json(ModelsView { provider, models }))
}

#[derive(Serialize)]
pub(crate) struct ModelTest {
    provider: String,
}

/// Sends the model in Settings one short message.
pub(crate) async fn test_model(State(state): State<AppState>) -> ApiResult<Json<ModelTest>> {
    let model = state.settings().chat_model().to_string();
    let client = ask::client(state.settings.clone())?;
    let provider = ask::check_model(&client, &model).await?;
    Ok(Json(ModelTest { provider }))
}

#[derive(Serialize)]
pub(crate) struct EmailTest {
    to: String,
}

/// Sends one fixed message through the configured SMTP server, so the reader
/// can check it before sending a chat. At most one test every ten seconds,
/// whichever reader asks.
pub(crate) async fn test_email(State(state): State<AppState>) -> ApiResult<Json<EmailTest>> {
    let config = state.settings().email.clone().ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Configure email in Settings first.".into(),
        )
    })?;
    {
        let last = state
            .email_tests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = *last
            && at.elapsed() < Duration::from_secs(10)
        {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "Wait a few seconds before sending another test.".into(),
            ));
        }
    }
    let to = config
        .reply_to
        .clone()
        .filter(|address| !address.trim().is_empty())
        .unwrap_or_else(|| config.from.clone());
    email::send(
        &config,
        &to,
        "MaddyLab test email",
        "MaddyLab can send notebook chats and notes through this server.",
        "<p>MaddyLab can send notebook chats and notes through this server.</p>",
    )
    .await?;
    *state
        .email_tests
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    Ok(Json(EmailTest { to }))
}

#[derive(Deserialize)]
pub(crate) struct SettingsUpdate {
    /// An empty name means the default model.
    chat_model: Option<String>,
    /// An empty name clears the helper model (falls back to `chat_model`).
    helper_model: Option<String>,
    thinking: Option<Thinking>,
    profiles: Option<Vec<ModelProfile>>,
    ocr_script: Option<OcrScript>,
    /// By key variable. An empty key removes the saved one.
    #[serde(default)]
    keys: BTreeMap<String, String>,
    search: Option<SearchSettings>,
    image_backend: Option<ImageBackend>,
    /// An empty value clears the engine id.
    google_cx: Option<String>,
    /// An empty address means Ollama on this device.
    model_server: Option<String>,
    /// The OAuth client for Google Drive. An empty value clears it; tokens
    /// are set only by the consent callback.
    google: Option<GoogleClient>,
    /// SMTP settings. An empty host or sender clears the block; an empty
    /// password keeps the stored one.
    email: Option<EmailUpdate>,
    /// A scheduled digest. An empty recipient list turns it off.
    digest: Option<DigestUpdate>,
}

#[derive(Deserialize)]
struct GoogleClient {
    client_id: Option<String>,
    client_secret: Option<String>,
}

#[derive(Deserialize)]
struct EmailUpdate {
    host: Option<String>,
    port: Option<u16>,
    security: Option<Security>,
    username: Option<String>,
    /// Empty keeps the stored password, so the UI never has to echo it.
    password: Option<String>,
    from: Option<String>,
    reply_to: Option<String>,
}

#[derive(Deserialize)]
struct DigestUpdate {
    to: Option<String>,
    cadence: Option<Cadence>,
}

pub(crate) async fn put_settings(
    State(state): State<AppState>,
    Body(update): Body<SettingsUpdate>,
) -> ApiResult<Json<SettingsView>> {
    let mut known = settings::providers();
    known.extend(search::KEYS);
    known.extend(search::IMAGE_KEYS);
    if let Some(name) = update
        .keys
        .keys()
        .find(|k| !known.iter().any(|(_, env)| env == k))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("No provider takes a key named {name}."),
        ));
    }
    if let Some(address) = update.model_server.as_deref().map(str::trim)
        && !address.is_empty()
        && ask::server_endpoint(address).is_none()
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("“{address}” isn't a server address. Use one like http://192.168.1.20:11434."),
        ));
    }
    blocking(move || {
        let mut current = state
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mut next = current.clone();
        if let Some(model) = update.chat_model {
            let model = model.trim();
            next.chat_model = (!model.is_empty()).then(|| model.to_string());
        }
        if let Some(helper) = update.helper_model {
            let helper = helper.trim();
            next.helper_model = (!helper.is_empty()).then(|| helper.to_string());
        }
        if let Some(thinking) = update.thinking {
            next.thinking = thinking;
        }
        if let Some(profiles) = update.profiles {
            next.profiles = profiles
                .into_iter()
                .filter_map(|p| {
                    let name = p.name.trim().to_string();
                    let model = p.model.trim().to_string();
                    (!name.is_empty() && !model.is_empty()).then_some(ModelProfile {
                        name,
                        model,
                        thinking: p.thinking,
                    })
                })
                .take(50)
                .collect();
        }
        if let Some(ocr_script) = update.ocr_script {
            next.ocr_script = ocr_script;
        }
        if let Some(search) = update.search {
            next.search = search;
        }
        if let Some(backend) = update.image_backend {
            next.image_backend = backend;
        }
        if let Some(cx) = update.google_cx {
            let cx = cx.trim();
            next.google_cx = (!cx.is_empty()).then(|| cx.to_string());
        }
        if let Some(address) = update.model_server {
            let address = address.trim();
            next.model_server = (!address.is_empty()).then(|| address.to_string());
        }
        if let Some(google) = update.google {
            let mut auth = next.google.take().unwrap_or_default();
            if let Some(id) = google.client_id {
                auth.client_id = id.trim().to_string();
            }
            if let Some(secret) = google.client_secret {
                auth.client_secret = secret.trim().to_string();
            }
            if !auth.client_id.is_empty() || !auth.client_secret.is_empty() || auth.connected() {
                next.google = Some(auth);
            } else {
                next.forget_google(&state.secrets);
            }
        }
        if let Some(email) = update.email {
            let mut config = next.email.take().unwrap_or_default();
            if let Some(host) = email.host {
                config.host = host.trim().to_string();
            }
            if let Some(port) = email.port {
                config.port = port;
            }
            if let Some(security) = email.security {
                config.security = security;
            }
            if let Some(username) = email.username {
                config.username = username.trim().to_string();
            }
            // App passwords often arrive with spaces around them, so a blank
            // field means "keep the one already saved", not "erase it".
            if let Some(password) = email.password {
                let password = password.trim();
                if !password.is_empty() {
                    config.password = password.to_string();
                }
            }
            if let Some(from) = email.from {
                config.from = from.trim().to_string();
            }
            if let Some(reply_to) = email.reply_to {
                let reply_to = reply_to.trim();
                config.reply_to = (!reply_to.is_empty()).then(|| reply_to.to_string());
            }
            if config.host.is_empty() || config.from.is_empty() {
                next.forget_email(&state.secrets);
            } else {
                config.validate()?;
                next.email = Some(config);
            }
        }
        if let Some(digest) = update.digest {
            let to = digest.to.unwrap_or_else(|| {
                next.digest
                    .as_ref()
                    .map(|d| d.to.clone())
                    .unwrap_or_default()
            });
            let to = to.trim();
            if to.is_empty() {
                next.digest = None;
            } else {
                if next.email.is_none() {
                    return Err(ApiError(
                        StatusCode::BAD_REQUEST,
                        "Configure email in Settings before turning on a digest.".into(),
                    ));
                }
                let recipients = email::recipients(to, email::RECIPIENTS_MAX)?;
                let cadence = digest
                    .cadence
                    .or_else(|| next.digest.as_ref().map(|d| d.cadence))
                    .unwrap_or_default();
                next.digest = Some(DigestConfig {
                    to: recipients.join(", "),
                    cadence,
                });
            }
        }
        for (env, key) in update.keys {
            match key.trim() {
                "" => next.forget_key(&state.secrets, &env),
                key => {
                    next.keys.insert(env, key.to_string());
                }
            };
        }
        next.save_with(&state.secrets, &state.settings_path)?;
        *current = next;
        Ok(Json(settings_view(&current)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use maddylab_core::settings::GoogleAuth;

    #[test]
    fn the_settings_view_names_the_account_but_never_carries_a_token() {
        let settings = Settings {
            google: Some(GoogleAuth {
                client_id: "id.apps.googleusercontent.com".into(),
                client_secret: "client-secret".into(),
                refresh_token: Some("refresh-secret".into()),
                access_token: Some("access-secret".into()),
                expires_at: Some(1_800_000_000),
                account: Some("reader@example.com".into()),
                scopes: vec!["https://www.googleapis.com/auth/drive.readonly".into()],
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings_view(&settings)).unwrap();
        assert!(json.contains(r#""connected":true"#), "{json}");
        assert!(json.contains("reader@example.com"), "{json}");
        assert!(json.contains("1800000000"), "{json}");
        for secret in ["client-secret", "refresh-secret", "access-secret"] {
            assert!(!json.contains(secret), "{secret} in {json}");
        }
    }

    #[test]
    fn an_unconnected_google_client_is_not_connected_and_keeps_its_secret_out() {
        let settings = Settings {
            google: Some(GoogleAuth {
                client_id: "id.apps.googleusercontent.com".into(),
                client_secret: "client-secret".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings_view(&settings)).unwrap();
        assert!(json.contains(r#""connected":false"#), "{json}");
        assert!(!json.contains("client-secret"), "{json}");
    }

    #[test]
    fn the_settings_view_names_the_smtp_server_but_never_its_password() {
        let settings = Settings {
            email: Some(email::EmailConfig {
                host: "smtp.example.org".into(),
                port: 587,
                security: Security::StartTls,
                username: "reader@example.org".into(),
                password: "app-password".into(),
                from: "MaddyLab <maddylab@example.org>".into(),
                reply_to: Some("reader@example.org".into()),
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&settings_view(&settings)).unwrap();
        assert!(json.contains("smtp.example.org"), "{json}");
        assert!(json.contains(r#""has_password":true"#), "{json}");
        assert!(!json.contains("app-password"), "{json}");
    }
}
