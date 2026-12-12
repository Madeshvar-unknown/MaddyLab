//! Google Drive's consent flow: a PKCE state kept in memory, the token
//! exchange at Google, and the settings write that remembers the connection.
//! The callback is a top-level browser navigation, so it is reached with the
//! sign-in cookie rather than the bearer header.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use maddylab_core::gdocs;
use maddylab_core::settings::GoogleAuth;
use serde::{Deserialize, Serialize};

use crate::settings::{SettingsView, settings_view};
use crate::{ApiError, ApiResult, AppState, blocking};

/// How long a started sign-in may take before its state is refused.
const STATE_SECONDS: u64 = 10 * 60;
/// The only Drive permission MaddyLab asks for: read files.
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";

/// A sign-in that started but hasn't come back yet.
struct Pending {
    verifier: String,
    started: u64,
}

/// Pending sign-ins by `state`, so a callback proves it belongs to a start
/// this server made. In memory: a restart loses only an unfinished sign-in.
#[derive(Default)]
pub(crate) struct Pendings {
    by_state: Mutex<HashMap<String, Pending>>,
}

impl Pendings {
    /// Starts a sign-in and returns the `state` to carry through Google and
    /// the PKCE challenge to send with it. The verifier stays here.
    fn begin(&self) -> (String, String) {
        let state = random_hex(16);
        let verifier = random_hex(32);
        let challenge = code_challenge(&verifier);
        self.by_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                state.clone(),
                Pending {
                    verifier,
                    started: crate::unix_now(),
                },
            );
        (state, challenge)
    }

    /// Consumes a state, once, and returns its verifier. An expired or reused
    /// state gives nothing, which refuses the callback.
    fn take(&self, state: &str) -> Option<String> {
        let pending = self
            .by_state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(state)?;
        (crate::unix_now().saturating_sub(pending.started) < STATE_SECONDS)
            .then_some(pending.verifier)
    }

    #[cfg(test)]
    fn insert_for(&self, state: &str, verifier: &str, started: u64) {
        self.by_state.lock().unwrap().insert(
            state.to_string(),
            Pending {
                verifier: verifier.to_string(),
                started,
            },
        );
    }
}

#[derive(Serialize)]
pub(crate) struct Started {
    url: String,
    state: String,
}

pub(crate) async fn start(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Started>> {
    let google = state
        .settings()
        .google
        .clone()
        .filter(GoogleAuth::has_client)
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Add a Google client ID and secret in Settings first.".into(),
            )
        })?;
    let redirect_uri = redirect_uri(&headers)?;
    let (flow_state, challenge) = state.oauth.begin();
    let url = authorization_url(&google.client_id, &redirect_uri, &flow_state, &challenge);
    Ok(Json(Started {
        url,
        state: flow_state,
    }))
}

#[derive(Deserialize)]
pub(crate) struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Google sends the browser here. Verify the state, exchange the code, save
/// the tokens, and send the reader back to Settings.
pub(crate) async fn callback(
    State(state): State<AppState>,
    Query(query): Query<CallbackQuery>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if let Some(error) = query.error {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!("Google refused the sign-in: {error}."),
        ));
    }
    let given = query.state.ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "This sign-in has no state; start again from Settings.".into(),
        )
    })?;
    let verifier = state.oauth.take(&given).ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "This sign-in expired or was already used. Start again from Settings.".into(),
        )
    })?;
    let code = query.code.ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Google didn't return a code. Start again from Settings.".into(),
        )
    })?;
    let google = state
        .settings()
        .google
        .clone()
        .filter(GoogleAuth::has_client)
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "The Google client details are gone. Add them in Settings first.".into(),
            )
        })?;
    let redirect_uri = redirect_uri(&headers)?;
    let tokens = gdocs::exchange_code(
        &google.client_id,
        &google.client_secret,
        &code,
        &redirect_uri,
        &verifier,
    )
    .await?;
    let account = gdocs::account_email(&tokens.access_token).await.ok();
    store_tokens(&state, tokens, account, true).await?;
    Ok(Redirect::to("/settings?google=connected").into_response())
}

pub(crate) async fn disconnect(State(state): State<AppState>) -> ApiResult<Json<SettingsView>> {
    blocking(move || {
        let mut current = state
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mut next = current.clone();
        next.disconnect_google(&state.secrets);
        next.save_with(&state.secrets, &state.settings_path)?;
        *current = next;
        Ok(Json(settings_view(&current)))
    })
    .await
}

/// A live access token for Drive, refreshed shortly before it expires. A
/// refresh token Google rejects clears the connection and asks to reconnect.
pub(crate) async fn access_token(state: &AppState) -> ApiResult<String> {
    let google = state
        .settings()
        .google
        .clone()
        .filter(GoogleAuth::has_client)
        .filter(GoogleAuth::connected)
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Connect Google Drive in Settings first.".into(),
            )
        })?;
    let expires_at = google.expires_at.unwrap_or(0);
    if let Some(token) = google.access_token.as_deref().filter(|t| !t.is_empty())
        && expires_at > crate::unix_now() + 60
    {
        return Ok(token.to_string());
    }
    let refresh = google.refresh_token.as_deref().unwrap_or_default();
    match gdocs::refresh(&google.client_id, &google.client_secret, refresh).await {
        Ok(tokens) => {
            let access = tokens.access_token.clone();
            store_tokens(state, tokens, None, false).await?;
            Ok(access)
        }
        Err(e) if gdocs::needs_reconnect(&e) => {
            clear_connection(state).await?;
            Err(ApiError(StatusCode::UNAUTHORIZED, gdocs::RECONNECT.into()))
        }
        Err(e) => Err(e.into()),
    }
}

/// Saves tokens and, on the consent callback, the account and scope. A
/// refresh keeps the account it already had.
async fn store_tokens(
    state: &AppState,
    tokens: gdocs::Tokens,
    account: Option<String>,
    from_callback: bool,
) -> ApiResult<()> {
    let state = state.clone();
    blocking(move || {
        let mut current = state
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mut next = current.clone();
        let google = next.google.get_or_insert_with(GoogleAuth::default);
        if google.refresh_token.is_none() {
            google.refresh_token = tokens.refresh_token.clone();
        }
        google.access_token = Some(tokens.access_token);
        google.expires_at = Some(crate::unix_now() + tokens.expires_in.unwrap_or(60 * 60));
        if from_callback {
            google.account = account;
            google.scopes = vec![DRIVE_SCOPE.to_string()];
        } else if account.is_some() {
            google.account = account;
        }
        next.save_with(&state.secrets, &state.settings_path)?;
        *current = next;
        Ok(())
    })
    .await
}

async fn clear_connection(state: &AppState) -> ApiResult<()> {
    let state = state.clone();
    blocking(move || {
        let mut current = state
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mut next = current.clone();
        next.disconnect_google(&state.secrets);
        next.save_with(&state.secrets, &state.settings_path)?;
        *current = next;
        Ok(())
    })
    .await
}

/// The exact redirect URI Google must call back: this server, as the browser
/// reached it.
fn redirect_uri(headers: &HeaderMap) -> ApiResult<String> {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .filter(|h| !h.is_empty())
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "This server needs the address it was reached at to finish a Google sign-in."
                    .into(),
            )
        })?;
    let scheme = if headers
        .get("x-forwarded-proto")
        .is_some_and(|p| p == "https")
    {
        "https"
    } else {
        "http"
    };
    Ok(format!("{scheme}://{host}/api/settings/google/callback"))
}

fn authorization_url(client_id: &str, redirect_uri: &str, state: &str, challenge: &str) -> String {
    format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent&state={}&code_challenge={}&code_challenge_method=S256",
        gdocs::AUTH_URL,
        encode(client_id),
        encode(redirect_uri),
        encode(DRIVE_SCOPE),
        encode(state),
        encode(challenge)
    )
}

/// Percent-encodes a query value, keeping only unreserved characters.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The PKCE `S256` challenge: SHA-256 of the verifier, base64url without
/// padding, as RFC 7636 specifies.
fn code_challenge(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    base64url(&Sha256::digest(verifier.as_bytes()))
}

fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(chunk[0]) << 16) | (u32::from(second) << 8) | u32::from(third);
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

/// 32 random bytes as hex: 256 bits for an OAuth state or a PKCE verifier.
fn random_hex(bytes: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let source = std::collections::hash_map::RandomState::new();
    let mut out = String::with_capacity(bytes * 2);
    for i in 0..bytes.div_ceil(8) {
        let mut hasher = source.build_hasher();
        hasher.write_u64(i as u64);
        let value = hasher.finish().to_be_bytes();
        for byte in value.iter().take((bytes - i * 8).min(8)) {
            out.push_str(&format!("{byte:02x}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pkce_challenge_matches_the_rfc_7636_example() {
        assert_eq!(
            code_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn a_started_sign_in_is_single_use_and_expires() {
        let pendings = Pendings::default();
        let (state, challenge) = pendings.begin();
        assert_eq!(state.len(), 32);
        assert_eq!(challenge.len(), 43);
        assert!(pendings.take(&state).is_some());
        assert!(pendings.take(&state).is_none(), "a state works once");

        let pendings = Pendings::default();
        pendings.insert_for("old", "verifier", crate::unix_now() - STATE_SECONDS);
        assert!(pendings.take("old").is_none(), "an old state is refused");
    }

    #[test]
    fn the_consent_url_asks_only_for_read_access_and_uses_pkce() {
        let url = authorization_url(
            "id.apps.googleusercontent.com",
            "http://127.0.0.1:7492/api/settings/google/callback",
            "state123",
            "challenge123",
        );
        assert!(
            url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.readonly"),
            "{url}"
        );
        assert!(url.contains("access_type=offline"), "{url}");
        assert!(url.contains("prompt=consent"), "{url}");
        assert!(url.contains("code_challenge_method=S256"), "{url}");
        assert!(
            url.contains(
                "redirect_uri=http%3A%2F%2F127.0.0.1%3A7492%2Fapi%2Fsettings%2Fgoogle%2Fcallback"
            ),
            "{url}"
        );
    }
}
