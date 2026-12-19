//! Google Drive: the OAuth token exchange, a name search, and the export that
//! turns a Doc into Markdown. Only the Drive read scope is requested.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
const FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
/// The MIME type that marks a Drive file as a Google Doc.
const DOC_MIME: &str = "application/vnd.google-apps.document";
const TIMEOUT: Duration = Duration::from_secs(20);

/// Said whenever Google no longer accepts the refresh token.
pub const RECONNECT: &str = "Reconnect Google Drive in Settings.";

/// What the token endpoint returns. A refresh has no new refresh token.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Tokens {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_in: Option<u64>,
}

pub fn reconnect_error() -> Error {
    Error::Invalid(RECONNECT.to_string())
}

/// Whether an error means the stored refresh token is dead, so the
/// connection should be cleared and the reader asked to connect again.
pub fn needs_reconnect(error: &Error) -> bool {
    matches!(error, Error::Invalid(message) if message == RECONNECT)
}

/// Exchanges the code from the consent page for tokens, proving this server
/// started the flow with the same PKCE verifier.
pub async fn exchange_code(
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
) -> Result<Tokens> {
    let form = [
        ("code", code),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ];
    token_request(&form).await
}

/// Renews an access token. Google may omit the refresh token, in which case
/// the caller keeps the one it has.
pub async fn refresh(client_id: &str, client_secret: &str, refresh_token: &str) -> Result<Tokens> {
    let form = [
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ];
    token_request(&form).await
}

async fn token_request(form: &[(&str, &str)]) -> Result<Tokens> {
    let client = crate::http::client()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| Error::Http(e.to_string()))?;
    let response = client
        .post(TOKEN_URL)
        .form(form)
        .send()
        .await
        .map_err(|e| Error::Http(format!("Couldn't reach Google to finish the sign-in: {e}")))?;
    let status = response.status().as_u16();
    let body = response.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(oauth_error(status, &body));
    }
    serde_json::from_str(&body)
        .map_err(|_| Error::Http("Google's sign-in answer wasn't readable.".into()))
}

#[derive(Deserialize)]
struct OAuthError {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

/// A readable reason for a refused token request, with a dead refresh token
/// asking the reader to reconnect and nothing else leaking a secret.
fn oauth_error(status: u16, body: &str) -> Error {
    let parsed: Option<OAuthError> = serde_json::from_str(body).ok();
    let code = parsed.as_ref().and_then(|e| e.error.clone());
    let description = parsed.as_ref().and_then(|e| e.error_description.clone());
    if status == 401 || code.as_deref() == Some("invalid_grant") {
        return reconnect_error();
    }
    let reason = description
        .or(code)
        .unwrap_or_else(|| format!("Google answered with an error ({status})."));
    Error::Invalid(format!("Google refused the sign-in: {reason}"))
}

/// The address of the connected Google account, for Settings to name.
pub async fn account_email(access_token: &str) -> Result<String> {
    let client = crate::http::client()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| Error::Http(e.to_string()))?;
    let response = client
        .get(USERINFO_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| Error::Http(format!("Couldn't reach Google to read the account: {e}")))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(status_error(status));
    }
    #[derive(Deserialize)]
    struct UserInfo {
        #[serde(default)]
        email: Option<String>,
    }
    let info: UserInfo = response
        .json()
        .await
        .map_err(|_| Error::Http("Google's account answer wasn't readable.".into()))?;
    info.email
        .ok_or_else(|| Error::Invalid("Google didn't say which account signed in.".into()))
}

/// One Drive file, as the file list names it.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Doc {
    pub id: String,
    pub name: String,
    #[serde(default, rename = "modifiedTime")]
    pub modified_time: Option<String>,
    #[serde(default, rename = "webViewLink")]
    pub web_view_link: Option<String>,
}

#[derive(Deserialize)]
struct FileList {
    #[serde(default)]
    files: Vec<Doc>,
}

/// The Drive API with one account's access token. `new` talks to Google;
/// `at` talks to any Drive-compatible address, which is what tests use.
pub struct Drive<'a> {
    base: &'a str,
    token: &'a str,
}

impl<'a> Drive<'a> {
    pub fn new(token: &'a str) -> Self {
        Self {
            base: FILES_URL,
            token,
        }
    }

    pub fn at(base: &'a str, token: &'a str) -> Self {
        Self { base, token }
    }

    /// Google Docs in the account whose name contains `query`.
    pub async fn search(&self, query: &str) -> Result<Vec<Doc>> {
        let pattern = format!(
            "mimeType='{DOC_MIME}' and trashed=false and name contains '{}'",
            escape(query)
        );
        let mut url = self.url()?;
        url.query_pairs_mut()
            .append_pair("q", &pattern)
            .append_pair("fields", "files(id,name,modifiedTime,webViewLink)")
            .append_pair("pageSize", "25");
        let response = self.get(url).await?;
        let body = response
            .bytes()
            .await
            .map_err(|_| Error::Http("Google Drive's answer stopped partway through.".into()))?;
        let list: FileList = serde_json::from_slice(&body)
            .map_err(|_| Error::Http("Google Drive's answer wasn't readable.".into()))?;
        Ok(list.files)
    }

    /// One file's name and link, for a Doc added by its address.
    pub async fn file(&self, file_id: &str) -> Result<Doc> {
        let mut url = self.url()?;
        url.path_segments_mut()
            .map_err(|_| Error::Http("Google Drive's address wasn't usable.".into()))?
            .push(file_id);
        url.query_pairs_mut()
            .append_pair("fields", "id,name,modifiedTime,webViewLink");
        let response = self.get(url).await?;
        response
            .json()
            .await
            .map_err(|_| Error::Http("Google Drive's answer wasn't readable.".into()))
    }

    /// A Doc's text as Markdown, which Drive's export renders from the document.
    pub async fn export(&self, file_id: &str) -> Result<String> {
        let mut url = self.url()?;
        url.path_segments_mut()
            .map_err(|_| Error::Http("Google Drive's address wasn't usable.".into()))?
            .push(file_id)
            .push("export");
        url.query_pairs_mut()
            .append_pair("mimeType", "text/markdown");
        let response = self.get(url).await?;
        let bytes = response
            .bytes()
            .await
            .map_err(|_| Error::Http("Google Drive's answer stopped partway through.".into()))?;
        String::from_utf8(bytes.to_vec()).map_err(|_| {
            Error::Invalid("Google returned this Doc in a form that isn't text.".to_string())
        })
    }

    fn url(&self) -> Result<reqwest::Url> {
        reqwest::Url::parse(self.base)
            .map_err(|_| Error::Http("Google Drive's address wasn't usable.".into()))
    }

    /// A GET of a Drive API URL, retrying a lost connection, an overloaded
    /// server or Google's rate limit. A non-2xx answer becomes a
    /// status-readable error; the token is never part of one.
    async fn get(&self, url: reqwest::Url) -> Result<reqwest::Response> {
        let client = crate::http::client()
            .timeout(TIMEOUT)
            .build()
            .map_err(|e| Error::Http(e.to_string()))?;
        crate::retry::with_retries(
            || async {
                client
                    .get(url.clone())
                    .bearer_auth(self.token)
                    .send()
                    .await
                    .and_then(reqwest::Response::error_for_status)
            },
            |e: &reqwest::Error| {
                let status = e.status().map(|s| s.as_u16());
                crate::retry::transient_status(status) || status == Some(429)
            },
        )
        .await
        .map_err(|e| match e.status() {
            Some(status) => status_error(status.as_u16()),
            None => Error::Http(
                "Couldn't reach Google Drive. Check the connection and try again.".into(),
            ),
        })
    }
}

/// The address a Doc is stored under, so its link and its id name one source.
pub fn doc_url(file_id: &str) -> String {
    format!("https://docs.google.com/document/d/{file_id}/edit")
}

/// The file id in a Docs link, or a bare id pasted as one. A link may carry a
/// `/u/0/` between the document and `/d/`; the id runs to the next separator.
pub fn document_id(input: &str) -> Option<&str> {
    let input = input.trim();
    if let Some(start) = input.find("docs.google.com/document") {
        let rest = &input[start..];
        let after_d = &rest[rest.find("/d/")? + 3..];
        let end = after_d.find(['/', '?', '#']).unwrap_or(after_d.len());
        return (end > 0).then(|| &after_d[..end]);
    }
    let bare = !input.is_empty()
        && input.len() >= 10
        && input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    bare.then_some(input)
}

/// A Drive query string literal: backslash and quote are the only escapes.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == '\'' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// How a Drive or account request failure reads to the reader.
pub(crate) fn status_error(status: u16) -> Error {
    match status {
        401 => reconnect_error(),
        403 | 404 => {
            Error::Invalid("That Google Doc wasn't found, or this account can't open it.".into())
        }
        429 => Error::Http("Google is asking MaddyLab to slow down. Try again in a moment.".into()),
        code => Error::Http(format!("Google answered with an error ({code}).")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_token_says_to_reconnect_and_other_refusals_stay_readable() {
        let dead = oauth_error(
            400,
            r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#,
        );
        assert!(needs_reconnect(&dead));
        assert_eq!(dead.to_string(), RECONNECT);

        let refused = oauth_error(400, r#"{"error":"access_denied"}"#);
        assert!(!needs_reconnect(&refused));
        assert!(refused.to_string().contains("access_denied"), "{refused}");

        assert!(needs_reconnect(&status_error(401)));
        assert!(
            status_error(403)
                .to_string()
                .contains("wasn't found or this account can't open it")
                || status_error(403).to_string().contains("can't open it")
        );
        assert!(status_error(500).to_string().contains("(500)"));
    }

    #[test]
    fn tokens_parse_with_and_without_a_new_refresh_token() {
        let first: Tokens =
            serde_json::from_str(r#"{"access_token":"a","refresh_token":"r","expires_in":3599}"#)
                .unwrap();
        assert_eq!(first.refresh_token.as_deref(), Some("r"));
        let renewed: Tokens =
            serde_json::from_str(r#"{"access_token":"b","expires_in":3599}"#).unwrap();
        assert_eq!(renewed.refresh_token, None);
        assert_eq!(renewed.expires_in, Some(3599));
    }

    #[test]
    fn a_docs_link_yields_its_file_id_and_a_bare_id_is_taken_as_one() {
        let id = "1AbC_dEf-GhI234567890abcdefghijklmnopqrst";
        assert_eq!(
            document_id(&format!(
                "https://docs.google.com/document/d/{id}/edit?usp=sharing"
            )),
            Some(id)
        );
        assert_eq!(
            document_id(&format!("https://docs.google.com/document/u/0/d/{id}")),
            Some(id)
        );
        assert_eq!(document_id(id), Some(id));
        assert_eq!(document_id(&doc_url(id)), Some(id));
        assert_eq!(document_id("  https://example.com/notes  "), None);
        assert_eq!(document_id("course notes"), None);
        assert_eq!(document_id("https://docs.google.com/document/d/"), None);
    }

    #[test]
    fn a_drive_query_escapes_quotes_and_backslashes() {
        assert_eq!(escape("bird's nest"), "bird\\'s nest");
        assert_eq!(escape("a\\b"), "a\\\\b");
    }

    #[test]
    fn a_file_list_reads_the_fields_the_search_asks_for() {
        let list: FileList = serde_json::from_str(
            r#"{"files":[{"id":"a","name":"Birds","modifiedTime":"2026-01-01T00:00:00Z","webViewLink":"https://docs.google.com/document/d/a/edit"}]}"#,
        )
        .unwrap();
        let doc = &list.files[0];
        assert_eq!(doc.name, "Birds");
        assert_eq!(doc.modified_time.as_deref(), Some("2026-01-01T00:00:00Z"));
        assert_eq!(
            doc.web_view_link.as_deref(),
            Some("https://docs.google.com/document/d/a/edit")
        );
    }
}
