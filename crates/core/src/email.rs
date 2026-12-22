//! Sending notebook output through SMTP. Configuration keeps the password in
//! `settings.toml` (readable only by the user's account); errors are scrubbed
//! so credentials never reach a response or a log.

use lettre::message::{Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::AsyncSmtpTransport;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The largest message MaddyLab will send, covering both the plain and the
/// HTML version of the body.
pub const BODY_MAX: usize = 2 * 1024 * 1024;

/// How many people one message may go to.
pub const RECIPIENTS_MAX: usize = 5;

/// How the connection to the SMTP server is protected.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Security {
    /// Upgrade a plain connection with STARTTLS, usually on port 587.
    #[default]
    #[serde(rename = "starttls")]
    StartTls,
    /// Connect over TLS from the first byte, usually on port 465.
    #[serde(rename = "implicit")]
    ImplicitTls,
    /// Plain SMTP, accepted only for a loopback development server.
    #[serde(rename = "none")]
    None,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailConfig {
    pub host: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub security: Security,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
}

impl EmailConfig {
    /// A configuration the transport can use.
    pub fn validate(&self) -> Result<()> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err(Error::Invalid("Enter the SMTP server address.".into()));
        }
        if self.port == 0 {
            return Err(Error::Invalid("Enter the SMTP server port.".into()));
        }
        self.from.parse::<Mailbox>().map_err(|e| {
            Error::Invalid(format!("“{}” isn't a valid sender address: {e}", self.from))
        })?;
        if let Some(reply_to) = &self.reply_to
            && !reply_to.trim().is_empty()
        {
            reply_to.parse::<Mailbox>().map_err(|e| {
                Error::Invalid(format!("“{reply_to}” isn't a valid reply-to address: {e}"))
            })?;
        }
        if self.security == Security::None && !loopback(host) {
            return Err(Error::Invalid(
                "Plain SMTP is allowed only for a server on this machine.".into(),
            ));
        }
        Ok(())
    }

    fn scrubbed(&self, message: impl std::fmt::Display) -> String {
        let mut message = message.to_string();
        if !self.password.is_empty() {
            message = message.replace(&self.password, "***");
        }
        message
    }
}

fn loopback(host: &str) -> bool {
    let host = host.trim().trim_matches(['[', ']']);
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("127.")
}

/// Addresses that would end the header early or split it into two.
fn valid_header(value: &str) -> bool {
    !value.contains('\r') && !value.contains('\n')
}

/// Splits a composed `to` field into mailboxes: people type several addresses
/// separated by commas or semicolons. More than `max` is refused, as is
/// anything that isn't one mailbox, before any message goes out.
pub fn recipients(to: &str, max: usize) -> Result<Vec<String>> {
    let addresses: Vec<String> = to
        .split([',', ';'])
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .map(str::to_string)
        .collect();
    if addresses.is_empty() {
        return Err(Error::Invalid("Type an email address to send to.".into()));
    }
    if addresses.len() > max {
        return Err(Error::Invalid(format!(
            "Send to at most {max} addresses at once."
        )));
    }
    for address in &addresses {
        if !valid_header(address) {
            return Err(Error::Invalid(
                "An email address can't contain a line break.".into(),
            ));
        }
        address.parse::<Mailbox>().map_err(|e| {
            Error::Invalid(format!("“{address}” isn't a valid recipient address: {e}"))
        })?;
    }
    Ok(addresses)
}

/// Sends a multipart alternative message: the same content as plain text and
/// as HTML. `to` is one mailbox; callers sending to several call this once per
/// recipient.
pub async fn send(
    config: &EmailConfig,
    to: &str,
    subject: &str,
    text: &str,
    html: &str,
) -> Result<()> {
    config.validate()?;
    if !valid_header(to) || !valid_header(subject) {
        return Err(Error::Invalid(
            "An email address or subject can't contain a line break.".into(),
        ));
    }
    if text.len() + html.len() > BODY_MAX {
        return Err(Error::Invalid(format!(
            "The message is larger than the {} MB limit.",
            BODY_MAX >> 20
        )));
    }
    let from = config
        .from
        .parse::<Mailbox>()
        .map_err(|e| Error::Invalid(format!("That sender address is invalid: {e}")))?;
    let to = to
        .trim()
        .parse::<Mailbox>()
        .map_err(|e| Error::Invalid(format!("“{to}” isn't a valid recipient address: {e}")))?;
    let mut builder = Message::builder().from(from).to(to).subject(subject);
    if let Some(reply_to) = config.reply_to.as_deref().map(str::trim)
        && !reply_to.is_empty()
    {
        if !valid_header(reply_to) {
            return Err(Error::Invalid(
                "A reply-to address can't contain a line break.".into(),
            ));
        }
        builder = builder.reply_to(
            reply_to
                .parse()
                .map_err(|e| Error::Invalid(format!("That reply-to address is invalid: {e}")))?,
        );
    }
    let email = builder
        .multipart(
            MultiPart::alternative()
                .singlepart(SinglePart::plain(text.to_string()))
                .singlepart(SinglePart::html(html.to_string())),
        )
        .map_err(|e| Error::Invalid(format!("Couldn't build the email: {e}")))?;

    let builder = match config.security {
        Security::StartTls => {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(config.host.trim())
                .map_err(|e| Error::Http(config.scrubbed(e)))?
        }
        Security::ImplicitTls => AsyncSmtpTransport::<Tokio1Executor>::relay(config.host.trim())
            .map_err(|e| Error::Http(config.scrubbed(e)))?,
        Security::None => {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(config.host.trim())
        }
    }
    .port(config.port);
    let transport = if config.username.trim().is_empty() {
        builder.build()
    } else {
        builder
            .credentials(Credentials::new(
                config.username.trim().to_string(),
                config.password.trim().to_string(),
            ))
            .build()
    };
    transport
        .send(email)
        .await
        .map_err(|e| Error::Http(config.scrubbed(e)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> EmailConfig {
        EmailConfig {
            host: "127.0.0.1".into(),
            port: 1025,
            security: Security::None,
            from: "MaddyLab <maddylab@example.org>".into(),
            ..Default::default()
        }
    }

    #[test]
    fn plain_smtp_is_only_for_loopback() {
        assert!(config().validate().is_ok());
        let mut remote = config();
        remote.security = Security::None;
        remote.host = "smtp.example.org".into();
        assert!(
            remote
                .validate()
                .unwrap_err()
                .to_string()
                .contains("this machine")
        );
    }

    #[test]
    fn header_breaks_and_an_empty_host_are_refused() {
        assert!(valid_header("reader@example.org"));
        assert!(!valid_header(
            "reader@example.org\r\nBcc: other@example.org"
        ));
        let mut empty = config();
        empty.host.clear();
        assert!(empty.validate().is_err());
        empty.port = 0;
        assert!(empty.validate().is_err());
    }

    #[test]
    fn the_configured_password_is_scrubbed_from_errors() {
        let mut config = config();
        config.password = "app-password".into();
        assert_eq!(
            config.scrubbed("authentication failed: app-password"),
            "authentication failed: ***"
        );
    }

    #[test]
    fn recipients_are_split_validated_and_capped() {
        let list = recipients("a@example.org, b@example.org; c@example.org", 5).unwrap();
        assert_eq!(list, ["a@example.org", "b@example.org", "c@example.org"]);
        assert!(recipients(" ", 5).is_err());
        assert!(recipients("not-an-address", 5).is_err());
        assert!(recipients("a@example.org\r\nBcc: b@example.org", 5).is_err());
        let six =
            "a@example.org,b@example.org,c@example.org,d@example.org,e@example.org,f@example.org";
        let error = recipients(six, 5).unwrap_err();
        assert!(error.to_string().contains("at most 5"), "{error}");
    }

    #[test]
    fn a_message_over_the_limit_is_refused_before_building() {
        let config = config();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let error = runtime
            .block_on(send(
                &config,
                "reader@example.org",
                "Test",
                &"x".repeat(BODY_MAX),
                "<p/>",
            ))
            .unwrap_err();
        assert!(error.to_string().contains("2 MB"));
    }
}
