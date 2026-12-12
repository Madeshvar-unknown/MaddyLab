//! Sends one message through a tiny SMTP sink on loopback, so the whole
//! `email::send` path runs without MailHog. The sink understands just enough
//! SMTP for `lettre`'s plain transport to finish a transaction.

use maddylab_core::email::{self, EmailConfig, Security};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// Answers one client until QUIT, then returns the DATA body it received.
async fn sink() -> (u16, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        write.write_all(b"220 localhost ESMTP\r\n").await.unwrap();
        let mut body = String::new();
        while let Some(line) = lines.next_line().await.unwrap() {
            let command = line.to_ascii_uppercase();
            if command.starts_with("EHLO") || command.starts_with("HELO") {
                write
                    .write_all(b"250-localhost\r\n250-8BITMIME\r\n250 SMTPUTF8\r\n")
                    .await
                    .unwrap();
            } else if command.starts_with("MAIL FROM")
                || command.starts_with("RCPT TO")
                || command == "RSET"
            {
                write.write_all(b"250 OK\r\n").await.unwrap();
            } else if command == "DATA" {
                write
                    .write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                    .await
                    .unwrap();
                while let Some(line) = lines.next_line().await.unwrap() {
                    if line == "." {
                        break;
                    }
                    body.push_str(&line);
                    body.push('\n');
                }
                write.write_all(b"250 OK\r\n").await.unwrap();
            } else if command == "QUIT" {
                write.write_all(b"221 Bye\r\n").await.unwrap();
                break;
            } else {
                write.write_all(b"250 OK\r\n").await.unwrap();
            }
        }
        body
    });
    (port, handle)
}

#[tokio::test]
async fn a_message_reaches_a_plain_loopback_sink() {
    let (port, sink) = sink().await;
    let config = EmailConfig {
        host: "127.0.0.1".into(),
        port,
        security: Security::None,
        from: "MaddyLab <maddylab@example.org>".into(),
        ..Default::default()
    };

    email::send(
        &config,
        "reader@example.org",
        "A chat from MaddyLab",
        "The plain part.",
        "<p>The HTML part.</p>",
    )
    .await
    .unwrap();

    let body = sink.await.unwrap();
    assert!(body.contains("Subject: A chat from MaddyLab"), "{body}");
    assert!(body.contains("The plain part."), "{body}");
    assert!(body.contains("The HTML part."), "{body}");
    assert!(body.contains("text/plain"), "{body}");
    assert!(body.contains("text/html"), "{body}");
}
