//! Tests that drive the server over HTTP, as the UI does, and the state
//! other modules' tests build on.

use super::*;

#[test]
fn tokens_are_long_and_distinct() {
    let a = new_token();
    let b = new_token();
    assert_eq!(a.len(), 64);
    assert_ne!(a, b);
}

#[test]
fn the_token_reads_the_new_name_then_the_old_one() {
    // SAFETY: no other test reads these variables.
    unsafe {
        std::env::remove_var(TOKEN_ENV);
        std::env::remove_var("STUDYBOT_TOKEN");
        std::env::set_var("STUDYBOT_TOKEN", "old-token");
        assert_eq!(token_from_env().as_deref(), Some("old-token"));
        std::env::set_var(TOKEN_ENV, "new-token");
        assert_eq!(token_from_env().as_deref(), Some("new-token"));
        std::env::set_var(TOKEN_ENV, "");
        assert_eq!(token_from_env().as_deref(), Some("old-token"));
        std::env::remove_var(TOKEN_ENV);
        std::env::remove_var("STUDYBOT_TOKEN");
    }
}

/// A server on a free port with an empty library and settings file.
async fn serve(name: &str) -> std::net::SocketAddr {
    serve_with(name, true).await
}

async fn serve_with(name: &str, private_links: bool) -> std::net::SocketAddr {
    serve_dir_with(name, private_links).await.0
}

/// The same server, with its temporary directory so a test can put a notebook
/// in the library first.
async fn serve_dir(name: &str) -> (std::net::SocketAddr, std::path::PathBuf) {
    serve_dir_with(name, true).await
}

async fn serve_dir_with(
    name: &str,
    private_links: bool,
) -> (std::net::SocketAddr, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("maddylab-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app = router(Config {
        library: dir.join("library"),
        token: "right-token".into(),
        ui_dir: None,
        settings_path: dir.join("settings.toml"),
        settings: Settings::default(),
        secrets: maddylab_core::secrets::Secrets::none(),
        private_links,
        notifications: notify::Notifications::default(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    (addr, dir)
}

/// The raw HTTP response to one request.
async fn call(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: &str,
) -> String {
    let auth = token
        .map(|t| format!("Authorization: Bearer {t}\r\n"))
        .unwrap_or_default();
    send(addr, method, path, &auth, body).await
}

/// `headers` are whole lines, each ending in CRLF.
async fn send(
    addr: std::net::SocketAddr,
    method: &str,
    path: &str,
    headers: &str,
    body: &str,
) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{headers}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response
}

async fn status(addr: std::net::SocketAddr, token: Option<&str>) -> String {
    let response = call(addr, "GET", "/api/notebooks", token, "").await;
    response.lines().next().unwrap_or_default().to_string()
}

/// One GET split into its header lines and its raw body bytes, for downloads
/// that aren't text.
async fn download(addr: std::net::SocketAddr, path: &str) -> (String, Vec<u8>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer right-token\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header separator");
    let body = raw.split_off(split + 4);
    (String::from_utf8_lossy(&raw).into_owned(), body)
}

/// A minimal SMTP sink on loopback, for the email test endpoint. Returns the
/// port it listens on and the message it receives.
async fn smtp_sink() -> (u16, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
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
async fn a_sign_in_cookie_opens_the_api_without_the_token() {
    let addr = serve("sign-in").await;
    let wrong = call(addr, "POST", "/api/login", None, r#"{"password":"guess"}"#).await;
    assert!(wrong.starts_with("HTTP/1.1 401"), "{wrong}");
    let right = call(
        addr,
        "POST",
        "/api/login",
        None,
        r#"{"password":"right-token"}"#,
    )
    .await;
    let cookie = right
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap();
    assert!(cookie.contains("Path=/api"), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Strict"), "{cookie}");
    // Plain-HTTP development must not set a Secure cookie, or the browser
    // drops it and the reader is signed out on every request.
    assert!(!cookie.contains("Secure"), "{cookie}");
    assert!(!cookie.contains("right-token"), "{cookie}");
    let session = cookie.split(';').next().unwrap();
    let read = send(
        addr,
        "GET",
        "/api/notebooks",
        &format!("Cookie: {session}\r\n"),
        "",
    )
    .await;
    assert!(read.starts_with("HTTP/1.1 200"), "{read}");
    let forged = "Cookie: maddylab_session=right-token\r\n";
    let refused = send(addr, "GET", "/api/notebooks", forged, "").await;
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
}

#[tokio::test]
async fn the_sign_in_cookie_is_secure_behind_a_proxy_that_terminates_https() {
    let addr = serve("sign-in-secure").await;
    let body = r#"{"password":"right-token"}"#;
    let https = send(
        addr,
        "POST",
        "/api/login",
        "X-Forwarded-Proto: https\r\n",
        body,
    )
    .await;
    let cookie = https
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap_or_default();
    assert!(cookie.contains("; Secure"), "{cookie}");
    assert!(cookie.contains("Path=/api"), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Strict"), "{cookie}");

    let plain = send(
        addr,
        "POST",
        "/api/login",
        "X-Forwarded-Proto: http\r\n",
        body,
    )
    .await;
    let cookie = plain
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .unwrap_or_default();
    assert!(!cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn the_versioned_api_is_an_alias_of_the_original() {
    let addr = serve("v1-alias").await;
    let t = Some("right-token");

    let made = call(addr, "POST", "/api/v1/notebooks", t, r#"{"title":"Test"}"#).await;
    assert!(made.starts_with("HTTP/1.1 200"), "{made}");
    // A route in the middle of the tree, not just the first and last.
    let v1_notebooks = json_body(&call(addr, "GET", "/api/v1/notebooks", t, "").await);
    let legacy_notebooks = json_body(&call(addr, "GET", "/api/notebooks", t, "").await);
    assert_eq!(v1_notebooks, legacy_notebooks);
    assert_eq!(v1_notebooks[0]["title"], "Test");

    // The token is still required on both mounts.
    let v1_refused = call(addr, "GET", "/api/v1/notebooks", None, "").await;
    let legacy_refused = call(addr, "GET", "/api/notebooks", None, "").await;
    assert!(v1_refused.starts_with("HTTP/1.1 401"), "{v1_refused}");
    assert!(
        legacy_refused.starts_with("HTTP/1.1 401"),
        "{legacy_refused}"
    );

    // The sign-in cookie opens the versioned mount too.
    let right = call(
        addr,
        "POST",
        "/api/v1/login",
        None,
        r#"{"password":"right-token"}"#,
    )
    .await;
    let cookie = right
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .expect("sign-in sets a cookie");
    let session = cookie.split(';').next().unwrap();
    for path in ["/api/v1/notebooks", "/api/notebooks"] {
        let read = send(addr, "GET", path, &format!("Cookie: {session}\r\n"), "").await;
        assert!(read.starts_with("HTTP/1.1 200"), "{path}: {read}");
    }

    // Unknown routes keep the JSON 404 under both mounts.
    let v1_missing = call(addr, "GET", "/api/v1/nope", t, "").await;
    let legacy_missing = call(addr, "GET", "/api/nope", t, "").await;
    assert!(v1_missing.starts_with("HTTP/1.1 404"), "{v1_missing}");
    assert!(
        legacy_missing.starts_with("HTTP/1.1 404"),
        "{legacy_missing}"
    );
}

#[tokio::test]
async fn summary_and_recent_stay_small_and_bounded() {
    let (addr, _) = history_notebook("facts").await;
    let t = Some("right-token");
    let model = stand_in_model("It was signed in 1648 [[A0|signed in 1648]].").await;
    use_stand_in(addr, &model).await;
    for i in 0..6 {
        let asked = call(
            addr,
            "POST",
            "/api/notebooks/history/ask",
            t,
            &format!(r#"{{"question":"Question {i}?"}}"#),
        )
        .await;
        assert!(asked.starts_with("HTTP/1.1 200"), "{asked}");
    }
    for i in 0..4 {
        let made = call(
            addr,
            "POST",
            "/api/notebooks/history/notes",
            t,
            &format!(r#"{{"title":"Note {i}","body":"Body {i}"}}"#),
        )
        .await;
        assert!(made.starts_with("HTTP/1.1 200"), "{made}");
    }

    let facts = json_body(&call(addr, "GET", "/api/v1/notebooks/history/summary", t, "").await);
    assert_eq!(facts["slug"], "history");
    assert_eq!(facts["title"], "History");
    assert_eq!(facts["source_count"], 1);
    assert_eq!(facts["chat_count"], 6);
    assert_eq!(facts["note_count"], 4);
    assert!(facts["updated_at"].as_u64().unwrap() > 0);

    let recent = json_body(&call(addr, "GET", "/api/v1/notebooks/history/recent", t, "").await);
    // Bounded: five newest conversations and three newest notes.
    assert_eq!(recent["chats"].as_array().unwrap().len(), 5);
    assert_eq!(recent["notes"].as_array().unwrap().len(), 3);
    // Summaries, not answers or bodies.
    let body = recent.to_string();
    assert!(!body.contains("signed in 1648"), "{body}");
    assert!(!body.contains("Body 0"), "{body}");
    assert_eq!(recent["notes"][0]["title"], "Note 3");

    // The legacy mount answers the same, and both need the token.
    let legacy = json_body(&call(addr, "GET", "/api/notebooks/history/recent", t, "").await);
    assert_eq!(legacy, recent);
    for path in [
        "/api/v1/notebooks/history/summary",
        "/api/notebooks/history/recent",
    ] {
        let refused = call(addr, "GET", path, None, "").await;
        assert!(refused.starts_with("HTTP/1.1 401"), "{path}: {refused}");
    }
}

#[tokio::test]
async fn sync_reports_changes_and_deletions_once() {
    let (addr, source) = history_notebook("sync").await;
    let t = Some("right-token");

    // Adding the source was recorded; a fresh client gets it and a watermark
    // that reports nothing more.
    let first = json_body(&call(addr, "GET", "/api/v1/notebooks/history/sync", t, "").await);
    assert_eq!(first["since"], 0);
    assert_eq!(first["changed"]["sources"][0]["id"], source);
    assert!(first["changed"]["sources"][0]["updated"].as_u64().unwrap() > 0);
    assert!(first["changed"]["chats"].as_array().unwrap().is_empty());
    assert!(first["deleted"].as_array().unwrap().is_empty());
    let done = first["now"].as_u64().unwrap();

    let quiet = json_body(
        &call(
            addr,
            "GET",
            &format!("/api/v1/notebooks/history/sync?since={done}"),
            t,
            "",
        )
        .await,
    );
    assert_eq!(quiet["now"].as_u64().unwrap(), done);
    assert_eq!(quiet["changed"]["sources"].as_array().unwrap().len(), 0);
    assert_eq!(quiet["deleted"].as_array().unwrap().len(), 0);

    // A note appears once, then its deletion appears once.
    let made = call(
        addr,
        "POST",
        "/api/notebooks/history/notes",
        t,
        r#"{"title":"Key dates","body":"1648"}"#,
    )
    .await;
    assert!(made.starts_with("HTTP/1.1 200"), "{made}");
    let note = json_body(&made)["id"].as_str().unwrap().to_string();
    let created = json_body(
        &call(
            addr,
            "GET",
            &format!("/api/v1/notebooks/history/sync?since={done}"),
            t,
            "",
        )
        .await,
    );
    assert_eq!(created["changed"]["notes"][0]["id"], note);
    let after_note = created["now"].as_u64().unwrap();
    assert!(after_note > done);

    let gone = call(
        addr,
        "DELETE",
        &format!("/api/notebooks/history/notes/{note}"),
        t,
        "",
    )
    .await;
    assert!(gone.starts_with("HTTP/1.1 204"), "{gone}");
    let removed = json_body(
        &call(
            addr,
            "GET",
            &format!("/api/v1/notebooks/history/sync?since={after_note}"),
            t,
            "",
        )
        .await,
    );
    assert_eq!(removed["deleted"][0]["kind"], "note");
    assert_eq!(removed["deleted"][0]["id"], note);
    assert!(removed["changed"]["notes"].as_array().unwrap().is_empty());
    let after_delete = removed["now"].as_u64().unwrap();

    let again = json_body(
        &call(
            addr,
            "GET",
            &format!("/api/v1/notebooks/history/sync?since={after_delete}"),
            t,
            "",
        )
        .await,
    );
    assert!(again["deleted"].as_array().unwrap().is_empty(), "{again}");

    // The legacy mount answers the same, and the route needs the token.
    let legacy = json_body(
        &call(
            addr,
            "GET",
            &format!("/api/notebooks/history/sync?since={after_note}"),
            t,
            "",
        )
        .await,
    );
    assert_eq!(legacy, removed);
    let refused = call(addr, "GET", "/api/v1/notebooks/history/sync", None, "").await;
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
}

#[tokio::test]
async fn api_requires_the_token() {
    let addr = serve("auth").await;
    assert!(status(addr, None).await.contains("401"));
    assert!(status(addr, Some("wrong-token")).await.contains("401"));
    assert!(status(addr, Some("right-token")).await.contains("200"));
}

/// Every route registered before `require_token` must answer a request with no
/// token, and the API's error body, not the handler's. This is the guard
/// against adding a surface after the layer by mistake.
#[tokio::test]
async fn every_protected_route_answers_401_without_the_token() {
    let addr = serve("auth-all-routes").await;
    const PROTECTED: &[(&str, &str)] = &[
        ("GET", "/settings"),
        ("PUT", "/settings"),
        ("POST", "/settings/test"),
        ("POST", "/settings/email/test"),
        ("GET", "/settings/models"),
        ("GET", "/settings/google/start"),
        ("POST", "/settings/google/disconnect"),
        ("GET", "/notifications"),
        ("GET", "/search"),
        ("GET", "/notebooks"),
        ("POST", "/notebooks"),
        ("POST", "/notebooks/import"),
        ("GET", "/notebooks/x"),
        ("PATCH", "/notebooks/x"),
        ("DELETE", "/notebooks/x"),
        ("GET", "/notebooks/x/search"),
        ("GET", "/notebooks/x/summary"),
        ("GET", "/notebooks/x/recent"),
        ("GET", "/notebooks/x/sync"),
        ("GET", "/notebooks/x/bibtex"),
        ("GET", "/notebooks/x/export"),
        ("PATCH", "/notebooks/x/sources/s"),
        ("DELETE", "/notebooks/x/sources/s"),
        ("POST", "/notebooks/x/sources/s/reread"),
        ("GET", "/notebooks/x/chats"),
        ("GET", "/notebooks/x/chats/c"),
        ("DELETE", "/notebooks/x/chats/c"),
        ("GET", "/notebooks/x/chats/c/export"),
        ("POST", "/notebooks/x/chats/c/email"),
        ("GET", "/notebooks/x/guide"),
        ("POST", "/notebooks/x/guide"),
        ("GET", "/notebooks/x/notes"),
        ("POST", "/notebooks/x/notes"),
        ("GET", "/notebooks/x/notes/n"),
        ("PUT", "/notebooks/x/notes/n"),
        ("DELETE", "/notebooks/x/notes/n"),
        ("POST", "/notebooks/x/notes/n/source"),
        ("POST", "/notebooks/x/reports"),
        ("POST", "/notebooks/x/research"),
        ("GET", "/notebooks/x/studio"),
        ("POST", "/notebooks/x/studio"),
        ("POST", "/notebooks/x/studio/stream"),
        ("GET", "/notebooks/x/studio/i"),
        ("DELETE", "/notebooks/x/studio/i"),
        ("PUT", "/notebooks/x/studio/i/review"),
        ("GET", "/notebooks/x/studio/i/pptx"),
        ("GET", "/notebooks/x/studio/i/audio"),
        ("POST", "/notebooks/x/studio/i/attempts"),
        ("POST", "/notebooks/x/ask"),
        ("POST", "/notebooks/x/quick-ask"),
        ("POST", "/notebooks/x/sources/file"),
        ("POST", "/notebooks/x/sources/url"),
        ("GET", "/notebooks/x/sources/gdoc"),
        ("POST", "/notebooks/x/sources/gdoc"),
        ("POST", "/notebooks/x/sources/text"),
        ("GET", "/notebooks/x/images/search"),
        ("POST", "/notebooks/x/images"),
        ("GET", "/notebooks/x/sources/s/file"),
        ("GET", "/notebooks/x/sources/s/images/i.png"),
        ("GET", "/notebooks/x/sources/s/passages/1"),
        ("GET", "/notebooks/x/sources/s/outline"),
    ];
    for prefix in ["/api", "/api/v1"] {
        for (method, path) in PROTECTED {
            let response = call(addr, method, &format!("{prefix}{path}"), None, "").await;
            assert!(
                response.starts_with("HTTP/1.1 401"),
                "{method} {prefix}{path}: {response}"
            );
            assert_eq!(
                json_body(&response)["error"],
                "Missing or wrong access token.",
                "{method} {prefix}{path}"
            );
        }
    }
}

/// The only routes reachable without a token are the ones registered after
/// `require_token`: the OpenAPI document, sign-in, and Google's callback.
#[tokio::test]
async fn only_the_documented_routes_open_without_a_token() {
    let addr = serve("auth-open-routes").await;
    let openapi = call(addr, "GET", "/api/openapi.json", None, "").await;
    assert!(openapi.starts_with("HTTP/1.1 200"), "{openapi}");
    // Wrong password is a sign-in failure, not the bearer check's message.
    let login = call(addr, "POST", "/api/login", None, r#"{"password":"no"}"#).await;
    assert!(login.starts_with("HTTP/1.1 401"), "{login}");
    assert!(login.contains("Wrong password."), "{login}");
    // The callback's single-use state is what guards it.
    let callback = call(
        addr,
        "GET",
        "/api/settings/google/callback?code=abc&state=forged",
        None,
        "",
    )
    .await;
    assert!(callback.starts_with("HTTP/1.1 400"), "{callback}");
    assert!(
        !callback.contains("Missing or wrong access token."),
        "{callback}"
    );
}

#[tokio::test]
async fn notifications_are_read_past_the_last_seen_id() {
    let dir = std::env::temp_dir().join(format!("maddylab-notify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let notifications = notify::Notifications::default();
    let app = router(Config {
        library: dir.join("library"),
        token: "right-token".into(),
        ui_dir: None,
        settings_path: dir.join("settings.toml"),
        settings: Settings::default(),
        secrets: maddylab_core::secrets::Secrets::none(),
        private_links: true,
        notifications: notifications.clone(),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });

    let first = notifications.publish("Background work finished", "Adding the Google Doc");
    let second = notifications.publish("Your digest is ready", "2 new item(s), sent by email.");

    let feed = json_body(&call(addr, "GET", "/api/notifications", Some("right-token"), "").await);
    let notes = feed["notifications"].as_array().unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0]["id"], first);
    assert_eq!(notes[1]["body"], "2 new item(s), sent by email.");
    assert!(feed["boot"].as_u64().unwrap() > 0);

    let path = format!("/api/notifications?after={first}");
    let newer = json_body(&call(addr, "GET", &path, Some("right-token"), "").await);
    let notes = newer["notifications"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["id"], second);
}

#[tokio::test]
async fn settings_take_keys_but_never_send_them_back() {
    let addr = serve("settings").await;
    let body = r#"{"chat_model":"claude-sonnet-5-5","thinking":"low","keys":{"ANTHROPIC_API_KEY":"sk-test-secret"}}"#;
    let saved = call(addr, "PUT", "/api/settings", Some("right-token"), body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    let read = call(addr, "GET", "/api/settings", Some("right-token"), "").await;
    assert!(read.contains(r#""chat_model":"claude-sonnet-5-5""#));
    assert!(read.contains(r#""thinking":"low""#), "{read}");
    assert!(
        read.contains(r#""key_env":"ANTHROPIC_API_KEY","has_key":true,"saved":true"#),
        "{read}"
    );
    assert!(!saved.contains("sk-test-secret") && !read.contains("sk-test-secret"));
    // NVIDIA is served through its own OpenAI-compatible endpoint, and its
    // key gets a row like any other provider.
    let nvidia = call(
        addr,
        "PUT",
        "/api/settings",
        Some("right-token"),
        r#"{"keys":{"NVIDIA_API_KEY":"nvapi-secret"}}"#,
    )
    .await;
    assert!(nvidia.starts_with("HTTP/1.1 200"), "{nvidia}");
    let read = call(addr, "GET", "/api/settings", Some("right-token"), "").await;
    assert!(
        read.contains(r#""name":"NVIDIA","key_env":"NVIDIA_API_KEY","has_key":true,"saved":true"#),
        "{read}"
    );
    assert!(!read.contains("nvapi-secret"));
    let unknown = call(
        addr,
        "PUT",
        "/api/settings",
        Some("right-token"),
        r#"{"keys":{"PATH":"x"}}"#,
    )
    .await;
    assert!(unknown.starts_with("HTTP/1.1 400"));
}

#[tokio::test]
async fn google_client_details_are_saved_but_stay_out_of_responses() {
    let addr = serve("google-settings").await;
    let t = Some("right-token");
    let body = r#"{"google":{"client_id":"id.apps.googleusercontent.com","client_secret":"client-secret"}}"#;
    let saved = call(addr, "PUT", "/api/settings", t, body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    assert!(!saved.contains("client-secret"), "{saved}");
    let read = call(addr, "GET", "/api/settings", t, "").await;
    assert!(read.contains(r#""google":{"connected":false"#), "{read}");
    assert!(!read.contains("client-secret"), "{read}");
    assert!(!read.contains("client_id"), "{read}");
    let cleared = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"google":{"client_id":"","client_secret":""}}"#,
    )
    .await;
    assert!(cleared.contains(r#""google":null"#), "{cleared}");
}

#[tokio::test]
async fn email_settings_stay_private_and_the_test_endpoint_sends_once() {
    let addr = serve("email-settings").await;
    let t = Some("right-token");
    let no_token = call(addr, "POST", "/api/settings/email/test", None, "").await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    let missing = call(addr, "POST", "/api/settings/email/test", t, "").await;
    assert!(missing.starts_with("HTTP/1.1 400"), "{missing}");
    assert!(missing.contains("Configure email"), "{missing}");

    let (port, sink) = smtp_sink().await;
    let body = format!(
        r#"{{"email":{{"host":"127.0.0.1","port":{port},"security":"none","username":"","password":"app-password","from":"MaddyLab <maddylab@example.org>","reply_to":""}}}}"#
    );
    let saved = call(addr, "PUT", "/api/settings", t, &body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    assert!(saved.contains(r#""has_password":true"#), "{saved}");
    assert!(!saved.contains("app-password"), "{saved}");
    let read = call(addr, "GET", "/api/settings", t, "").await;
    assert!(read.contains(r#""host":"127.0.0.1""#), "{read}");
    assert!(!read.contains("app-password"), "{read}");

    // A blank password means "keep the saved one", not "erase it".
    let kept = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"email":{"password":""}}"#,
    )
    .await;
    assert!(kept.contains(r#""has_password":true"#), "{kept}");

    let tested = call(addr, "POST", "/api/settings/email/test", t, "").await;
    assert!(tested.starts_with("HTTP/1.1 200"), "{tested}");
    let message = sink.await.unwrap();
    assert!(message.contains("MaddyLab test email"), "{message}");

    let again = call(addr, "POST", "/api/settings/email/test", t, "").await;
    assert!(again.starts_with("HTTP/1.1 429"), "{again}");
}

#[tokio::test]
async fn digest_settings_need_a_server_and_valid_recipients() {
    let addr = serve("digest-settings").await;
    let t = Some("right-token");

    // A digest with nowhere to send can't be turned on.
    let no_mail = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"digest":{"to":"reader@example.org","cadence":"daily"}}"#,
    )
    .await;
    assert!(no_mail.starts_with("HTTP/1.1 400"), "{no_mail}");
    assert!(no_mail.contains("Configure email"), "{no_mail}");

    let saved = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"email":{"host":"127.0.0.1","port":1025,"security":"none","from":"maddylab@example.org"}}"#,
    )
    .await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");

    let invalid = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"digest":{"to":"not an address","cadence":"daily"}}"#,
    )
    .await;
    assert!(invalid.starts_with("HTTP/1.1 400"), "{invalid}");

    let too_many = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"digest":{"to":"a@example.org,b@example.org,c@example.org,d@example.org,e@example.org,f@example.org"}}"#,
    )
    .await;
    assert!(too_many.starts_with("HTTP/1.1 400"), "{too_many}");

    let turned_on = call(
        addr,
        "PUT",
        "/api/settings",
        t,
        r#"{"digest":{"to":"reader@example.org, editor@example.org","cadence":"weekly"}}"#,
    )
    .await;
    assert!(turned_on.starts_with("HTTP/1.1 200"), "{turned_on}");
    assert!(
        turned_on.contains(
            r#""digest":{"to":"reader@example.org, editor@example.org","cadence":"weekly"}"#
        ),
        "{turned_on}"
    );

    let turned_off = call(addr, "PUT", "/api/settings", t, r#"{"digest":{"to":""}}"#).await;
    assert!(turned_off.starts_with("HTTP/1.1 200"), "{turned_off}");
    assert!(turned_off.contains(r#""digest":null"#), "{turned_off}");
}

#[tokio::test]
async fn a_digest_lists_new_chats_and_notes_once_a_cadence_has_passed() {
    let dir = std::env::temp_dir().join(format!("maddylab-digest-flow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let library = dir.join("library");
    let settings_path = dir.join("settings.toml");
    let secrets = maddylab_core::secrets::Secrets::none();
    let mut nb = Notebook::open_or_create(&library.join("history"), "History").unwrap();
    nb.add_text("Westphalia", "The Peace of Westphalia was signed in 1648.")
        .unwrap();

    let (port, sink) = smtp_sink().await;
    let settings = Settings {
        email: Some(maddylab_core::email::EmailConfig {
            host: "127.0.0.1".into(),
            port,
            security: maddylab_core::email::Security::None,
            from: "MaddyLab <maddylab@example.org>".into(),
            ..Default::default()
        }),
        digest: Some(maddylab_core::settings::DigestConfig {
            to: "reader@example.org".into(),
            cadence: maddylab_core::settings::Cadence::Daily,
        }),
        ..Default::default()
    };
    settings.save_to(&settings_path).unwrap();

    // The first run records where the notebook stands; nothing is sent.
    let first = digest::run_once(&library, &settings_path, &secrets, 1_000_000)
        .await
        .unwrap();
    assert_eq!(first, digest::Outcome::Baseline);

    nb.write_note("n1", "Causes of the war", "Taxes and religion.")
        .unwrap();
    nb.append_chat(
        "c1",
        &ask::Answer {
            ts: 1,
            question: "When was the peace signed?".into(),
            model: "test".into(),
            text: "In 1648.".into(),
            citations: Vec::new(),
            timings: maddylab_core::ask::Timings::default(),
            deep: false,
        },
    )
    .unwrap();

    let second = digest::run_once(&library, &settings_path, &secrets, 1_000_000 + 86_400)
        .await
        .unwrap();
    assert_eq!(
        second,
        digest::Outcome::Sent {
            notebooks: 1,
            items: 2
        }
    );
    let message = sink.await.unwrap();
    assert!(message.contains("MaddyLab digest: History"), "{message}");
    assert!(message.contains("When was the peace signed?"), "{message}");
    assert!(message.contains("/n/history?c=c1"), "{message}");
    assert!(message.contains("Causes of the war"), "{message}");
    assert!(message.contains("/n/history?note=n1"), "{message}");

    // The same item isn't sent twice.
    let third = digest::run_once(&library, &settings_path, &secrets, 1_000_000 + 86_400)
        .await
        .unwrap();
    assert_eq!(third, digest::Outcome::NotDue);
}

#[tokio::test]
async fn a_deleted_note_is_not_in_the_digest() {
    let dir = std::env::temp_dir().join(format!("maddylab-digest-delete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let library = dir.join("library");
    let settings_path = dir.join("settings.toml");
    let secrets = maddylab_core::secrets::Secrets::none();
    let mut nb = Notebook::open_or_create(&library.join("history"), "History").unwrap();
    nb.add_text("Westphalia", "The peace was signed in 1648.")
        .unwrap();
    Settings {
        email: Some(maddylab_core::email::EmailConfig {
            host: "127.0.0.1".into(),
            port: 1025,
            security: maddylab_core::email::Security::None,
            from: "maddylab@example.org".into(),
            ..Default::default()
        }),
        digest: Some(maddylab_core::settings::DigestConfig {
            to: "reader@example.org".into(),
            cadence: maddylab_core::settings::Cadence::Daily,
        }),
        ..Default::default()
    }
    .save_to(&settings_path)
    .unwrap();

    digest::run_once(&library, &settings_path, &secrets, 1_000_000)
        .await
        .unwrap();
    nb.write_note("n1", "Draft", "Never mind.").unwrap();
    nb.delete_item("notes", "n1", "md").unwrap();

    let ran = digest::run_once(&library, &settings_path, &secrets, 1_000_000 + 86_400)
        .await
        .unwrap();
    assert_eq!(ran, digest::Outcome::Empty);
}

#[tokio::test]
async fn costly_routes_are_throttled_per_class_and_say_when_to_retry() {
    let addr = serve("throttle").await;
    let t = Some("right-token");
    let body = r#"{"to":"reader@example.org","format":"plain"}"#;

    // Sending a chat by email allows five in a row.
    for _ in 0..5 {
        let allowed = call(
            addr,
            "POST",
            "/api/notebooks/missing/chats/c/email",
            t,
            body,
        )
        .await;
        assert!(!allowed.starts_with("HTTP/1.1 429"), "{allowed}");
    }
    let limited = call(
        addr,
        "POST",
        "/api/notebooks/missing/chats/c/email",
        t,
        body,
    )
    .await;
    assert!(limited.starts_with("HTTP/1.1 429"), "{limited}");
    assert!(
        limited.to_ascii_lowercase().contains("retry-after: "),
        "{limited}"
    );
    assert!(
        limited.contains(r#""error":"Too many requests"#),
        "{limited}"
    );

    // Image search has its own allowance, so the email limit doesn't touch it.
    let image = call(
        addr,
        "GET",
        "/api/notebooks/missing/images/search?q=birds",
        t,
        "",
    )
    .await;
    assert!(!image.starts_with("HTTP/1.1 429"), "{image}");

    // Signing in still comes first: no token is a 401, not a 429.
    let anonymous = call(
        addr,
        "POST",
        "/api/notebooks/missing/chats/c/email",
        None,
        body,
    )
    .await;
    assert!(anonymous.starts_with("HTTP/1.1 401"), "{anonymous}");
}

#[tokio::test]
async fn a_saved_chat_is_emailed_through_the_configured_server() {
    let (addr, dir) = serve_dir("chat-email").await;
    let t = Some("right-token");
    let path = "/api/notebooks/history/chats/c1/email";
    let ask = r#"{"to":"reader@example.org","format":"plain"}"#;

    let no_token = call(addr, "POST", path, None, ask).await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    let missing = call(addr, "POST", path, t, ask).await;
    assert!(missing.starts_with("HTTP/1.1 400"), "{missing}");
    assert!(missing.contains("Configure email in Settings"), "{missing}");

    // A saved conversation, as the ask endpoint would leave it.
    let mut nb = Notebook::open_or_create(&dir.join("library").join("history"), "History").unwrap();
    let source = nb
        .add_text("Westphalia", "The Peace of Westphalia was signed in 1648.")
        .unwrap();
    nb.append_chat(
        "c1",
        &ask::Answer {
            ts: 100,
            question: "When was the peace signed?".into(),
            model: "deepseek-flash".into(),
            text: "The treaty was signed in 1648 [[A0|signed in 1648]].".into(),
            citations: vec![ask::Citation {
                label: "A0".into(),
                letter: "A".into(),
                source_id: Some(source.id),
                page: None,
                quote: "signed in 1648".into(),
                verified: true,
            }],
            timings: ask::Timings::default(),
            deep: false,
        },
    )
    .unwrap();

    let (port, sink) = smtp_sink().await;
    let body = format!(
        r#"{{"email":{{"host":"127.0.0.1","port":{port},"security":"none","from":"MaddyLab <maddylab@example.org>"}}}}"#
    );
    let saved = call(addr, "PUT", "/api/settings", t, &body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");

    let six = "a@example.org,b@example.org,c@example.org,d@example.org,e@example.org,f@example.org";
    let too_many = call(
        addr,
        "POST",
        path,
        t,
        &format!(r#"{{"to":"{six}","format":"plain"}}"#),
    )
    .await;
    assert!(too_many.starts_with("HTTP/1.1 400"), "{too_many}");
    assert!(too_many.contains("at most 5"), "{too_many}");

    let sent = call(addr, "POST", path, t, ask).await;
    assert!(sent.starts_with("HTTP/1.1 200"), "{sent}");
    assert!(sent.contains(r#""sent":true"#), "{sent}");

    let message = sink.await.unwrap();
    assert!(
        message.contains("Subject: MaddyLab: When was the peace signed?"),
        "{message}"
    );
    assert!(message.contains("reader@example.org"), "{message}");
    assert!(
        message.contains("The treaty was signed in 1648"),
        "{message}"
    );
    assert!(message.contains("Westphalia"), "{message}");

    // A send that fails is remembered on the notebook, not silently dropped.
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    drop(closed);
    let failing = format!(
        r#"{{"email":{{"host":"127.0.0.1","port":{closed_port},"security":"none","from":"MaddyLab <maddylab@example.org>"}}}}"#
    );
    let saved = call(addr, "PUT", "/api/settings", t, &failing).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    let refused = call(addr, "POST", path, t, ask).await;
    assert!(refused.starts_with("HTTP/1.1 502"), "{refused}");
    let view = call(addr, "GET", "/api/notebooks/history", t, "").await;
    assert!(
        view.contains(r#""what":"Sending the conversation by email""#),
        "{view}"
    );
}

#[tokio::test]
async fn google_start_needs_a_token_and_a_callback_without_state_is_refused() {
    let addr = serve("google-start").await;
    let no_token = call(addr, "GET", "/api/settings/google/start", None, "").await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    let no_client = call(
        addr,
        "GET",
        "/api/settings/google/start",
        Some("right-token"),
        "",
    )
    .await;
    assert!(no_client.starts_with("HTTP/1.1 400"), "{no_client}");
    assert!(no_client.contains("client ID"), "{no_client}");
    // The callback carries no bearer header; its state is what guards it.
    let callback = call(
        addr,
        "GET",
        "/api/settings/google/callback?code=abc&state=forged",
        None,
        "",
    )
    .await;
    assert!(callback.starts_with("HTTP/1.1 400"), "{callback}");
    assert!(
        callback.contains("expired or was already used"),
        "{callback}"
    );
}

#[tokio::test]
async fn adding_a_google_doc_needs_the_token_and_a_connection() {
    let addr = serve("gdoc-auth").await;
    let t = Some("right-token");
    let no_token = call(
        addr,
        "POST",
        "/api/notebooks/birds/sources/gdoc",
        None,
        r#"{"id":"doc1234567890"}"#,
    )
    .await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"Birds"}"#).await;
    let no_connection = call(
        addr,
        "POST",
        "/api/notebooks/birds/sources/gdoc",
        t,
        r#"{"id":"doc1234567890"}"#,
    )
    .await;
    assert!(no_connection.starts_with("HTTP/1.1 400"), "{no_connection}");
    assert!(
        no_connection.contains("Connect Google Drive"),
        "{no_connection}"
    );
    let no_doc = call(
        addr,
        "POST",
        "/api/notebooks/birds/sources/gdoc",
        t,
        r#"{"url":"https://example.com/notes"}"#,
    )
    .await;
    assert!(no_doc.starts_with("HTTP/1.1 400"), "{no_doc}");
    assert!(no_doc.contains("Google Doc"), "{no_doc}");
}

#[tokio::test]
async fn searching_google_docs_needs_the_token_and_a_connection() {
    let addr = serve("gdoc-search-auth").await;
    let t = Some("right-token");
    let no_token = call(
        addr,
        "GET",
        "/api/notebooks/birds/sources/gdoc?q=birds",
        None,
        "",
    )
    .await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"Birds"}"#).await;
    let no_connection = call(
        addr,
        "GET",
        "/api/notebooks/birds/sources/gdoc?q=birds",
        t,
        "",
    )
    .await;
    assert!(no_connection.starts_with("HTTP/1.1 400"), "{no_connection}");
    assert!(
        no_connection.contains("Connect Google Drive"),
        "{no_connection}"
    );
    // A blank query lists nothing, which needs no Drive call.
    let blank = call(addr, "GET", "/api/notebooks/birds/sources/gdoc?q=", t, "").await;
    assert!(blank.starts_with("HTTP/1.1 200"), "{blank}");
    assert!(blank.contains(r#""docs":[]"#), "{blank}");
}

#[tokio::test]
async fn the_model_test_says_what_is_missing() {
    let addr = serve("model-test").await;
    let t = Some("right-token");
    assert!(
        call(addr, "POST", "/api/settings/test", None, "")
            .await
            .contains("401")
    );
    let body = r#"{"chat_model":"Heabsy:some-model"}"#;
    call(addr, "PUT", "/api/settings", t, body).await;
    let tested = call(addr, "POST", "/api/settings/test", t, "").await;
    assert!(tested.starts_with("HTTP/1.1 502"), "{tested}");
    assert_eq!(
        json_body(&tested)["error"],
        "No API key for Heabsy. Add one in Settings."
    );
}

#[tokio::test]
async fn api_errors_are_json() {
    let addr = serve("errors").await;
    let unknown = call(addr, "GET", "/api/nope", Some("right-token"), "").await;
    assert!(
        unknown.starts_with("HTTP/1.1 404") && unknown.contains(r#"{"error":"#),
        "{unknown}"
    );
    let malformed = call(addr, "POST", "/api/notebooks", Some("right-token"), "{").await;
    assert!(
        malformed.starts_with("HTTP/1.1 400") && malformed.contains(r#"{"error":"#),
        "{malformed}"
    );
}

#[test]
fn slugs_with_path_parts_are_rejected() {
    let library = std::env::temp_dir().join(format!("maddylab-slug-{}", std::process::id()));
    let inside = library.join("birds");
    std::fs::create_dir_all(&inside).unwrap();
    std::fs::write(inside.join("notebook.toml"), "title = \"Birds\"\n").unwrap();
    assert!(notebook_dir(&library, "birds").is_ok());
    assert!(notebook_dir(&library, "../birds").is_err());
    assert!(notebook_dir(&library, "birds/../birds").is_err());
}

/// A server's state with an empty library, for handlers called directly,
/// and the library's path.
pub(crate) fn test_state(name: &str) -> (AppState, PathBuf) {
    test_state_with_reach(name, web::Reach::Any)
}

/// A state whose links may only be fetched from public hosts, as the server
/// does unless private links were allowed.
pub(crate) fn test_state_with_reach(name: &str, reach: web::Reach) -> (AppState, PathBuf) {
    let dir = std::env::temp_dir().join(format!("maddylab-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let library = dir.join("library");
    std::fs::create_dir_all(&library).unwrap();
    let state = AppState {
        library: Arc::new(library.clone()),
        token: "right-token".into(),
        session: session_for("right-token").into(),
        sign_ins: Arc::default(),
        locks: Arc::default(),
        settings: Arc::new(RwLock::new(Settings::default())),
        settings_path: Arc::new(dir.join("settings.toml")),
        secrets: maddylab_core::secrets::Secrets::none(),
        oauth: Arc::default(),
        jobs: Arc::default(),
        #[cfg(feature = "local-models")]
        speech: Arc::default(),
        #[cfg(feature = "local-models")]
        embedding: Arc::default(),
        reach,
        email_tests: Arc::default(),
        limits: Arc::default(),
        notifications: notify::Notifications::default(),
    };
    (state, library)
}

#[tokio::test]
async fn a_copied_notebook_folder_opens_under_its_own_name() {
    let addr = serve("copies").await;
    let t = Some("right-token");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"Birds"}"#).await;
    let library = std::env::temp_dir()
        .join(format!("maddylab-copies-{}", std::process::id()))
        .join("library");
    for copy in ["birds copy", "birds - Copy (2)"] {
        for sub in ["sources", "notes", "chats", ".maddylab"] {
            std::fs::create_dir_all(library.join(copy).join(sub)).unwrap();
        }
        std::fs::copy(
            library.join("birds/notebook.toml"),
            library.join(copy).join("notebook.toml"),
        )
        .unwrap();
    }
    let listed = json_body(&call(addr, "GET", "/api/notebooks", t, "").await);
    assert_eq!(listed.as_array().unwrap().len(), 3);
    for path in ["birds%20copy", "birds%20-%20Copy%20(2)"] {
        let opened = call(addr, "GET", &format!("/api/notebooks/{path}"), t, "").await;
        assert!(opened.starts_with("HTTP/1.1 200"), "{path}: {opened}");
    }
    for path in ["..%2Fbirds", "%2E%2E", "birds%2F..%2Fbirds", "..%5Cbirds"] {
        let refused = call(addr, "GET", &format!("/api/notebooks/{path}"), t, "").await;
        assert!(refused.starts_with("HTTP/1.1 404"), "{path}: {refused}");
    }
}

fn json_body(response: &str) -> serde_json::Value {
    let body = response.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {response}"))
}

/// The named server-sent events in a response, each with its JSON payload.
fn sse_events(response: &str) -> Vec<(String, serde_json::Value)> {
    let body = response.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    body.split("\n\n")
        .filter_map(|block| {
            let mut name = "message";
            let mut data = String::new();
            for line in block.lines() {
                if let Some(value) = line.strip_prefix("event:") {
                    name = value.trim();
                } else if let Some(value) = line.strip_prefix("data:") {
                    data.push_str(value.trim_start());
                }
            }
            (!data.is_empty()).then(|| (name.to_string(), serde_json::from_str(&data).unwrap()))
        })
        .collect()
}

/// A notebook "history" with one indexed text source.
async fn history_notebook(name: &str) -> (std::net::SocketAddr, String) {
    let addr = serve(name).await;
    let t = Some("right-token");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"History"}"#).await;
    let added = call(
        addr,
        "POST",
        "/api/notebooks/history/sources/text",
        t,
        r#"{"title":"Westphalia","text":"The Peace of Westphalia was signed in 1648 and ended the Thirty Years' War."}"#,
    )
    .await;
    let id = json_body(&added)["sources"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    (addr, id)
}

/// A stand-in for the user's own OpenAI-compatible server, as `Ollama` and
/// LM Studio speak it: every chat request gets `reply`, streamed when the
/// request asks for it. Nothing here reaches a real provider.
async fn stand_in_model(reply: &'static str) -> String {
    stand_in_model_after(reply, std::time::Duration::ZERO).await
}

/// The same stand-in, waiting `delay` before each reply, so a caller's timeout
/// can be observed.
async fn stand_in_model_after(reply: &'static str, delay: std::time::Duration) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut conn, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut chunk = [0u8; 8192];
            let head_end = loop {
                if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    break at + 4;
                }
                match conn.read(&mut chunk).await {
                    Ok(0) | Err(_) => break usize::MAX,
                    Ok(n) => request.extend_from_slice(&chunk[..n]),
                }
            };
            if head_end == usize::MAX {
                continue;
            }
            let head = String::from_utf8_lossy(&request[..head_end]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0);
            while request.len() < head_end + length {
                match conn.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => request.extend_from_slice(&chunk[..n]),
                }
            }
            tokio::time::sleep(delay).await;
            let streamed =
                String::from_utf8_lossy(&request[head_end..]).contains("\"stream\":true");
            let (kind, payload) = if streamed {
                let event = serde_json::json!({
                    "choices": [{ "index": 0, "delta": { "content": reply } }]
                })
                .to_string();
                (
                    "text/event-stream",
                    format!("data: {event}\n\ndata: [DONE]\n\n"),
                )
            } else {
                let whole = serde_json::json!({
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": reply },
                        "finish_reason": "stop"
                    }]
                })
                .to_string();
                ("application/json", whole)
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
            let _ = conn.write_all(response.as_bytes()).await;
        }
    });
    address
}

/// Points every model call at the stand-in, so a test needs no API key.
async fn use_stand_in(addr: std::net::SocketAddr, model: &str) {
    let body = format!(r#"{{"chat_model":"stand-in-writer:1b","model_server":"{model}"}}"#);
    let saved = call(addr, "PUT", "/api/settings", Some("right-token"), &body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
}

/// A multipart upload, as the browser sends a dropped file.
#[cfg(not(feature = "local-models"))]
async fn upload(addr: std::net::SocketAddr, path: &str, file_name: &str, bytes: &[u8]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    const BOUNDARY: &str = "maddylab-test-boundary";
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer right-token\r\nContent-Type: multipart/form-data; boundary={BOUNDARY}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&body).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    response
}

#[tokio::test]
async fn notes_check_their_citations_against_the_sources() {
    let (addr, _) = history_notebook("notes").await;
    let t = Some("right-token");
    let body = r#"{"title":"Peace","body":"It ended in 1648 [[A0|was signed in 1648 and ended]], not in 1650 [[A0|the war went on until 1650]]."}"#;
    let created = json_body(&call(addr, "POST", "/api/notebooks/history/notes", t, body).await);
    let verified: Vec<bool> = created["citations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["verified"].as_bool().unwrap())
        .collect();
    assert_eq!(verified, [true, false]);
    let list = json_body(&call(addr, "GET", "/api/notebooks/history/notes", t, "").await);
    assert_eq!(list[0]["title"], "Peace");
    let bad = call(
        addr,
        "GET",
        "/api/notebooks/history/notes/..%2Fnotebook",
        t,
        "",
    )
    .await;
    assert!(bad.starts_with("HTTP/1.1 404"), "{bad}");
}

#[tokio::test]
async fn asking_with_every_source_switched_off_is_refused() {
    let (addr, id) = history_notebook("excluded").await;
    let t = Some("right-token");
    let path = format!("/api/notebooks/history/sources/{id}");
    let off = json_body(&call(addr, "PATCH", &path, t, r#"{"excluded":true}"#).await);
    assert_eq!(off["sources"][0]["excluded"], true);
    let asked = call(
        addr,
        "POST",
        "/api/notebooks/history/ask",
        t,
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    assert!(
        asked.starts_with("HTTP/1.1 400") && asked.contains("switched off"),
        "{asked}"
    );
}

#[tokio::test]
async fn custom_reports_need_a_description_before_any_model_call() {
    let (addr, _) = history_notebook("report").await;
    let response = call(
        addr,
        "POST",
        "/api/notebooks/history/reports",
        Some("right-token"),
        r#"{"kind":"custom","instructions":"  "}"#,
    )
    .await;
    assert!(
        response.starts_with("HTTP/1.1 400") && response.contains("Describe the report"),
        "{response}"
    );
}

#[tokio::test]
async fn notebook_and_library_search_find_passages_and_notes() {
    let (addr, _) = history_notebook("search-api").await;
    let t = Some("right-token");
    call(
        addr,
        "POST",
        "/api/notebooks/history/notes",
        t,
        r#"{"title":"Diplomacy","body":"Westphalia reshaped European diplomacy."}"#,
    )
    .await;
    let nb_search = json_body(
        &call(
            addr,
            "GET",
            "/api/notebooks/history/search?q=Westphalia",
            t,
            "",
        )
        .await,
    );
    assert_eq!(nb_search["passages"].as_array().unwrap().len(), 1);
    assert_eq!(nb_search["notes"].as_array().unwrap().len(), 1);
    let lib_search = json_body(&call(addr, "GET", "/api/search?q=Westphalia", t, "").await);
    assert_eq!(lib_search["passages"].as_array().unwrap().len(), 1);
    assert_eq!(lib_search["notes"].as_array().unwrap().len(), 1);
    assert_eq!(lib_search["notebooks"].as_array().unwrap().len(), 1);
}

/// A build without `local-models` has no embedding engine: adding a source
/// starts no model download or background job, and search still answers from
/// SQLite FTS5.
#[cfg(not(feature = "local-models"))]
#[tokio::test]
async fn cloud_mode_searches_by_keyword_without_an_embedding_job() {
    let (addr, _) = history_notebook("cloud-search").await;
    let t = Some("right-token");
    let notebook = json_body(&call(addr, "GET", "/api/notebooks/history", t, "").await);
    assert!(
        notebook.get("embedding").is_none(),
        "no embedding progress should be reported: {notebook}"
    );
    let found = json_body(
        &call(
            addr,
            "GET",
            "/api/notebooks/history/search?q=Westphalia",
            t,
            "",
        )
        .await,
    );
    assert!(
        found["passages"].as_array().is_some_and(|p| !p.is_empty()),
        "keyword search should answer from FTS5 alone: {found}"
    );
}

/// A valid PDF with one blank page: what a scan without a text layer looks
/// like to the reader.
#[cfg(not(feature = "local-models"))]
fn textless_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> >>".to_string(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_from_a_text_source_by_the_users_server() {
    let model = stand_in_model(
        "The peace was signed in 1648 [[A0|signed in 1648 and ended the Thirty Years' War]].",
    )
    .await;
    let (addr, _) = history_notebook("ask-cloud").await;
    use_stand_in(addr, &model).await;
    let asked = call(
        addr,
        "POST",
        "/api/notebooks/history/ask",
        Some("right-token"),
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    assert!(asked.starts_with("HTTP/1.1 200"), "{asked}");
    assert!(asked.contains("event: text"), "{asked}");
    assert!(asked.contains("1648"), "{asked}");
    assert!(asked.contains("event: cite"), "{asked}");
    assert!(asked.contains(r#""verified":true"#), "{asked}");
    assert!(asked.contains("event: done"), "{asked}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quick_ask_returns_the_same_answer_as_the_stream_in_one_body() {
    let model = stand_in_model(
        "The peace was signed in 1648 [[A0|signed in 1648 and ended the Thirty Years' War]].",
    )
    .await;
    let (addr, _) = history_notebook("quick-ask").await;
    use_stand_in(addr, &model).await;
    let t = Some("right-token");

    let quick = call(
        addr,
        "POST",
        "/api/v1/notebooks/history/quick-ask",
        t,
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    assert!(quick.starts_with("HTTP/1.1 200"), "{quick}");
    let body = json_body(&quick);
    let chat = body["chat_id"].as_str().unwrap().to_string();
    assert!(!chat.is_empty());
    assert_eq!(body["question"], "When was the peace signed?");
    assert_eq!(body["passages"]["chat"], chat);
    assert!(body["passages"]["count"].as_u64().unwrap() >= 1);
    assert_eq!(body["passages"]["sources"][0], "A");
    assert_eq!(body["citations"][0]["verified"], true, "{body}");
    assert_eq!(body["citations"][0]["label"], "A0");

    // Continuing that conversation over SSE produces the same events, and
    // their contents are exactly what the one-shot body returned.
    let streamed = call(
        addr,
        "POST",
        "/api/notebooks/history/ask",
        t,
        &format!(r#"{{"question":"When was the peace signed?","chat":"{chat}"}}"#),
    )
    .await;
    assert!(streamed.starts_with("HTTP/1.1 200"), "{streamed}");
    let events = sse_events(&streamed);
    let text: String = events
        .iter()
        .filter(|(name, _)| name == "text")
        .filter_map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(text, body["answer"]);
    let cited: Vec<&serde_json::Value> = events
        .iter()
        .filter(|(name, _)| name == "cite")
        .map(|(_, value)| value)
        .collect();
    assert_eq!(
        serde_json::Value::Array(cited.into_iter().cloned().collect()),
        body["citations"]
    );
    let (_, passages) = events.iter().find(|(name, _)| name == "passages").unwrap();
    assert_eq!(passages, &body["passages"]);
    let (_, done) = events.iter().find(|(name, _)| name == "done").unwrap();
    assert_eq!(done["question"], body["question"]);
    assert_eq!(done["citations"], body["citations"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quick_ask_that_takes_too_long_is_a_504_and_saves_nothing() {
    let model = stand_in_model_after("Too late.", std::time::Duration::from_secs(5)).await;
    let (addr, _) = history_notebook("quick-ask-timeout").await;
    use_stand_in(addr, &model).await;

    let refused = call(
        addr,
        "POST",
        "/api/v1/notebooks/history/quick-ask",
        Some("right-token"),
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    assert!(refused.starts_with("HTTP/1.1 504"), "{refused}");

    // The partial answer is discarded with the closed stream, so no turn and
    // no conversation were saved.
    let chats = json_body(
        &call(
            addr,
            "GET",
            "/api/notebooks/history/chats",
            Some("right-token"),
            "",
        )
        .await,
    );
    assert!(chats.as_array().unwrap().is_empty(), "{chats}");
}

#[tokio::test]
async fn a_quick_ask_body_over_the_cap_is_refused() {
    let (addr, _) = history_notebook("quick-ask-big").await;
    let body = format!(r#"{{"question":"{}"}}"#, "x".repeat(100 * 1024));
    let refused = call(
        addr,
        "POST",
        "/api/v1/notebooks/history/quick-ask",
        Some("right-token"),
        &body,
    )
    .await;
    assert!(refused.starts_with("HTTP/1.1 413"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_study_set_is_written_from_a_text_source_by_the_users_server() {
    let model = stand_in_model(
        r#"{"title":"Westphalia","cards":[{"front":"When was the peace signed?","back":"In 1648.","cite":"A0|signed in 1648 and ended the Thirty Years' War"}]}"#,
    )
    .await;
    let (addr, _) = history_notebook("study-cloud").await;
    use_stand_in(addr, &model).await;
    let written = call(
        addr,
        "POST",
        "/api/notebooks/history/studio",
        Some("right-token"),
        r#"{"kind":"flashcards","count":1}"#,
    )
    .await;
    assert!(written.starts_with("HTTP/1.1 200"), "{written}");
    let view = json_body(&written);
    assert_eq!(view["kind"], "flashcards", "{view}");
    assert_eq!(view["cards"][0]["front"], "When was the peace signed?");
    assert_eq!(view["cards"][0]["citation"]["verified"], true, "{view}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_is_written_from_a_text_source_by_the_users_server() {
    let model = stand_in_model(
        "## Summary\n\nThe peace was signed in 1648 [[A0|signed in 1648 and ended the Thirty Years' War]].",
    )
    .await;
    let (addr, _) = history_notebook("report-cloud").await;
    use_stand_in(addr, &model).await;
    let report = call(
        addr,
        "POST",
        "/api/notebooks/history/reports",
        Some("right-token"),
        r#"{"kind":"briefing"}"#,
    )
    .await;
    assert!(report.starts_with("HTTP/1.1 200"), "{report}");
    assert!(report.contains("event: note"), "{report}");
    assert!(report.contains("event: text"), "{report}");
    assert!(report.contains(r#""verified":true"#), "{report}");
    assert!(report.contains("event: done"), "{report}");
}

#[cfg(not(feature = "local-models"))]
#[tokio::test]
async fn an_audio_overview_is_refused_with_the_documented_error() {
    let (addr, _) = history_notebook("audio-cloud").await;
    let refused = call(
        addr,
        "POST",
        "/api/notebooks/history/studio",
        Some("right-token"),
        r#"{"kind":"audio"}"#,
    )
    .await;
    assert!(refused.starts_with("HTTP/1.1 400"), "{refused}");
    assert!(
        refused.contains("Audio overviews are disabled in this build."),
        "{refused}"
    );
}

#[cfg(not(feature = "local-models"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_recording_is_refused_with_the_documented_error() {
    let (addr, _) = history_notebook("recording-cloud").await;
    let refused = upload(
        addr,
        "/api/notebooks/history/sources/file",
        "talk.mp3",
        b"not really sound",
    )
    .await;
    assert!(refused.starts_with("HTTP/1.1 400"), "{refused}");
    assert!(
        refused.contains("transcription is disabled in this build"),
        "{refused}"
    );
}

#[cfg(not(feature = "local-models"))]
#[tokio::test(flavor = "multi_thread")]
async fn a_scanned_pdf_is_stored_with_the_documented_error() {
    let (addr, _) = history_notebook("scan-cloud").await;
    let added = upload(
        addr,
        "/api/notebooks/history/sources/file",
        "scan.pdf",
        &textless_pdf(),
    )
    .await;
    assert!(added.starts_with("HTTP/1.1 200"), "{added}");
    let view = json_body(&added);
    let source = view["sources"]
        .as_array()
        .and_then(|s| s.iter().find(|s| s["title"] == "scan"))
        .unwrap_or_else(|| panic!("the scan was not stored: {view}"));
    assert_eq!(source["kind"], "pdf", "{view}");
    assert!(
        source["error"]
            .as_str()
            .is_some_and(|e| e.contains("This PDF is scanned. OCR is disabled in this build.")),
        "{view}"
    );
}

#[tokio::test]
async fn settings_persist_profiles_helper_model_and_ocr_script() {
    let addr = serve("settings-extra").await;
    let t = Some("right-token");
    let body = r#"{"chat_model":"open_router::nvidia/nemotron-3.5-lightning:free","helper_model":"deepseek-flash","thinking":"low","ocr_script":"cyrillic","profiles":[{"name":"Fast","model":"deepseek-flash","thinking":"off"},{"name":"Plain","model":"deepseek-flash"}]}"#;
    let saved = call(addr, "PUT", "/api/settings", t, body).await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    let view = json_body(&call(addr, "GET", "/api/settings", t, "").await);
    assert_eq!(view["helper_model"], "deepseek-flash");
    assert_eq!(view["ocr_script"], "cyrillic");
    assert_eq!(view["profiles"][0]["name"], "Fast");
    assert_eq!(view["profiles"][0]["thinking"], "off");
    assert_eq!(view["profiles"][1]["thinking"], "default");
}

#[tokio::test]
async fn bibtex_and_notebook_zip_exports_return_valid_downloads() {
    let (addr, _) = history_notebook("exports-api").await;
    let t = Some("right-token");
    let bib = call(addr, "GET", "/api/notebooks/history/bibtex", t, "").await;
    assert!(bib.starts_with("HTTP/1.1 200"), "{bib}");
    assert!(bib.contains("title = {Westphalia}"), "{bib}");

    let (head, zip) = download(addr, "/api/notebooks/history/export").await;
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(
        head.to_ascii_lowercase()
            .contains("content-type: application/zip"),
        "{head}"
    );
    assert!(
        zip.starts_with(b"PK\x03\x04"),
        "response body should be a valid zip archive"
    );
    let cache = std::env::temp_dir()
        .join(format!("maddylab-exports-api-{}", std::process::id()))
        .join("library/history/.maddylab");
    let left_behind: Vec<_> = std::fs::read_dir(cache)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name.to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(left_behind.is_empty(), "{left_behind:?}");
}

/// An export from one library, restored into another, keeps every plain file,
/// and importing the same archive twice never overwrites the first notebook.
#[cfg(not(feature = "local-models"))]
#[tokio::test(flavor = "multi_thread")]
async fn an_exported_notebook_is_imported_into_another_library() {
    let model = stand_in_model("The peace was signed in 1648 [[A0|signed in 1648]].").await;
    let (from, _) = history_notebook("import-from").await;
    let t = Some("right-token");
    use_stand_in(from, &model).await;
    call(
        from,
        "POST",
        "/api/notebooks/history/notes",
        t,
        r#"{"title":"Key dates","body":"Signed in 1648."}"#,
    )
    .await;
    let asked = call(
        from,
        "POST",
        "/api/notebooks/history/ask",
        t,
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    assert!(asked.contains("event: done"), "{asked}");
    let (_, zip) = download(from, "/api/v1/notebooks/history/export").await;

    let to = serve("import-to").await;
    let no_token = call(to, "POST", "/api/v1/notebooks/import", None, "").await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");
    let imported = upload(to, "/api/v1/notebooks/import", "history.zip", &zip).await;
    assert!(imported.starts_with("HTTP/1.1 200"), "{imported}");
    let view = json_body(&imported);
    assert_eq!(view["slug"], "history");
    assert_eq!(view["title"], "History");
    // The source, its letter, the note and the conversation all survived.
    assert_eq!(view["sources"].as_array().unwrap().len(), 1);
    assert_eq!(view["sources"][0]["letter"], "A");
    let notes = json_body(&call(to, "GET", "/api/notebooks/history/notes", t, "").await);
    assert_eq!(notes[0]["title"], "Key dates");
    let chats = json_body(&call(to, "GET", "/api/notebooks/history/chats", t, "").await);
    assert_eq!(chats.as_array().unwrap().len(), 1, "{chats}");
    // The note's text came across too, not just its title.
    let note_id = notes[0]["id"].as_str().unwrap().to_string();
    let note = json_body(
        &call(
            to,
            "GET",
            &format!("/api/notebooks/history/notes/{note_id}"),
            t,
            "",
        )
        .await,
    );
    assert!(
        note["body"].as_str().unwrap().contains("Signed in 1648."),
        "{note}"
    );

    // A second import of the same archive becomes its own notebook.
    let again = upload(to, "/api/v1/notebooks/import", "history.zip", &zip).await;
    assert!(again.starts_with("HTTP/1.1 200"), "{again}");
    assert_eq!(json_body(&again)["slug"], "history-2");
    let listed = json_body(&call(to, "GET", "/api/notebooks", t, "").await);
    assert_eq!(listed.as_array().unwrap().len(), 2);
    // The first import is untouched.
    let first = json_body(&call(to, "GET", "/api/notebooks/history", t, "").await);
    assert_eq!(first["sources"].as_array().unwrap().len(), 1);

    // Something that isn't a notebook archive is refused and leaves nothing.
    let refused = upload(to, "/api/v1/notebooks/import", "notes.zip", b"not a zip").await;
    assert!(refused.starts_with("HTTP/1.1 400"), "{refused}");
    let library = std::env::temp_dir()
        .join(format!("maddylab-import-to-{}", std::process::id()))
        .join("library");
    let leftovers: Vec<_> = std::fs::read_dir(&library)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".import-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[tokio::test]
async fn a_link_is_added_even_if_the_reader_leaves_first() {
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let site = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/westphalia.html", site.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut conn, _) = site.accept().await.unwrap();
        let mut request = [0; 2048];
        let _ = conn.read(&mut request).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let html = "<!doctype html><title>Peace of Westphalia</title><h1>Peace of Westphalia</h1>\
            <p>The Peace of Westphalia is the collective name for two peace treaties signed in \
            October 1648 in the Westphalian cities of Osnabrück and Münster. They ended the \
            Thirty Years' War and brought peace to the Holy Roman Empire.</p>";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = conn.write_all(response.as_bytes()).await;
    });
    let addr = serve("leave").await;
    let t = Some("right-token");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"History"}"#).await;
    let body = format!(r#"{{"url":"{url}"}}"#);
    let add = call(addr, "POST", "/api/notebooks/history/sources/url", t, &body);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), add)
            .await
            .is_err(),
        "the site answers only after the reader leaves"
    );
    for _ in 0..50 {
        let notebook = json_body(&call(addr, "GET", "/api/notebooks/history", t, "").await);
        if notebook["sources"].as_array().is_some_and(|s| s.len() == 1) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the link was never added");
}

#[tokio::test]
async fn links_reach_this_machine_only_when_private_links_are_allowed() {
    let addr = serve_with("public-only", false).await;
    let t = Some("right-token");
    call(addr, "POST", "/api/notebooks", t, r#"{"title":"History"}"#).await;
    let body = r#"{"url":"http://127.0.0.1:9/westphalia.html"}"#;
    let added = call(addr, "POST", "/api/notebooks/history/sources/url", t, body).await;
    assert!(
        added.starts_with("HTTP/1.1 502") && added.contains("--allow-private-links"),
        "{added}"
    );
}

#[tokio::test]
async fn image_search_needs_auth_and_an_empty_query_returns_no_results() {
    let addr = serve("image-search-auth").await;
    let no_token = call(
        addr,
        "GET",
        "/api/notebooks/birds/images/search?q=birds",
        None,
        "",
    )
    .await;
    assert!(no_token.starts_with("HTTP/1.1 401"), "{no_token}");

    call(
        addr,
        "POST",
        "/api/notebooks",
        Some("right-token"),
        r#"{"title":"Birds"}"#,
    )
    .await;
    let empty = call(
        addr,
        "GET",
        "/api/notebooks/birds/images/search?q=",
        Some("right-token"),
        "",
    )
    .await;
    assert!(empty.starts_with("HTTP/1.1 200"), "{empty}");
    assert_eq!(json_body(&empty)["images"], serde_json::json!([]));
}

#[tokio::test]
async fn settings_take_a_search_backend_and_search_keys() {
    let addr = serve("search-settings").await;
    let body = r#"{"search":{"backend":"searxng","searxng_url":"http://localhost:8888"},"keys":{"TAVILY_API_KEY":"tvly-secret"}}"#;
    let saved = call(addr, "PUT", "/api/settings", Some("right-token"), body).await;
    let view = json_body(&saved);
    assert_eq!(view["search"]["backend"], "searxng");
    assert_eq!(view["search"]["searxng_url"], "http://localhost:8888");
    let tavily = view["search_keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["key_env"] == "TAVILY_API_KEY")
        .unwrap();
    assert_eq!(tavily["saved"], true);
    assert!(!saved.contains("tvly-secret"));
}

#[tokio::test]
async fn settings_take_an_image_backend_engine_and_key() {
    let addr = serve("image-settings").await;
    let body = r#"{"image_backend":"google","google_cx":"cx-123","keys":{"GOOGLE_CSE_API_KEY":"cse-secret"}}"#;
    let saved = call(addr, "PUT", "/api/settings", Some("right-token"), body).await;
    let view = json_body(&saved);
    assert_eq!(view["image_backend"], "google");
    assert_eq!(view["google_cx"], "cx-123");
    let key = view["image_keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["key_env"] == "GOOGLE_CSE_API_KEY")
        .unwrap();
    assert_eq!(key["saved"], true);
    assert!(!saved.contains("cse-secret"));
    let cleared = call(
        addr,
        "PUT",
        "/api/settings",
        Some("right-token"),
        r#"{"google_cx":""}"#,
    )
    .await;
    assert!(json_body(&cleared)["google_cx"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn openapi_document_matches_handlers_and_has_no_secrets() {
    let (addr, _) = history_notebook("openapi").await;
    let response = call(addr, "GET", "/api/v1/openapi.json", None, "").await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains("content-type: application/json"),
        "{response}"
    );
    let doc = json_body(&response);
    assert_eq!(doc["openapi"], "3.1.0");
    assert_eq!(doc["info"]["title"], "MaddyLab API");
    assert!(doc["paths"]["/notebooks/{slug}/quick-ask"]["post"].is_object());
    // The unversioned mount serves the same document.
    let alias = json_body(&call(addr, "GET", "/api/openapi.json", None, "").await);
    assert_eq!(doc, alias);

    // Every reference resolves, so a validator would not stop at a dead link.
    let mut refs = Vec::new();
    collect_refs(&doc, &mut refs);
    assert!(!refs.is_empty());
    for reference in &refs {
        assert!(
            resolve_ref(&doc, reference).is_some(),
            "unresolved $ref {reference}"
        );
    }

    // Every route except sign-in needs auth; every templated slug is declared.
    for (path, item) in doc["paths"].as_object().unwrap() {
        for (method, operation) in item.as_object().unwrap() {
            if method == "parameters" {
                continue;
            }
            let operation = operation.as_object().unwrap();
            assert!(
                operation.get("operationId").is_some(),
                "{method} {path} has no operationId"
            );
            assert!(operation["responses"].is_object(), "{method} {path}");
            let secured = operation
                .get("security")
                .or_else(|| doc.get("security"))
                .and_then(|s| s.as_array())
                .is_some_and(|s| !s.is_empty());
            if path == "/login" {
                assert!(!secured, "{method} {path} must be public");
            } else {
                assert!(secured, "{method} {path} must need auth");
                assert!(
                    operation["responses"].get("401").is_some(),
                    "{method} {path} does not document 401"
                );
            }
            if path.contains("{slug}") {
                let params = item
                    .get("parameters")
                    .or_else(|| operation.get("parameters"))
                    .and_then(|p| p.as_array())
                    .expect("slug parameters");
                assert!(
                    params.iter().any(|p| {
                        p["name"] == "slug" && p["in"] == "path" && p["required"] == true
                    }),
                    "{method} {path} does not declare slug"
                );
            }
        }
    }

    // No schema or default leaks a secret; a password is only accepted by login.
    let mut keys = Vec::new();
    collect_keys(&doc, "", &mut keys);
    const SECRETS: [&str; 6] = [
        "refresh_token",
        "has_password",
        "client_secret",
        "smtp_password",
        "api_key",
        "key_env",
    ];
    for path in &keys {
        let key = path.rsplit('/').next().unwrap();
        assert!(!SECRETS.contains(&key), "the document exposes {path}");
        if key == "password" {
            assert!(
                path.contains("/components/schemas/Login/"),
                "a password field leaked at {path}"
            );
        }
    }

    // The one-shot response has exactly the keys its schema requires.
    let model = stand_in_model("The peace was signed in 1648 [[A0|signed in 1648]].").await;
    use_stand_in(addr, &model).await;
    let t = Some("right-token");
    let quick = json_body(
        &call(
            addr,
            "POST",
            "/api/notebooks/history/quick-ask",
            t,
            r#"{"question":"When was the peace signed?"}"#,
        )
        .await,
    );
    let quick_schema = &doc["components"]["schemas"]["QuickAnswer"];
    assert_same_keys(&quick, quick_schema, "QuickAnswer");
    assert_same_keys(
        &quick["passages"],
        &doc["components"]["schemas"]["Passages"],
        "Passages",
    );
    let citations = quick["citations"].as_array().unwrap();
    assert!(!citations.is_empty(), "{quick}");
    assert_properties_only(
        &citations[0],
        &doc["components"]["schemas"]["Citation"],
        "Citation",
    );

    // The streamed answer emits only documented events, and its `passages`
    // and final turn have the documented shapes.
    let streamed = call(
        addr,
        "POST",
        "/api/notebooks/history/ask",
        t,
        r#"{"question":"When was the peace signed?"}"#,
    )
    .await;
    let events = sse_events(&streamed);
    let documented: Vec<String> = doc["paths"]["/notebooks/{slug}/ask"]["post"]["responses"]["200"]
        ["x-sse-events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        documented,
        ["passages", "text", "cite", "thinking", "done", "error"]
    );
    for (name, _) in &events {
        assert!(documented.contains(name), "undocumented event {name}");
    }
    let passages = events
        .iter()
        .find(|(name, _)| name == "passages")
        .map(|(_, data)| data)
        .expect("a passages event");
    assert_same_keys(
        passages,
        &doc["components"]["schemas"]["Passages"],
        "Passages",
    );
    let done = events
        .iter()
        .find(|(name, _)| name == "done")
        .map(|(_, data)| data)
        .expect("a done event");
    assert_same_keys(done, &doc["components"]["schemas"]["TurnView"], "TurnView");
}

fn collect_refs(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map {
                if key == "$ref"
                    && let Some(reference) = value.as_str()
                {
                    out.push(reference.to_string());
                }
                collect_refs(value, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_refs(item, out);
            }
        }
        _ => {}
    }
}

fn resolve_ref<'a>(doc: &'a serde_json::Value, reference: &str) -> Option<&'a serde_json::Value> {
    let mut value = doc;
    for part in reference.strip_prefix("#/")?.split('/') {
        let key = part.replace("~1", "/").replace("~0", "~");
        value = value.get(key)?;
    }
    Some(value)
}

fn collect_keys(value: &serde_json::Value, path: &str, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map {
                let here = format!("{path}/{key}");
                out.push(here.clone());
                collect_keys(value, &here, out);
            }
        }
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                collect_keys(item, &format!("{path}/{index}"), out);
            }
        }
        _ => {}
    }
}

fn assert_same_keys(value: &serde_json::Value, schema: &serde_json::Value, name: &str) {
    let mut actual: Vec<String> = value
        .as_object()
        .unwrap_or_else(|| panic!("{name} is not an object: {value}"))
        .keys()
        .cloned()
        .collect();
    actual.sort();
    let mut expected: Vec<String> = schema["required"]
        .as_array()
        .unwrap_or_else(|| panic!("{name} has no required list"))
        .iter()
        .map(|k| k.as_str().unwrap().to_string())
        .collect();
    expected.sort();
    assert_eq!(actual, expected, "{name} keys drifted: {value}");
}

fn assert_properties_only(value: &serde_json::Value, schema: &serde_json::Value, name: &str) {
    let properties = schema["properties"].as_object().unwrap();
    for key in value.as_object().unwrap().keys() {
        assert!(
            properties.contains_key(key),
            "{name} has undocumented key {key}: {value}"
        );
    }
}
