# Live tests

The default test run is offline: no API key, no model download, no outside
service. Every test that leaves this machine checks `MADDYLAB_LIVE=1` first
(and still accepts the older `STUDYBOT_LIVE=1`), prints a `skipped:` line and
returns when it is not set. The regular CI job never sets it; the daily
`.github/workflows/live.yml` run does.

## What needs the flag

| Command | What it calls | Needs |
| --- | --- | --- |
| `cargo test -p maddylab-core --test live -- --nocapture` | DeepSeek (a real answer), YouTube captions and playlists, Wikipedia extraction, DuckDuckGo, OpenRouter's model list | `DEEPSEEK_API_KEY`; no key for the web checks |
| `cargo test -p maddylab-core --lib --features local-models -- "ocr::" "embed::" "retrieve::"` | Downloads the OCR and EmbeddingGemma models and runs them | Network, ~250 MB |
| `cargo test -p maddylab-core --lib -- "youtube::" "search::"` | Each YouTube caption client and each DuckDuckGo result page by itself | Network |
| `npm --prefix ui run test:e2e` | The notebook flow against the real model | `DEEPSEEK_API_KEY` |

`crates/core/tests/live.rs` skips a service that turns this machine away (403,
429, "not a bot", a timeout) with a `::warning::` line, because data-center
addresses are refused often. Any other error fails the run.

## What stays offline

- Google Drive: `crates/core/src/gdocs.rs` and the server tests use a stub
  base URL, so no consent screen is needed. `MADDYLAB_GOOGLE_ACCESS_TOKEN`
  is not read anywhere; a live Drive run is manual.
- Email: `crates/core/tests/smtp.rs` starts a plain SMTP sink on loopback, so
  it is a normal (not live) test.
- Search backends and image backends: each service is stubbed on loopback in
  the unit tests.

## Running a live check locally

```sh
MADDYLAB_LIVE=1 DEEPSEEK_API_KEY=sk-... cargo test -p maddylab-core --test live --locked -- --nocapture
MADDYLAB_LIVE=1 cargo test -p maddylab-core --lib --locked --features local-models -- "ocr::" "embed::" "retrieve::"
MADDYLAB_LIVE=1 cargo test -p maddylab-core --lib --locked -- "youtube::" "search::"
DEEPSEEK_API_KEY=sk-... npm --prefix ui run test:e2e
```

The browser flows that need no key are `npm --prefix ui run test:flows`; they
run in the normal CI job.
