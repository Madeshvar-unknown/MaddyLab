# MaddyLab — Implementation Tickets

Derived from `PLAN.md` and verified against the real code at `C:\Users\amade\bowerbird`
(Bowerbird 0.2.1, git `b118620`, clean tree). Paths are relative to that root unless absolute.

Status legend: `TODO` · `DOING` · `BLOCKED` · `DONE` · `DEFERRED` · `WON'T DO`

---

## 0. Verification summary (read first)

### 0.1 Can code from `C:\Users\amade\bowerbird` be used immediately to build?

**No — not on this machine, as-is.** The tree is source-complete and lock-filed; the gap is
environment, not code.

| Check | Result | Evidence |
|---|---|---|
| Rust toolchain | **Missing** — no `rustc`, `cargo`, `rustup`, no `~/.cargo` | `where.exe cargo` empty |
| Pinned toolchain | `1.99.1`; workspace `rust-version = "1.95"`, edition 2024 | `rust-toolchain.toml`, `Cargo.toml` |
| Node / npm | Present — v26.13.1 / 11.20.0 | shell |
| UI deps | **Missing** — no `ui/node_modules`; `ui/package-lock.json` present | `Test-Path` |
| UI build | **Missing** — no `ui/build`; server degrades to API-only | `main.rs:47-53` |
| PDFium | **Missing** — no `vendor/pdfium`, no `MADDYLAB_PDFIUM_DIR` | `scripts/fetch-pdfium.sh` |
| Cargo lock | Present → reproducible dependency graph | root |
| Upstream CI | Linux-only (`ubuntu-24.04`); Windows `.exe` cross-built from Linux | `.github/workflows/ci.yml`, `scripts/windows.sh` |

Consequences:

- `cargo build -p maddylab-server` **should** work natively on Windows once rustup + MSVC
  Build Tools are installed, but that path is **not upstream-tested** and is unverified here.
- `maddylab-desktop.exe` is officially produced **from Linux** with
  `cargo-xwin` + clang/lld/llvm (`scripts/windows.sh`), not natively on Windows.
- `fastembed` (`ort-download-binaries-rustls-tls`) downloads ONNX Runtime binaries **at build
  time**; the build needs network. `crates/speech` compiles whisper/kokoro/g2p; `oar-ocr`
  compiles OCR. All three are heavy — E1 removes them.
- PDFium is loaded dynamically at **runtime**, so a server build does not need the DLL, but any
  PDF ingest does. `README.md:235-239` requires `scripts/fetch-pdfium.sh` +
  `MADDYLAB_PDFIUM_DIR` before `cargo run`.
- The UI build must exist before the desktop crate compiles (`ui/build` is embedded), and both
  browser suites serve it.

**Verdict:** every MaddyLab module is reusable, but "build immediately" requires SB-002
(toolchain) and SB-003 (UI deps/build). Nothing in `D:\My-projects\MaddyLab` exists yet.

### 0.2 What PLAN.md gets wrong (corrections baked into the tickets)

| # | Plan claim | Reality |
|---|---|---|
| 1 | Remove `fastembed 0.3`, `ort 1.19`, `loqui_*`, `whisper-rs`, `opus`, `pdfium-render 0.9` from `crates/core/Cargo.toml` | Core has `fastembed =7.1.1`, `oar-ocr 0.10`, `pdfium-render 0.9` (`pdfium_7881`, `thread_safe`), and no loqui/whisper. Speech lives in `crates/speech` (`loqui-g2p/kokoro/whisper 0.4`, `opus-pure`, `symphonia`). Deleting the wrong lines breaks the build. |
| 2 | Google Docs export via `docs.googleapis.com/v1/documents/{id}:export` | No such endpoint. Use Drive v3: `GET https://www.googleapis.com/drive/v3/files/{id}/export?mimeType=text/markdown` (or `text/plain`). `documents.get` returns Docs JSON, not Markdown. |
| 3 | Image search → "downloads image → `add_file()`" | There is no `SourceKind::Image`; `check_file` rejects images (`notebook/add.rs:273-300`). Images are figures only (`save_image`, `sources::source_image`). Needs a design decision (SB-030). |
| 4 | "Model can call image search as a tool (add to `ask::prompt`)" | `ask` has no tool-calling loop. Research is server-orchestrated (`research.rs`). Image search must be a UI/endpoint flow or a pre-answer step like `research`. |
| 5 | Disable models by "don't call `download()`" only | Jobs are spawned from `notebook_view`/`start_*`; you must gate the spawns, the modules, the settings fields, and the dependencies. `embed::fill` lives in `server/src/embedding.rs`, not core. |
| 6 | "Mobile API is already usable" | Largely true: REST + SSE plus a shipped Tauri/Android app (`crates/desktop`, `cdylib`). But `/api` is unversioned and the UI depends on exact shapes; versioning must alias, not replace. No import endpoint, no OpenAPI, no push. |
| 7 | PDFium optional / replaceable | PDFium is the PDF engine; `scripts/fetch-pdfium.sh` + `vendor/pdfium/lib` is a hard build/run prerequisite for PDF features. Replacing it is its own ticket, not a freebie. |
| 8 | Source identity / citation invariants | Correct: 12-hex SHA-256 ids, letters never reused, passages never cross sections (`notebook/add.rs:232-268`). Preserve them in every new ingest path. |

### 0.3 Reuse map (verified extension points)

| Need | Existing code | Reuse verdict |
|---|---|---|
| Fetch URL / page bytes | `web::Page`, `web::fetch(url, Reach)` (`web.rs:31-36,101-156`) | Use directly |
| Extract HTML → Markdown | `web::extract(&html, Some(url))` | Use directly |
| Add a page (PDF/YouTube/HTML) | `Notebook::add_web_page(url, &Page)` (`notebook/add.rs:192-230`) | Use directly |
| Add Markdown/text | `Notebook::add_text(title, text)` (`add.rs:169-177`) | Use; extend for URL dedupe |
| Add raw bytes / dedupe / letters | `add_bytes` (private, `add.rs:232-268`) | Extend in core |
| File kind gate | `notebook::check_file` (`add.rs:273+`) | Extend for new kinds |
| Notebook view for responses | `notebook_view(state, slug)` (`notebooks.rs:155+`), `NotebookView` (`:118-132`) | Use directly |
| Settings persistence | `Settings` (`core/settings.rs:60-91`), `save_to` 0600 (`:161-174`), `SharedSettings` | Extend |
| Secrets never returned | `SettingsView` maps keys to `has_key/saved` (`server/settings.rs:17-65`) | Follow pattern |
| Web search backends | `search::{Backend, SearchSettings, Hit, search, merge}` (`core/search.rs:14-44`, `search` `:91`, `merge` `:407`) | Extend |
| Query writing by model | `search::queries` (`:55`), `ask::complete`, `ask::json_object`, `ask::helper` | Use directly |
| Server-orchestrated research | `research.rs:34-78` | Template for new flows |
| Streaming answers | SSE `passages` / `text` / `cite` / `done` / `error` (`chats.rs:40-84,246-259`) | Extend, don't change |
| Chat export | `export::chat_markdown` (`export.rs:20`), `bibtex` (`:129`), `notebook_zip` (`:214`) | Reuse; add HTML/plain |
| Auth | token + 30-day `maddylab_session` cookie, constant-time compare (`lib.rs:242-328`) | Reuse |
| Locks / blocking / detached | `lock_for`, `blocking`, `detached` (`lib.rs:88-97,388-403`) | Use in every handler |
| Background job progress | `jobs`, `Progress`, `claim_job`/`report` (`lib.rs:76-83`, `speech.rs`) | Reuse for new jobs |
| Figures | `Notebook::save_image` (`notebook.rs:324`), `sources::source_image` | Reuse for images |
| UI add dialog | `ui/src/lib/components/AddSources.svelte` (files/URL/text/bulk tabs) | Extend |
| UI API client | `ui/src/lib/api.ts` (fetch wrapper, SSE reader `ask()`) | Extend |
| Desktop/Android shell | `crates/desktop` (Tauri 2, cdylib) + `scripts/android.sh` | Reuse; no new mobile app needed |

---

## 1. How to read a ticket

Each ticket has: **Goal**, **Reuse/New**, **Files**, **Steps**, **Acceptance**, **Verify**,
**Risks**, **Depends**. IDs are stable; do not renumber. "Verify" commands are run from the
MaddyLab root (a copy of the MaddyLab tree) and assume SB-002/SB-003 are done.

Definition of done for every ticket: `cargo fmt`, `cargo clippy -D warnings`,
`cargo test -p <crate>`, UI `check`, no secret in logs/responses, no new route without the
`require_token` middleware, and old `notebook.toml` / `settings.toml` still load.

---

## Epic E0 — Baseline import and build proof

### SB-001 — Import MaddyLab into MaddyLab, preserve provenance
- **Status:** DONE · **Depends:** —
- **Goal:** `D:\My-projects\MaddyLab` becomes a buildable workspace identical to MaddyLab
  `0.2.1` (`b118620`), with upstream history/attribution intact.
- **Reuse/New:** reuse the whole tree; new root files only.
- **Files:** `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `crates/**`, `ui/**`,
  `scripts/**`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, `README.md`, `ARCHITECTURE.md`,
  `PLAN.md` (keep as design input).
- **Steps:**
  1. Copy the tree excluding `target/`, `dist/`, `node_modules/`, `ui/build/`, `.git/`
     (or clone and re-point `origin` so history is kept — preferred).
  2. Keep crate names (`maddylab-core`, `maddylab-server`, …) for now; branding is SB-004.
     Renaming crates in the same commit as the import makes every diff unreadable.
  3. Add `maddylab/` marker docs: `Tickets.md` (this file), and a short `STATUS.md`.
  4. Record the upstream commit and the provenance note in `README.md`.
- **Acceptance:** `cargo metadata --no-deps` parses; workspace member list unchanged;
  `LICENSE` and `THIRD_PARTY_NOTICES.md` present; no build artifacts committed.
- **Verify:** `cargo metadata --no-deps --format-version 1 > $null`
- **Risks:** copying without `.git` loses the ability to merge upstream fixes; prefer a fork.

### SB-002 - Provision the Windows build environment
- **Status:** DONE · **Depends:** SB-001 · **Blocks:** every Rust ticket
- **Goal:** `cargo build -p maddylab-server` and `cargo test -p maddylab-core` run locally.
- **Reuse/New:** new environment.
- **Files:** none (docs update in `BUILD.md`).
- **Steps:**
  1. Install rustup, then `rustup toolchain install 1.99.1` (or whatever `rust-toolchain.toml`
     pins; if the pinned channel is unavailable, bump the pin **and** `rust-version`
     together and record why).
  2. Install Visual Studio Build Tools with "Desktop development with C++" (MSVC linker +
     Windows SDK). Verify `link.exe` is on the PATH used by the shell.
  3. `rustup component add clippy rustfmt`.
  4. PDFium: `scripts/fetch-pdfium.sh` only maps linux/mac/android (`:53-59`), so it cannot
     give you a Windows DLL. Download `pdfium-win-x64.tgz` from the same release
     (`https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7881/`),
     extract `bin/pdfium.dll` into e.g. `vendor/pdfium/lib/`, and set
     `MADDYLAB_PDFIUM_DIR=<abs>/vendor/pdfium/lib` (`pdf.rs:15,42-63`). Keep the build
     number in sync with the `pdfium_7881` feature in `crates/core/Cargo.toml`. Loading is
     dynamic at runtime (`Pdfium::bind_to_library`), so no link-time dependency; without the
     DLL, PDF ingest fails with the message at `pdf.rs:70`.
  5. `npm --prefix ui ci`.
  6. First build with the heavy models still on: `cargo build -p maddylab-server --locked`.
     Expect `ort` to download ONNX Runtime into its cache (network required).
  7. Record timings/failures in `BUILD.md`.
- **Acceptance:** `cargo run -p maddylab-server -- --library <tmp> --addr 127.0.0.1:7477`
  prints a token and answers `GET /api/notebooks` with the bearer token.
- **Verify:**
  `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --locked -- -D warnings`
  · `cargo test --workspace --locked`
- **Risks:** upstream CI is Linux-only; a native Windows build may hit `pdfium-render` /
  `ort` / `symphonia` path issues. If it does, fall back to WSL2 (Ubuntu 24.04) as the
  supported build host and keep Windows only for the desktop shell.

### SB-003 - UI build + smoke test
- **Status:** DONE · **Depends:** SB-001
- **Goal:** `ui/build/200.html` exists and the server serves the app.
- **Reuse/New:** existing SvelteKit app.
- **Files:** `ui/package.json`, `ui/svelte.config.js`, `ui/src/**`.
- **Steps:** `npm --prefix ui ci` → `npm --prefix ui run check` → `npm --prefix ui run build`;
  start the server with `--ui ui/build`.
- **Acceptance:** browser at `http://127.0.0.1:7477/#token=…` shows the sign-in/library;
  `ui/build/200.html` exists (`UI_SHELL`, `lib.rs:41`).
- **Verify:** `npm --prefix ui run check && npm --prefix ui run build`
- **Risks:** Node 26 vs CI's Node 22 — pin `.nvmrc`/`engines` if SvelteKit complains.

### SB-004 — Branding and storage rename (scoped, reversible)
- **Status:** DONE · **Depends:** SB-002 · **Priority:** low (cosmetic, high blast radius)
- **Goal:** MaddyLab name without breaking existing StudyBot data.
- **Reuse/New:** rename only the public surface.
- **Files:** `crates/server/src/lib.rs` (`SESSION_COOKIE`), `crates/core/src/settings.rs`
  (`CONFIG_ENV`, `path()`, `models_dir()`), `crates/core/src/notebook.rs` (library root),
  `crates/server/src/main.rs` (token env + text), `crates/desktop/tauri.conf.json`, UI copy.
- **Steps:** introduce `MADDYLAB_*` env vars with `STUDYBOT_*` as a fallback; keep reading the
  old settings/library paths when the new one is absent; rename the cookie only with a
  one-time migration (or accept a re-login). Do **not** move `notebook.toml`.
- **Acceptance:** old library + settings still open; new env vars documented.
- **Verify:** unit test per env fallback; manual open of a copied library.
- **Risks:** renaming the settings path loses saved API keys; renaming the cookie signs users out.
- **Result:** only the visible surface changed. `core::env_var(&[new, old])` reads
  `MADDYLAB_CONFIG`, `MADDYLAB_HOME` and `MADDYLAB_PDFIUM_DIR` first and falls
  back to the `STUDYBOT_*` names. `folder_in` picks `~/.config/maddylab`,
  `~/MaddyLab` and `maddylab/models` only when the old `studybot` folder is
  absent, so an existing library, settings file and model cache open unchanged;
  `notebook.toml` never moves. The session cookie is `maddylab_session`; its
  domain string changed, so an upgrade signs browsers in again. `MADDYLAB_TOKEN`
  with `STUDYBOT_TOKEN` fallback, the printed startup text, the UI titles/copy,
  `docs/API.md` and the docs now say MaddyLab. Secrets already in the OS
  keychain under the earlier `studybot` service are still read; new writes use
  `maddylab`. Crate/binary names, the Tauri identifier and internal storage
  keys say maddylab; upstream provenance links are kept. Tests pin each fallback
  (config, library, PDFium dir, token env).

### SB-005 - CI seed: fmt, clippy, tests, UI check
- **Status:** DONE · **Depends:** SB-001
- **Goal:** Preserve upstream's quality gates on the fork before any feature work.
- **Reuse/New:** reuse `.github/workflows/ci.yml` as-is; only add what is missing for MaddyLab.
- **Files:** `.github/workflows/ci.yml`, `ui/package.json`.
- **Steps:** keep upstream's `fmt`/`clippy -D warnings`/`test`/`deny` + `npm ci`/`check`/`build`;
  add a `--no-default-features` matrix entry later in SB-062. Do not add a Windows job yet.
- **Acceptance:** CI is green on the imported tree, unchanged from upstream behavior.
- **Verify:** `cargo fmt --all --check` · `cargo clippy --workspace --all-targets --locked -- -D warnings`
  · `cargo test --workspace --locked` · `npm --prefix ui run check`.
- **Risks:** the first green run needs network for crates + `ort`; cache like upstream does.

---

## Epic E1 — Cloud-only baseline (no local models)

Motivation: PLAN.md §3. Target: keyword search + all LLM features work; no ONNX/whisper/kokoro.

### SB-010 — Feature-gate local model engines
- **Status:** DONE · **Depends:** SB-002
- **Goal:** One switch (`--no-default-features` or a `cloud` feature) removes
  embedding/OCR/transcription/TTS from the build and the runtime.
- **Reuse/New:** new cargo features; existing modules gated.
- **Files:** `crates/core/Cargo.toml`, `crates/server/Cargo.toml`, `crates/speech/Cargo.toml`,
  `crates/core/src/lib.rs`, `crates/server/src/lib.rs` (module list), `Cargo.toml`.
- **Steps:**
  1. Add `[features] default = ["local-models"]`, `local-models = ["dep:fastembed"]` in core;
     make `oar-ocr`, `fastembed` optional. Make `maddylab-speech` an optional server dep.
  2. `#[cfg(feature = "local-models")]` on `embed`, `ocr` modules and their `server` jobs;
     otherwise compile stubs that return `Error::Invalid("...disabled in cloud mode")` only
     where the API surface must stay (e.g. `ocr::Reader`, `embed::Embedder` traits used by
     tests). Prefer gating call sites, not inventing fake implementations.
  3. Keep `pdfium-render` always on: PDF ingest is required.
- **Acceptance:** `cargo tree -p maddylab-server --no-default-features` contains neither
  `fastembed`/`ort` nor `oar-ocr` nor `loqui-*`; server still starts.
- **Verify:** `cargo build -p maddylab-server --no-default-features --locked`; then the SB-015 suite.
- **Risks:** `retrieve.rs` and `index.rs` touch the vectors table; keep the schema and code
  paths, only disable the producer. `crates/core/Cargo.toml:11-13` pins `fastembed` to the same
  `ort 2.0.0-rc.13` that `crates/speech`'s Kokoro uses (two `ort` versions cannot link into one
  binary) — do not add a second `ort`-using crate while both features can be on.

### SB-011 — Disable embedding, keep hybrid retrieval honest
- **Status:** DONE · **Depends:** SB-010
- **Goal:** No 200 MB download, no background embed job; search/answers still correct.
- **Reuse/New:** `server/src/embedding.rs`, `core/src/retrieve.rs`, `core/src/index.rs`.
- **Files:** as above; `ui/src/**` progress copy if it mentions meaning-search.
- **Steps:** gate `start_embedding`/`embed_notebook`; ensure `retrieve::rank` (RRF) tolerates an
  empty `vectors` table (it already must, for a fresh notebook); hide/soften the
  "embedding" progress in `NotebookView`; document that search is BM25-only.
- **Acceptance:** adding a source triggers no model download; `/ask` and `/search` return
  results from FTS5 alone; `NotebookView.embedding` is `None`.
- **Verify:** run server with network blocked, add a pasted text source, ask a question using a
  stand-in model server; assert no `models/embeddinggemma` directory appears.
- **Risks:** silent quality regression for semantic queries — record it as expected behavior.

### SB-012 — Disable OCR, fail scanned PDFs clearly
- **Status:** DONE · **Depends:** SB-010
- **Goal:** Scanned PDFs produce a clear, actionable error instead of a stalled job.
- **Reuse/New:** `server/src/scans.rs`, `core/src/pdf.rs`, `sources::reread_source`.
- **Files:** as above; UI `SourcePane.svelte` message.
- **Steps:** gate `start_reading`; when a PDF has no text layer, do not create an OCR job — add
  the source with a stored failure reason or reject it at ingest with
  `Error::Invalid("This PDF is scanned. OCR is disabled in this build.")`. Make
  `POST /sources/{id}/reread` answer 400 in cloud mode.
- **Acceptance:** adding a scanned PDF never downloads a model; response error is explicit; no
  background job left in `jobs`.
- **Verify:** unit test with a text-less PDF fixture; assert HTTP 400 + message.
- **Risks:** changing ingest rejection could drop a file users expect to keep — prefer storing
  it with `excluded`/failure state over deleting.

### SB-013 — Disable transcription, TTS and audio studio
- **Status:** DONE · **Depends:** SB-010
- **Goal:** No audio/video transcription, no Kokoro audio overviews; UI hides both.
- **Reuse/New:** `server/src/speech.rs`, `core/src/notebook/add.rs` (`AUDIO_EXTENSIONS`),
  `server/src/studio.rs` (`record_audio`), `core/src/study.rs`, `ui/src/lib/api.ts`,
  `ui/src/routes/n/[slug]/studio/`, `ui/src/lib/components/AudioOverview.svelte`.
- **Files:** as above.
- **Steps:** gate `start_transcriptions` and `start_recording`; reject audio extensions in
  `check_file` with a clear message when the feature is off (keep the enum variant for old
  notebooks); remove the audio study kind from the API type + UI when gated.
- **Acceptance:** uploading an MP3 fails with an explicit message; studio has no audio action;
  old notebooks that already contain audio still open.
- **Verify:** unit test `check_file("x.mp3")`; UI check; manual studio dialog.
- **Risks:** serde enums in `api.ts`/`study.rs` must stay compatible with stored study sets.

### SB-014 — Trim dependencies and document the cloud build
- **Status:** DONE · **Depends:** SB-010
- **Goal:** Smaller build, no ONNX/whisper toolchain; documented trade-offs.
- **Files:** `crates/core/Cargo.toml`, `crates/server/Cargo.toml`, `Cargo.lock`, `BUILD.md`,
  `README.md`, `.github/workflows/ci.yml`.
- **Steps:** remove optional deps from the default graph; delete `crates/speech` from workspace
  members only if nothing else references it (desktop depends on server, not speech);
  regenerate `Cargo.lock`; add a CI job building `--no-default-features`.
- **Acceptance:** clean `cargo build --no-default-features` on the supported host; binary no
  longer links ONNX; CI has both graphs.
- **Verify:** `cargo tree -e features -p maddylab-core | Select-String "fastembed|oar-ocr|ort"`
  (must be empty), then `cargo build --workspace --no-default-features --locked`.
- **Risks:** workspace members must all still compile; `crates/desktop` embeds the UI.

### SB-015 — Cloud-only regression suite
- **Status:** DONE · **Depends:** SB-011, SB-012, SB-013
- **Goal:** Prove the four removed capabilities are off and the rest works.
- **Files:** `crates/server/src/tests.rs`, `crates/core/tests/`,
  `ui/tests/` (Playwright flows), `ui/build`.
- **Steps:** endpoint tests for add text/url, ask (stand-in model server), study create,
  report, export; assert audio/scanned/embedding paths return the documented errors; add a UI
  flow that adds text and asks.
- **Acceptance:** suite passes with no API key and no network.
- **Verify:** `cargo test --workspace --no-default-features --locked`;
  `cargo build -p maddylab-server --no-default-features && npm --prefix ui run test:flows`.
- **Result:** `crates/server/src/tests.rs` adds a keyless OpenAI-compatible stand-in server and
  drives ask, flashcards, a report, an audio-study 400, an MP3 upload 400, and a scanned PDF
  stored with its documented error over real HTTP. `ui/tests/flows.spec.ts` adds a pasted-text
  flow that asks and opens a checked citation. `ui/playwright.flows.config.ts` resolves the
  server binary to an absolute path so the flows also start under Windows `cmd`.
- **Risks:** Playwright needs the built UI and a listening port.

---

## Epic E2 — Google Docs ingestion

### SB-020 — Settings schema for Google OAuth
- **Status:** DONE · **Depends:** SB-002
- **Goal:** Persist client id/secret, refresh/access token, expiry, scopes; never return secrets.
- **Reuse/New:** extend `Settings` + `SettingsView` patterns.
- **Files:** `crates/core/src/settings.rs` (`Settings` `:59-90`),
  `crates/server/src/settings.rs` (`SettingsView` `:28-65`, `SettingsUpdate` `:104-119`),
  `ui/src/lib/api.ts` settings types, `ui/src/routes/settings/+page.svelte`.
- **Steps:** add `#[serde(default, skip_serializing_if = "Option::is_none")] google: Option<GoogleAuth>`
  where `GoogleAuth { client_id, client_secret, refresh_token, access_token, expires_at, scopes }`.
  Store secrets in `settings.toml` (already 0600) — do not put them in `keys` (that map is
  env-var shaped). Expose only `connected: bool`, `account: Option<String>`, `expires_at`.
- **Acceptance:** `GET /api/settings` never contains a token/secret; disconnect clears tokens.
- **Verify:** unit test round-trip + serialized view has no `client_secret`/`refresh_token`;
  endpoint test.
- **Risks:** writing secrets in plain TOML is the existing model (API keys do this). Call it out;
  optionally add OS keychain in SB-060.

### SB-021 — OAuth loopback flow (PKCE) for Drive
- **Status:** DONE · **Depends:** SB-020
- **Goal:** "Connect Google Drive" works from the browser/desktop without a public redirect URI.
- **Reuse/New:** new module; reuse `AppState` settings write path (`SharedSettings`,
  `settings_path`, `save_to`).
- **Files:** new `crates/server/src/google.rs` (+ `mod google;` in `lib.rs`), `lib.rs` router.
- **Steps:**
  1. `GET /api/settings/google/start` → build `https://accounts.google.com/o/oauth2/v2/auth`
     with `client_id`, `redirect_uri=http://127.0.0.1:<port>/api/settings/google/callback`,
     `response_type=code`, `scope=https://www.googleapis.com/auth/drive.readonly`,
     `access_type=offline`, `prompt=consent`, random `state`, PKCE `code_challenge`.
     Return `{ url, state }`; keep `state`+verifier in memory with a 10-minute TTL.
  2. `GET /api/settings/google/callback?code&state` → verify state, exchange at
     `https://oauth2.googleapis.com/token` (code + verifier), store refresh/access/expiry,
     redirect to `/settings?google=connected`.
  3. Refresh helper: if `expires_at - 60s < now`, refresh before use; on `invalid_grant`,
     clear the connection and return a 401-style `ApiError` telling the user to reconnect.
  4. `POST /api/settings/google/disconnect` clears the block.
- **Acceptance:** starting the flow opens Google consent; callback stores tokens; the settings
  view flips `connected`; refresh happens transparently.
- **Verify:** manual with a test OAuth client; unit test state/PKCE generation and rejection of
  a reused/expired state.
- **Risks:** Google requires an OAuth consent screen + test users until verification; loopback
  redirect must match exactly; the server must know its own port (add to `Config` or derive
  from the request `Host`).

### SB-022 — Core Drive client
- **Status:** DONE · **Depends:** SB-021
- **Goal:** `gdocs::search(token, query)` and `gdocs::export(token, file_id)` returning Markdown.
- **Reuse/New:** new `crates/core/src/gdocs.rs`; reuse `crate::http::client()`, `retry`.
- **Files:** `crates/core/src/gdocs.rs`, `crates/core/src/lib.rs`.
- **Steps:**
  1. `GET https://www.googleapis.com/drive/v3/files?q=<mimeType='application/vnd.google-apps.document' and trashed=false and name contains '…'>&fields=files(id,name,modifiedTime,webViewLink)&pageSize=25`
  2. `GET https://www.googleapis.com/drive/v3/files/{id}/export?mimeType=text/markdown` →
     bytes → `String::from_utf8` (reject with `Error::Invalid` otherwise).
  3. Parse `https://docs.google.com/document/d/{id}/edit…` → id.
  4. Map 401 → "Reconnect Google Drive", 403/404 → not found/no access, 429 → retry.
- **Acceptance:** doc id + token yields markdown; a missing id gives a clean error; no token in
  error text.
- **Verify:** unit tests for URL parsing and response mapping; live test behind an env flag.
- **Risks:** Drive export rejects some Docs (e.g. very large files) — fall back to
  `documents.get` + a Docs-JSON→text converter only if proven necessary.

### SB-023 — Ingest Markdown with URL identity
- **Status:** DONE · **Depends:** SB-022
- **Goal:** A fetched Google Doc becomes a normal `SourceKind::Markdown` source, deduped by URL.
- **Reuse/New:** extend `Notebook`.
- **Files:** `crates/core/src/notebook/add.rs` (`add_text` `:169-177`, `add_bytes` `:232-268`).
- **Steps:** add `pub fn add_markdown(&mut self, url: &str, title: &str, text: &str) -> Result<Source>`
  that checks `source_with_url(url)` first, then calls `add_bytes(text.as_bytes(), "md",
  SourceKind::Markdown, title, Some(url))`. Keep `add_text` delegating to it with `url: None`.
  Do not compute a new id scheme — 12-hex SHA-256 of bytes is the invariant.
- **Acceptance:** same doc added twice yields the same source/letter; edited doc content creates
  a new source only when the URL is different (existing behavior: content-addressed).
- **Verify:** unit test add twice, assert one source and `already` reporting.
- **Risks:** edited docs at the same URL become duplicates by content; that matches the current
  model (files are content-addressed) — document it.

### SB-024 — Server endpoint `POST /notebooks/{slug}/sources/gdoc`
- **Status:** DONE · **Depends:** SB-021, SB-023
- **Goal:** Add a doc by URL or id, returning `NotebookView`.
- **Reuse/New:** new handler in `crates/server/src/sources.rs`; copy `add_url` structure.
- **Files:** `crates/server/src/sources.rs` (`add_url` `:189-260`), `lib.rs` router `:117-227`.
- **Steps:** `#[derive(Deserialize)] struct NewGDoc { url: Option<String>, id: Option<String> }`;
  resolve id; read settings clone; refresh token; fetch outside `blocking`; then
  `blocking` + `lock_for(slug)` to `Notebook::open` → `add_markdown` → `notebook_view`.
  Use `detached` so a dropped request finishes. Reject when not connected (400).
- **Acceptance:** endpoint requires the bearer token; a missing/invalid doc is 400/404 with
  `{"error": …}`; success returns the full view; per-notebook lock is held while writing.
- **Verify:** endpoint test with a stubbed Drive client; manual live add.
- **Risks:** fetching while holding the lock stalls the notebook — fetch first, lock second.

### SB-025 — UI: connect card + Google Docs tab
- **Status:** DONE · **Depends:** SB-024
- **Goal:** Settings connects Drive; Add Sources lists/searches docs and adds one.
- **Reuse/New:** extend `AddSources.svelte` (currently files/URL/text/bulk) and `api.ts`.
- **Files:** `ui/src/routes/settings/+page.svelte`,
  `ui/src/lib/components/AddSources.svelte`, `ui/src/lib/api.ts`,
  parent wiring in `ui/src/routes/n/[slug]/+page.svelte`.
- **Steps:** settings: "Connect Google Drive" → open returned `url` (desktop: system browser +
  poll settings; web: same tab/popup), show connected account, disconnect. AddSources: new
  tab with a debounced search box (25 results, name + modified), a paste-URL field, per-row
  "Add", spinners, and `already` badges. Reuse the existing error/`busy` pattern.
- **Acceptance:** keyboard reachable, errors inline, dialog closes only on success, no token
  ever sent to the UI.
- **Verify:** `npm --prefix ui run check`; Playwright flow with a stubbed API.
- **Result:** Settings has a Google Drive card (Connect/Reconnect/Disconnect, account and inline
  errors; the sign-in popup is polled and closed once a fresh token appears). Add Sources has a
  debounced Docs search (empty search skips Drive), modified dates, per-row Add with `already`
  badges, and a paste-a-link form. The search endpoint the tab needs (`GET
  /notebooks/{slug}/sources/gdoc?q=`) was added beside the existing add route.
- **Risks:** popup blockers; the token in `#token=` must not leak to Google (it won't — it is a
  fragment on our origin).

### SB-026 — Google Docs tests
- **Status:** DONE · **Depends:** SB-025
- **Goal:** Deterministic coverage without Google credentials.
- **Files:** `crates/core/src/gdocs.rs` tests, `crates/server/src/tests.rs`, `ui/tests/`.
- **Steps:** inject an HTTP base URL / stub transport behind `#[cfg(test)]`; test query
  building, markdown decode, error mapping, duplicate add, endpoint auth, UI flow with a fake
  server. Live OAuth test only under `MADDYLAB_LIVE=1`.
- **Acceptance:** CI green offline.
- **Verify:** `cargo test -p maddylab-core gdocs` · `cargo test -p maddylab-server`
- **Result:** core covers Docs-link/id parsing (including `/u/0/`), query escaping, file-list
  parsing, token parsing and status mapping (401 reconnect, 403/404, 429, other). Server covers
  add-by-link-then-id with one source/`already`, a token-free 404, add auth/not-connected/id
  refusals, and search auth, not-connected, and blank-query 200. Playwright stubs Drive and the
  settings polling: search marks an already-added Doc, per-row Add and paste-a-link work, and the
  Settings card connects/names/disconnects. No live OAuth test ships; CI stays offline.
- **Risks:** OAuth live test needs a real client; keep it out of CI.

---

## Epic E3 — Image search

### SB-030 — Decide what an added image *is* (design gate)
- **Status:** DONE · **Depends:** SB-002 · **Blocks:** SB-031…SB-034
- **Goal:** Pick the storage/edit semantics before writing the backend.
- **Facts:** `SourceKind` has no `Image` (`notebook.rs:39-49`); `check_file` rejects image
  extensions; `web::Page::html()` rejects non-HTML; images today are *figures* attached to a
  source (`notebook.rs:324 save_image`, `sources::source_image`).
- **Options:**
  - **A (recommended, MVP):** download the image through the server, add a
    `SourceKind::Markdown` source whose body is `![alt](…)` + attribution, and store the file
    with `save_image` on that source. Reuses ingest, export, dedupe, and the figure endpoint;
    no schema change. Limitation: the image has little searchable text — put alt text, page
    title and attribution in the Markdown so BM25 has something to index.
  - **B:** new `SourceKind::Image` (+ `check_file`, `doc.rs` extraction, index, UI icon,
    `export`). Cleaner long-term, bigger blast radius, needs notebook.toml compatibility.
  - **C:** image-only "notes" (not sources). Weakest: no citations, no library search.
- **Acceptance:** decision recorded here with the chosen option and a migration note.
- **Decision:** **Option A.** An added image is a normal `SourceKind::Markdown`
  source: the server downloads the bytes, the Markdown body is
  `![alt](…)` followed by the page title and the attribution, and the file
  is stored with `Notebook::save_image` as a figure of that source (served by
  the existing `…/sources/{id}/images/{name}` endpoint). Alt text, title and
  attribution carry the searchable words. No `SourceKind` variant, no
  `notebook.toml` field and no index/export change is added.
- **Migration note:** none needed — existing notebooks and figures load
  unchanged, and a notebook written by this version stays readable by an
  older one (the source is Markdown). Option B can still be adopted later by
  converting these sources; nothing in this shape blocks it.
- **Risks:** picking B late forces a rewrite of SB-031…SB-034.

### SB-031 — Core image search backends
- **Status:** DONE · **Depends:** SB-030
- **Goal:** `search::search_images(settings, query, limit) -> Vec<ImageHit>` behind Settings.
- **Reuse/New:** extend `core/src/search.rs`; reuse `http::client`, `retry`, `merge` pattern.
- **Files:** `crates/core/src/search.rs` (`Backend` `:12-21`, `SearchSettings` `:23-30`,
  `Hit` `:39-44`, `search` `:91+`), `crates/core/src/settings.rs`.
- **Steps:**
  1. `ImageBackend { Google, Bing, SearXng, DuckDuckGo }`, default `DuckDuckGo` (no key, same
     trade-off as text search). `ImageHit { title, page_url, image_url, thumbnail_url, width,
     height, source_domain, license: Option<String> }`.
  2. Google Custom Search (`customsearch.googleapis.com/customsearch/v1?searchType=image&cx=…&key=…`),
     Bing (`api.bing.microsoft.com/v7.0/images/search`), SearXNG (`categories=images`),
     DuckDuckGo (token + `i.js`; expect refusals, surface a clear error).
  3. Settings: `image_backend`, `google_cx`; reuse `settings.key("GOOGLE_CSE_API_KEY")` and
     `("BING_IMAGE_API_KEY")` (the `keys` map is env-var shaped — this is the right reuse).
  4. Never fetch the image here; return URLs. Cap `limit` to 25 and results to 5 MB metadata.
- **Acceptance:** each backend returns normalized hits; missing key gives an actionable error;
  no response body is logged.
- **Verify:** `cargo test -p maddylab-core search::` with a stubbed HTTP layer.
- **Result:** `search::search_images(settings, query, limit)` covers Google CSE, Bing, SearXNG
  and DuckDuckGo (`vqd` token + `i.js`). Every service is read into the same `ImageHit`, with
  missing page/thumbnail addresses and domains filled from what is present; image bytes are
  never fetched. The limit is clamped to 25 and answers are capped at 5 MB before parsing.
  Missing keys, `google_cx` and a SearXNG address each name the setting to change; DuckDuckGo
  refusals say to switch. Settings gained `image_backend` (default DuckDuckGo) and `google_cx`;
  the settings API exposes/updates them and accepts `GOOGLE_CSE_API_KEY`/`BING_IMAGE_API_KEY`.
  Tests stub each service on loopback (including the two DuckDuckGo pages), check the 25-result
  cap and the size refusal, and assert missing-setting messages.
- **Risks:** DuckDuckGo token dance is brittle; SearXNG must have `images` enabled.

### SB-032 — Image download + ingest endpoint
- **Status:** DONE · **Depends:** SB-031, SB-030
- **Goal:** `POST /notebooks/{slug}/images` accepts a chosen URL, validates, downloads and adds.
- **Reuse/New:** new handler; reuse `web::fetch`/`Reach`, `Notebook::save_image`, `add_text`.
- **Files:** `crates/server/src/sources.rs`, `lib.rs` router, `crates/core/src/notebook/add.rs`.
- **Steps:**
  1. `#[derive(Deserialize)] struct NewImage { image_url, page_url, title, alt, license }`.
  2. Download **only** through `web::fetch(url, state.reach)` — `host_allowed` and
     `PAGE_BYTES_MAX` are private (`web.rs:17,201`), and `fetch` is the SSRF/size boundary.
     Add an image-specific size cap (15 MB) in the handler after the fetch.
  3. Sniff magic bytes (JPEG/PNG/WebP/GIF/AVIF); reject SVG (script vector) and anything that
     does not match the declared type.
  4. `blocking` + `lock_for(slug)`: `nb.add_text(title, markdown)` → `nb.save_image(&source,
     image_url, ext, &bytes)` → `notebook_view`. `save_image` names the file by
     `image_file(src, ext)` (hash of the URL, `notebook.rs:324-329,538`), so the same URL is
     stable; identical bodies still dedupe because `add_bytes` hashes the Markdown.
  5. Markdown body: `![alt](…)`, then `Source: page_url`, `License: …`, `Retrieved: <date>`.
- **Acceptance:** image lands under the source's images dir and is served by
  `GET …/sources/{id}/images/{file}`; repeated adds dedupe by content; SVG/private hosts 400.
- **Verify:** endpoint test with a local HTTP fixture (public host allow-list bypassed only in
  tests); assert 15 MB rejection.
- **Result:** `POST /api/notebooks/{slug}/images` takes `{ image_url, page_url, title, alt,
  license }`, downloads only through `web::fetch` (the SSRF/size boundary), refuses anything
  over 15 MB with 413, rejects SVG and non-picture bodies, and rejects a declared `image/*`
  type that disagrees with the sniffed bytes. JPEG/PNG/GIF/WebP/AVIF are recognized; AVIF
  sniffing, `IMAGE_EXTENSIONS` and `source_image` were extended together so saved AVIF is
  served. The body is `![alt](image_url)` plus `Source:`, `License:` and `Retrieved:` lines;
  the source is added under the picture URL (`Notebook::add_markdown`), so a second add
  returns `already` without downloading even when the date or license changed. The picture is
  written by `save_image` under the URL's hash. `doc::markdown` now turns inline images
  outside fenced code into figures and `Notebook::extract` keeps saved Markdown figures, so
  the index and passage views show the picture where it stood. Tests cover add + serve,
  dedupe, SVG/type mismatch, private-host refusal under `Reach::Public`, the 15 MB cap and
  the date helper; cloud core/server tests are 154/46, local 158/43, fmt and clippy clean on
  both graphs.
- **Risks:** hotlink-only hosts return 403; dead links. Return a per-image error, not a batch
  abort.

### SB-033 — UI image picker
- **Status:** DONE · **Depends:** SB-032
- **Goal:** A "Images" tab in Add Sources: search, grid, multi-select, add.
- **Files:** `ui/src/lib/components/AddSources.svelte`, `ui/src/lib/api.ts`.
- **Steps:** debounced search (500 ms), responsive grid with `loading="lazy"` thumbnails,
  checkbox selection, "Add N images", per-item progress/errors, attribution line under each
  thumbnail, license filter when the backend provides it. Reuse the existing `busy`/error
  pattern and dialog close-on-success rule.
- **Acceptance:** keyboard + screen-reader reachable; no layout shift while thumbnails load
  (fixed aspect boxes); adding closes only after every selected image resolves.
- **Verify:** `npm --prefix ui run check`; Playwright with a stubbed image API.
- **Result:** Added authenticated `GET …/images/search?q=&license=` using the existing image backends, returning notebook duplicate markers and filtering on the raw license value. The Add Sources dialog now has a debounced (500 ms) image search, responsive fixed-aspect lazy thumbnail grid, keyboard-accessible checkboxes, attribution, service-provided license filter, and sequential adds with per-item progress/errors; it closes only when all selected adds resolve successfully. Added a server auth/empty-query test and a Playwright flow covering debounce, license filtering, lazy loading, attribution, selection, and waiting for all adds. `cargo check --workspace`, UI check/build and the focused Playwright flow pass.
- **Risks:** third-party thumbnails load directly from their providers and expose the user's IP; proxying them would add another fetch path and is not part of this ticket.

### SB-034 — Attribution and licensing in exports
- **Status:** DONE · **Depends:** SB-032 · **Priority:** medium
- **Goal:** Every added image carries source + license into notes, chats and BibTeX.
- **Files:** `crates/core/src/export.rs` (`chat_markdown` `:20`, `bibtex` `:129`),
  `ui/src/lib/components/Turn.svelte`/`CitedText.svelte` if rendering changes.
- **Steps:** keep attribution inside the Markdown body (no schema change under option A); for
  option B add `attribution`/`license` to `Source` with `#[serde(default)]`. Include the
  attribution in the exported Markdown/BibTeX entry.
- **Acceptance:** exported answer contains the image's source URL and license.
- **Verify:** unit test on `export::chat_markdown` with an image source.
- **Risks:** license fields differ per backend; store the raw string, do not normalize.

---

## Epic E4 — Email delivery

### SB-040 — Email module
- **Status:** DONE · **Depends:** SB-002
- **Goal:** Send a multipart (plain + HTML) email through SMTP with clear errors.
- **Reuse/New:** new `crates/core/src/email.rs`; reuse `Error::Http`/`Error::Invalid`.
- **Files:** `crates/core/Cargo.toml` (`lettre = { version = "0.11", default-features = false,
  features = ["smtp-transport", "builder", "rustls-tls", "hostname"] }`),
  `crates/core/src/email.rs`, `crates/core/src/lib.rs`.
- **Steps:** `EmailConfig { host, port, security: StartTls|ImplicitTls|None, username,
  password, from, reply_to }`; `send(config, to, subject, text, html)`. Enforce a 2 MB body
  cap; reject CR/LF in `to`/`subject` (header injection); map `lettre::transport::smtp::Error`
  to `Error::Http` without echoing credentials. Support `None` TLS only when host is loopback
  (MailHog/dev), otherwise require TLS.
- **Acceptance:** sends to a local MailHog/SMTP sink; bad credentials produce a clean message;
  no password in the error text.
- **Verify:** unit tests for header validation; integration test against a local SMTP sink,
  skipped when absent.
- **Risks:** `lettre` async needs the `tokio1` feature; port 465 vs 587 confusion.

### SB-041 — Settings for email
- **Status:** DONE · **Depends:** SB-040
- **Goal:** Configure + test SMTP from Settings without leaking the password.
- **Reuse/New:** follow `SettingsView`/`SettingsUpdate` (`server/settings.rs:28-119`).
- **Files:** `core/src/settings.rs`, `server/settings.rs`, `ui/src/routes/settings/+page.svelte`,
  `ui/src/lib/api.ts`.
- **Steps:** `Settings.email: Option<EmailConfig>` with `skip_serializing_if`; the view exposes
  `has_password`/configured fields only (never `password`); `POST /api/settings/email/test`
  sends a fixed test message; `POST` update with an empty password keeps the stored one.
- **Acceptance:** GET never contains the password; test endpoint is token-protected and
  rate-limited to one per 10 s; disconnect clears the block.
- **Verify:** endpoint tests + manual MailHog.
- **Risks:** users paste app passwords with spaces — trim before use.

### SB-042 — HTML and plain renderers
- **Status:** DONE · **Depends:** SB-040
- **Goal:** Render an answer/chat for email without new template engines.
- **Reuse/New:** extend `export.rs` next to `chat_markdown` (`:20`).
- **Files:** `crates/core/src/export.rs`, `crates/core/Cargo.toml` (add `comrak` or hand-rolled
  Markdown→HTML; prefer `comrak` with `unsafe_` off).
- **Steps:** `chat_html(nb, turns)` and `chat_plain(nb, turns)`: escape text, render citations
  as footnote links (`[1]` → `<sup>[1]</sup>` + reference list) mirroring `chat_markdown`.
  Inline images only when they are local; remote images are blocked by most clients — keep the
  URL as a link.
- **Acceptance:** same content in three formats; HTML escaped (no raw model output); quotes
  preserved.
- **Verify:** golden-file tests for one chat with citations and an image source.
- **Risks:** citation markup drift between Markdown and HTML; share one citation iterator.

### SB-043 - Delivery endpoint
- **Status:** DONE · **Depends:** SB-041, SB-042
- **Goal:** `POST /notebooks/{slug}/chats/{id}/email` sends a saved conversation.
- **Files:** `crates/server/src/chats.rs`, `lib.rs` router, `ui/src/lib/api.ts`.
- **Steps:** `{ to, format: Markdown|Html|Plain }`; open notebook, read chat, render, send
  outside the notebook lock (rendering is read-only); require configured email; cap recipients
  at 5; return `{ sent: true }` or `ApiError`. Add the same for notes if cheap.
- **Acceptance:** token required; 400 with "Configure email in Settings" when absent; no SSE.
- **Verify:** endpoint test with a local sink; manual send.
- **Risks:** long answers exceed the body cap — truncate with a link to the chat export.

### SB-044 — Scheduled digests
- **Status:** DONE · **Depends:** SB-043
- **Goal:** Daily/weekly email of new chats/notes per notebook.
- **Result:** Settings gained an opt-in `digest: { to, cadence }` (`daily` 86 400 s
  or `weekly` 604 800 s, measured from the last send). Saving validates the
  recipients with the chat-email rules and requires an SMTP server; clearing
  the address or the email config turns it off. A tick every hour in the server
  and the desktop app renders one email for all notebooks from
  `digest.json` beside `settings.toml`, which holds only mailboxes and
  per-notebook watermarks. The first tick baselines each notebook and sends
  nothing; new notebooks are baselined too. Watermarks advance only after every
  send succeeds, so a crash can repeat at most one digest. Deleted items are
  skipped, and each entry links back to its chat or note. The UI has a Digest
  card; there is no new route.

Tests: `a_digest_is_due_one_cadence_after_the_last_send`,
`the_digest_names_only_new_chats_and_notes_with_relative_links`,
`state_round_trips_and_a_missing_file_is_empty`,
`digest_settings_need_a_server_and_valid_recipients`,
`a_digest_lists_new_chats_and_notes_once_a_cadence_has_passed`,
`a_deleted_note_is_not_in_the_digest`, and the Playwright digest flow.

### SB-045 - Email UI
- **Status:** DONE · **Depends:** SB-043
- **Files:** `ui/src/lib/components/Turn.svelte` or the chat export menu,
  `ui/src/routes/settings/+page.svelte`, `ui/src/lib/api.ts`.
- **Steps:** "Send by email" action on a saved chat → dialog with recipient + format; settings
  form with a Test button and `has_password` placeholder semantics.
- **Acceptance:** errors inline; button disabled while sending; success clears the recipient.
- **Verify:** `npm --prefix ui run check` + Playwright stub.

---

## Epic E5 — Mobile / API surface

Baseline: a Tauri desktop app and an Android `cdylib` already exist (`crates/desktop`), and
REST+SSE already works on any device. This epic is **additive**; it must not change what the
existing UI consumes.

### SB-050 — Versioned API with a compatibility alias
- **Status:** DONE · **Depends:** SB-001
- **Goal:** `/api/v1/*` exists while `/api/*` keeps working unchanged.
- **Reuse/New:** restructure `router()` only.
- **Files:** `crates/server/src/lib.rs` (`router` `:99-237`, nest `:228`), `crates/server/src/tests.rs`.
- **Steps:** build the existing `api` router as `v1` under `/api/v1`; keep the old nest as an
  alias (`Router::new().nest("/api/v1", v1.clone()).nest("/api", v1)`); ensure the
  `require_token` layer and `DefaultBodyLimit` are applied once per nest, not twice.
  `POST /login` stays at `/api/login` for cookie compatibility.
- **Acceptance:** every current UI call still works; `/api/v1/notebooks` returns identical JSON;
  `/api/v1/login` is not required.
- **Verify:** snapshot test comparing `/api` and `/api/v1` responses; Playwright flows.
- **Risks:** axum nesting + `route_layer` duplication; test both mounts for auth.

### SB-051 — Lightweight summary / recent endpoints
- **Status:** DONE · **Depends:** SB-050
- **Goal:** Mobile clients fetch a small payload without the full notebook view.
- **Fact:** `NotebookView.sources` is already compact (`SourceView` carries no text,
  `notebooks.rs:118-132`) and full text is only in `…/file`. So do **not** invent a fake
  `compact` flag; add the missing views.
- **Files:** `crates/server/src/notebooks.rs`, `lib.rs` router.
- **Steps:** `GET /notebooks/{slug}/summary` → `{ slug, title, source_count, chat_count,
  note_count, updated_at }`; `GET /notebooks/{slug}/recent` → last 5 chats + last 3 notes.
  Counts come from the open notebook + index metadata, not by loading passages.
- **Acceptance:** summary is O(sources), no index sync required beyond counts; recent is bounded.
- **Verify:** endpoint tests assert shape + bound; measure payload size in a test.
- **Risks:** index counts may be stale until sync — document or sync before counting.

### SB-052 — Incremental sync
- **Status:** DONE · **Depends:** SB-051 · **Priority:** medium
- **Goal:** `GET /notebooks/{slug}/sync?since=<unix>` returns changed sources/chats/notes/studio
  and deletions since a watermark.
- **Files:** `crates/server/src/notebooks.rs`, `chats.rs`, `notes.rs`, `studio.rs`,
  `crates/core/src/notebook.rs` (timestamps), `lib.rs` router.
- **Steps:** prefer existing file mtimes (`modified()` already exists in `lib.rs:425-431`) for
  sources and chats instead of a new schema where possible; for deletions add a small
  append-only `changes.jsonl` or `.trash` manifest, since deletion is currently destructive
  (`notebooks::delete_notebook` moves to `.trash`; source/chat/note deletion removes).
  Response: `{ since, now, changed: {...}, deleted: [{kind,id}] }`. Watermark = the largest
  mtime returned, so a crash cannot skip changes.
- **Acceptance:** two consecutive syncs with no edits return empty; a delete appears once; a
  clock skew does not drop items (use >= on the watermark).
- **Verify:** unit test with temp notebooks + fabricated mtimes.
- **Risks:** mtime granularity on Windows (2 s) — use nanosecond `modified()` or add `updated_at`
  fields with `#[serde(default)]` and bump on write.

### SB-053 — Quick ask (non-streaming)
- **Status:** DONE · **Depends:** SB-050
- **Goal:** `POST /notebooks/{slug}/quick-ask` returns one JSON answer for simple clients.
- **Reuse/New:** reuse `prepare` (`lib.rs:450-483`) and the streaming internals in `chats.rs`.
- **Files:** `crates/server/src/chats.rs`, `lib.rs` router.
- **Steps:** call `prepare`, then run the same model call with streaming collected into a
  `String` + citations; return `{ chat_id, question, passages, answer, citations }` (the shape
  of the SSE `done` turn). Add a 60 s server-side timeout and a body size cap. Do not create a
  second prompt path — if `ask::` exposes only streaming, collect its stream.
- **Acceptance:** the response equals the concatenation of the SSE events for the same question;
  timeout returns 504 with the partial answer discarded.
- **Verify:** endpoint test with the stand-in model server; compare against the SSE path.
- **Risks:** duplicating prompt logic is the failure mode — extract a shared function.

### SB-054 — Notebook import
- **Status:** DONE · **Depends:** SB-050
- **Goal:** `POST /notebooks/import` (multipart ZIP) restores an exported notebook.
- **Reuse/New:** reuse `export::notebook_zip` (`export.rs:214`) as the format definition.
- **Files:** `crates/server/src/notebooks.rs`, `crates/core/src/export.rs`,
  `crates/core/src/notebook.rs` (open_or_create `:267`), `lib.rs` router.
- **Steps:** unpack to a temp dir; reject entries with `..`, absolute paths, symlinks, or a
  total uncompressed size over the upload limit (zip-slip / zip-bomb); require
  `notebook.toml`; validate the slug; choose a free slug (`name`, `name-2`, …); move into the
  library atomically; rebuild the index on first open (already happens through
  `Index::open_synced`); never overwrite an existing notebook.
- **Acceptance:** round-trip export→import on a second library preserves sources, chats, notes,
  letters; a malicious zip is rejected with 400 and leaves no files.
- **Verify:** unit test with a crafted zip + a path-traversal entry.
- **Risks:** model/index version drift — `Index::open_synced` must handle an older index, or
  the import deletes and rebuilds it.

### SB-055 — OpenAPI document
- **Status:** DONE · **Depends:** SB-050 · **Priority:** medium
- **Goal:** `GET /api/v1/openapi.json` + a docs page mobile developers can use.
- **Reuse/New:** new `crates/server/src/openapi.rs`. Prefer a **hand-written** `serde_json`
  document over annotating 50 handlers with `utoipa` (annotations touch every file and drift).
- **Files:** new `openapi.rs`, `lib.rs`, `docs/` page.
- **Steps:** document auth (bearer + session cookie), error shape `{error}`, SSE event names,
  and the stable ticket-owned endpoints; mark the rest as "internal". Serve it without the
  token only if it contains no secrets (it does not).
- **Acceptance:** document validates against OpenAPI 3.1; the SSE and quick-ask shapes match
  the code (test by parsing the handlers' serialized fixtures).
- **Verify:** `cargo test -p maddylab-server openapi`; open in a validator.
- **Risks:** doc drift — generate the endpoints list in a test from the router where possible.

### SB-056 — Offline/PWA reading
- **Status:** DONE · **Depends:** SB-051, SB-054
- **Goal:** Cache the app shell and recent notebook reads.
- **Files:** `ui/src/service-worker/index.ts` (with its `tsconfig.json`),
  `ui/src/lib/api.ts`, `ui/tests/flows.spec.ts`.
- **Steps:** `$app/manifest` lists the built assets; the worker precaches them and
  the `200.html` shell under a name stamped from those paths, and drops older
  caches on activate. Notebook reads are network-first with a cache fallback
  (an explicit allowlist); settings, search, exports, files, images, streams and
  every write stay online. A request carrying an `Authorization` header is never
  cached. The token still arrives in `#token=`; `api.ts` trades it for the server
  cookie on the first request, so the reads that back browsing arrive with a
  cookie and can be replayed offline. A failed trade falls back to the bearer
  header, which the cache refuses.
- **Result:** the app shell loads from the worker offline, and a notebook whose
  reads were cached keeps its sources, conversation and checked answer with no
  network. `npm run check`, `npm run build` (writes `build/service-worker.js`)
  and all 15 keyless flows pass, including the new offline flow. That flow also
  asserts the cache holds reads and no request with `Authorization`.
- **Risks:** stale answers are bounded by network-first; cached reads are
  replaced on every online visit. The cookie-trade fallback is covered by the
  existing server cookie tests.

### SB-057 — Desktop/Android parity check
- **Status:** DONE · **Depends:** SB-050
- **Goal:** Confirm the existing shells still work after versioning and new routes.
- **Files:** `crates/desktop/src/**`, `crates/desktop/tauri.conf.json`,
  `crates/desktop/tauri.android.conf.json`, `scripts/android.sh`.
- **Steps:** run the Tauri dev build; verify the server start, token injection, storage paths
  (`use_models_dir`), and deep-link/back behavior; run `scripts/android.sh` on a Linux host or
  defer with a recorded reason.
- **Acceptance:** desktop app opens a notebook and answers a question through the new routes.
- **Verify:** `npm --prefix ui run dev` + Tauri dev; manual Android build in CI.
- **Risks:** no local Rust/Android toolchain — this is verification debt, not code.

### SB-058 — Push notifications
- **Status:** DONE · **Depends:** SB-052
- **Goal:** Notify a phone when a long job finishes or a digest is ready.
- **Result:** local-first, not Web Push. `notify.rs` keeps the last 32 notices in memory and
  `GET /api/v1/notifications?after=<id>` serves them behind the token; `boot` changes with the
  process so a client can tell a restart's ids apart. `AppState::tracked` publishes on labelled
  work finishing or failing, and the digest loop publishes on `Outcome::Sent`. The desktop host
  sets a sink that requests `UserAttentionType::Informational` on the main window; the web UI
  polls every 5s, shows dismissible corner notices, remembers the last seen id in
  `localStorage`, and uses the browser `Notification` API when allowed (the settings page has
  the permission button).
- **Not done:** further-reaching Web Push. VAPID keys, HTTPS, subscription storage and a third-
  party push service conflict with the local-first design, and the Tauri Android shell would
  need a push plugin. Reopen only for a hosted deployment with a concrete need.

---

## Epic E6 — Hardening and cross-cutting

### SB-060 — Security review of every new surface
- **Status:** DONE · **Depends:** E2, E3, E4 · **Blocks:** release
- **Goal:** No new trust-boundary holes.
- **Checklist:**
  - **Outbound fetches:** user-supplied URLs go only through `web::fetch` with `state.reach`
    (`web.rs:101-156`; `host_allowed` is private, so never re-implement the check); a raw
    `reqwest` call for a user-supplied URL is a bug. Google/Drive and SMTP hosts are fixed and
    fine. Image thumbnails: proxy or document the IP leak (SB-033).
  - **Secrets:** OAuth refresh token, SMTP password, API keys never in `SettingsView`, logs,
    error strings, or the OpenAPI doc. `settings.toml` stays 0600 (`settings.rs:161-174`).
  - **OAuth:** `state` + PKCE, single-use, 10-minute TTL; the callback is the only unauthenticated
    GET and must not reveal tokens in the URL fragment/history.
  - **Email:** CR/LF rejection in headers, recipient cap, body cap, no HTML from untrusted
    strings without escaping.
  - **Import:** zip-slip/bomb limits, no overwrite, no symlinks.
  - **New routes:** all behind `require_token`; verify with a 401 test per route.
  - **Cookies:** keep `Path=/api; HttpOnly; SameSite=Strict` and `Secure` behind
    `x-forwarded-proto: https` (`lib.rs:314-323`).
- **Acceptance:** a written checklist with a test per item; `cargo deny` still clean.
- **Verify:** `cargo test --workspace`; `cargo deny check`.
- **Risks:** the token is a password for remote deployments; do not add a route that leaks it.

### SB-061 — Data compatibility
- **Status:** DONE · **Depends:** every schema-touching ticket
- **Goal:** Old `notebook.toml`, `settings.toml`, indexes, and study sets keep loading.
- **Files:** `crates/core/src/notebook.rs`, `settings.rs`, `study.rs`, `index.rs`.
- **Steps:** every new field gets `#[serde(default)]`; unknown fields are ignored by default —
  add a test that loads a fixture written by 0.2.1; index schema changes bump a version and
  rebuild rather than migrate in place; `SourceKind` stays exhaustive for old values.
- **Acceptance:** a copied 0.2.1 library opens, answers, and exports after every epic.
- **Verify:** `cargo test -p maddylab-core fixture` with a checked-in 0.2.1 library.
- **Risks:** renaming `SourceKind`/settings keys breaks old data — don't.

### SB-062 — Test strategy and CI
- **Status:** DONE · **Depends:** SB-002, SB-003
- **Goal:** Offline tests for everything, live tests opt-in.
- **Files:** `.github/workflows/ci.yml`, `crates/server/src/tests.rs`, `crates/core/tests/`,
  `ui/tests/`, `ui/playwright*.config.ts`.
- **Steps:** keep upstream's fmt/clippy/test/deny and UI check; add jobs for
  `--no-default-features` (cloud) and Windows (optional, allowed to fail); add endpoint tests
  for each new route; gate live Google/SMTP/search tests behind `MADDYLAB_LIVE=1`.
- **Acceptance:** green CI without secrets; a documented list of live tests.
- **Verify:** run the same commands locally.
- **Risks:** Windows job instability — mark `continue-on-error` until stable.
- **Result:** CI is now three Rust jobs: `cloud` (clippy/test/build with
  `--no-default-features` plus the keyless Playwright flows), `on-device`
  (`local-models` clippy/test in its own job so a failure cannot mask the cloud
  result), and `windows` (`windows-2022`, native core/server/CLI check and test,
  PDFium downloaded by hand, `continue-on-error` until it has been green).
  `crates/core` gained `live_tests()`, the one place that reads
  `MADDYLAB_LIVE=1` (the older `STUDYBOT_LIVE=1` still works) and every live
  unit test now calls it; `live.yml` sets `MADDYLAB_LIVE` and points at
  `docs/LIVE_TESTS.md`, which lists what needs the flag and what stays stubbed.
  The 401 sweep, error-shape, fixture, SMTP-sink and Playwright coverage
  already added by earlier tickets was verified as complete, so no endpoint
  test was missing.


### SB-063 — Background-job observability
- **Status:** DONE · **Depends:** E2, E4
- **Goal:** New async work reports progress and failures like the existing jobs.
- **Files:** `crates/server/src/lib.rs` (`jobs` `:76-83`), `speech.rs` (`Progress`),
  new job sites.
- **Steps:** reuse `claim_job`/`report`/`finish_job`; include a human-readable failure in the
  notebook view; never include tokens/paths; expire finished jobs.
- **Acceptance:** a failed Drive fetch or email send is visible, not a silent no-op.
- **Verify:** unit test the job map transitions.
- **Risks:** unbounded `jobs` growth for long-lived servers.
- **Result:** `Progress` and the scheduled work under way moved out of `speech.rs` into
  `jobs.rs`, which now owns a `Jobs` map keyed by `"{slug}/..."` and the four
  `AppState` helpers. Entries carry when they last changed, and `Jobs::prune`
  drops a `Failed` entry ten minutes after it stopped, so a long-lived server no
  longer keeps every old failure; a retry can claim the key again once it has
  expired. Work with no meta line of its own (fetching a Google Doc, sending a
  conversation by email) is recorded through `AppState::tracked`, which labels
  the job with words, turns the handler's error into a `Failed` entry, and
  leaves nothing behind on success. `NotebookView.failures` lists a notebook's
  labelled failures (empty is omitted from JSON), and the notebook page renders
  each as an alert line. The error string is the one the request already
  returned, so no token or local path reaches the view. Tests cover claim →
  report → finish, labelled failures listed only for their notebook and only
  until they expire, source failures staying off the list, and re-claiming an
  expired key; the Drive 404 test now also reads the failure back from
  `notebook_view`, and the SMTP test asserts a refused send leaves one.

### SB-064 — Documentation
- **Status:** DONE · **Depends:** all
- **Goal:** `BUILD.md` (Windows/WSL), `README.md` (cloud mode, Google, email, images, API),
  `ARCHITECTURE.md` (new modules), and this file updated.
- **Acceptance:** a new developer can build and run from the docs alone.
- **Risks:** docs drift; put commands in CI so they are executable.
- **Result:** `README.md` now opens with what the default cloud build does and
  which feature notes differ in `local-models`, and it covers Google Docs,
  image search/add, email, background-job failures, the `/api/v1` prefix and
  `docs/API.md`. It says the published upstream builds and
  `ghcr.io/jolovicdev/bowerbird` image do not carry fork changes, so a reader
  builds from source. `BUILD.md` gains a WSL2/Ubuntu section and a corrected
  host table, states that the opt-in live tests need `MADDYLAB_LIVE=1`, and
  records the current gate results (250 tests in each graph; 13 keyless
  Playwright flows). `ARCHITECTURE.md` describes `server::jobs` and failure
  expiry, `/api` + `/api/v1`, `settings.rs`, and the Drive (`gdocs`/`google`),
  image and email (`core::email`) paths. `STATUS.md` was refreshed to match.
  Commands in the docs are the ones CI and the gates already run, so drift
  breaks CI rather than the docs.

### SB-065 — OS keychain for secrets (optional)
- **Status:** DONE · **Depends:** SB-060
- **Goal:** Move API keys / SMTP / OAuth secrets out of plaintext TOML.
- **Notes:** `keyring` crate; keep TOML fallback for headless hosts; migrate on first load.
  Not required for a single-user local app; required before any hosted deployment.
- **Result:** `core::secrets::Secrets` wraps the platform keychain behind `Os`,
  an in-memory store for tests, and `none` for a host without one. Provider
  keys, the SMTP password, the Google client secret and both OAuth tokens are
  covered; the checked-in tests use the in-memory store, so they never touch
  real credentials. `Settings::load_with`/`save_with` take the store: a
  plaintext 0.2.1 file migrates on first load, a keychain-backed file keeps
  empty markers (`DEEPSEEK_API_KEY = ""`) so the values load back, and a
  failed keychain write leaves the secret in the TOML fallback. Disconnecting
  Google or removing a key deletes its keychain entry, so a token can't return
  on the next load. The server and desktop app use the OS store; `load_from`/
  `save_to` remain the plaintext pair for tests and the 0.2.1 fixture.

### SB-066 — Rate limiting
- **Status:** DONE
- **Goal:** Protect a remotely exposed server from abuse.
- **Result:** `crates/server/src/throttle.rs` adds a token bucket per route
  class. Drive search/export allows 30 in a burst and 2/s; image search and
  download 20 and 1/s; sending a chat by email 5 and 0.2/s; quick ask 5 and
  0.5/s. A trip answers `429` with `Retry-After` and the usual error shape.
  The allowance is per server, which is per token; every reader behind a
  reverse proxy shares it. Always on, because a loopback listener can still be
  proxied. Bulk source uploads are not limited. Tests cover the bucket, the
  independent classes, and the 429 before/after token check.

### SB-067 — NVIDIA NIM as a first-class provider
- **Status:** DONE
- **Goal:** Let a reader add NVIDIA's free API key in Settings and use its models.
- **Result:** genai 0.7.5 has no NVIDIA adapter, so `ask/client.rs` gains a
  small `Compat` table: NVIDIA speaks OpenAI's protocol at
  `https://integrate.api.nvidia.com/v1/`, saves its key as `NVIDIA_API_KEY`,
  and keeps `nvidia::` in front of its model names. The model mapper rewrites
  `nvidia::x`/`nvidia:x` to that adapter and namespace (a bare `nvidia::x`
  would otherwise fall back to Ollama), the auth resolver takes the NVIDIA key,
  and the endpoint resolver sets the address; the OpenAI adapter sends only
  the bare model name, so the namespace is safe to keep. `settings::providers`
  adds the key row, and **Browse models** lists NVIDIA with its key, prefixing
  every name so a pick routes back. Tests cover routes, key, endpoint, listed
  prefix and the Settings key row; README documents it.

---

## 2. Execution plan

### 2.1 Milestones

| Milestone | Tickets | Outcome |
|---|---|---|
| **M0 — It builds** | SB-001…SB-005 | MaddyLab tree compiles, UI serves, tests run; no feature change |
| **M1 — Cloud-only** | SB-010…SB-015 | No ONNX/OCR/Whisper/TTS; keyword search + all LLM features; error messages for removed ingest |
| **M2 — Google Docs** | SB-020…SB-026 | Connect Drive, search/export docs, add as Markdown sources |
| **M3 — Email** | SB-040…SB-045 | SMTP config + test, send a chat as Markdown/HTML/plain |
| **M4 — Images** | SB-030…SB-034 | Image search + picker + attribution |
| **M5 — Mobile API** | SB-050…SB-057 | `/api/v1`, summary/recent, sync, quick-ask, import, OpenAPI, offline reading |
| **M6 — Harden** | SB-060…SB-067 | Security checklist, compatibility proof, docs, keychain, rate limits, NVIDIA |
| **Closed** | SB-058 | Delivered local-first: in-app feed + desktop attention |

### 2.2 Critical path

```
SB-001 → SB-002 → SB-003 → SB-010 → SB-011/012/013 → SB-015 → SB-020/021/022/023 → SB-024/025 → SB-026
```

First shippable slice = **M0 + M1 + M2**: a branded, buildable, cloud-only MaddyLab that ingests
Google Docs and answers with citations, with no local model downloads. Email and images follow
because they are independent; mobile is polish on an app that already runs on a phone.

### 2.3 Parallel tracks (after M0)

- Track A (server/core): Google Docs → email.
- Track B (UI): settings rework (Google + email) can start once SB-020/SB-041 land.
- Track C (quality): SB-062 CI, SB-061 compatibility fixture, SB-060 checklist run continuously.
- Track D (mobile): SB-050 is independent of A/B and can land early; it touches only the router.

### 2.4 Sequencing rules

1. Never land a new endpoint without its 401 test and `notebook_view` shape check.
2. Never land a schema field without `#[serde(default)]` + a 0.2.1 fixture test (SB-061).
3. Google/email/image fetches must not hold the per-notebook lock while awaiting network.
4. Feature-flag deletions (E1) land **before** new features so the baseline is small.
5. Do the branding rename last (SB-004) — it touches every file and obscures review.

---

## 3. Open decisions (need an answer before the ticket can finish)

| # | Decision | Options | Default if unanswered |
|---|---|---|---|
| D1 | Product naming | Keep crate names, rename only UI/desktop (recommended) · rename all crates now | Keep crates, brand the UI |
| D2 | Local models | Cloud-only forever · keep behind a feature (recommended) · keep on by default | Keep behind `local-models`, off by default |
| D3 | Image storage | Markdown wrapper (A, recommended) · new `SourceKind::Image` (B) | Option A |
| D4 | Image search backend | SearXNG (self-hosted, no key) · Google CSE · Bing · DuckDuckGo | SearXNG + DuckDuckGo fallback |
| D5 | Email transport | User SMTP · transactional API (Resend/Postmark) · both | User SMTP via `lettre` |
| D6 | Deployment | Local desktop/server only · hosted multi-user | Local only (no rate limits/keychain in M6) |
| D7 | Google OAuth client | User supplies their own client id/secret · ship a MaddyLab client | User supplies; document the consent-screen steps |
| D8 | PDF engine | Keep PDFium (recommended) · evaluate `pdf-extract` | Keep PDFium |
| D9 | Android | In scope for M5 · defer | Defer; desktop binary is the deliverable |

---

## 4. Risk register

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Windows native build fails (upstream CI is Linux) | Medium | Blocks M0 | WSL2 Ubuntu 24.04 fallback; SB-002 records the supported host |
| `ort`/`oar-ocr` build time and download | High | Slow first build | E1 removes them; build cloud profile first |
| PDFium DLL missing at runtime | High | PDFs unreadable | SB-002 step 4; clear startup error, not a crash |
| Google OAuth consent-screen friction | High | Users can't connect | SB-021 docs + "test users" instructions; paste-from-Drive fallback |
| Drive export rejects a doc | Medium | Single doc fails | Fall back to `text/plain`; surface the Google error verbatim |
| Image licensing/attribution | Medium | Legal | SB-034; store raw license, show source link |
| Email deliverability (SPF/DKIM) | Medium | Mail lands in spam | Document that the user's SMTP handles auth; no built-in sending domain |
| Sync mtime granularity on Windows | Medium | Missed changes | `updated_at` fields + `>=` watermark (SB-052) |
| Import zip-slip | Low | RCE/data loss | SB-054 validation + tests |
| Secret leakage in logs/errors | Medium | Account takeover | SB-060 checklist; redact in `ApiError` mapping |
| Scope creep into a hosted multi-user product | High | Never ships | D6 = local only; defer SB-065/066 |

---

## 5. Ticket index

| ID | Title | Epic | Status |
|---|---|---|---|
| SB-001 | Import MaddyLab, preserve provenance | E0 | DONE |
| SB-002 | Provision Windows build environment | E0 | DONE |
| SB-003 | UI build + smoke test | E0 | DONE |
| SB-004 | Branding/storage rename | E0 | DONE |
| SB-005 | CI seed (fmt/clippy/test/UI) | E0 | DONE |
| SB-010 | Feature-gate local model engines | E1 | DONE |
| SB-011 | Disable embedding, keep hybrid retrieval | E1 | DONE |
| SB-012 | Disable OCR, clear scanned-PDF errors | E1 | DONE |
| SB-013 | Disable transcription/TTS/audio studio | E1 | DONE |
| SB-014 | Trim dependencies, document cloud build | E1 | DONE |
| SB-015 | Cloud-only regression suite | E1 | DONE |
| SB-020 | Settings schema for Google OAuth | E2 | DONE |
| SB-021 | OAuth loopback flow (PKCE) | E2 | DONE |
| SB-022 | Core Drive client | E2 | DONE |
| SB-023 | Ingest Markdown with URL identity | E2 | DONE |
| SB-024 | `POST …/sources/gdoc` endpoint | E2 | DONE |
| SB-025 | UI connect card + Google Docs tab | E2 | DONE |
| SB-026 | Google Docs tests | E2 | DONE |
| SB-030 | Decide image storage semantics | E3 | DONE |
| SB-031 | Core image search backends | E3 | DONE |
| SB-032 | Image download + ingest endpoint | E3 | DONE |
| SB-033 | UI image picker | E3 | DONE |
| SB-034 | Attribution in exports | E3 | DONE |
| SB-040 | Email module (`lettre`) | E4 | DONE |
| SB-041 | Settings for email | E4 | DONE |
| SB-042 | HTML/plain renderers | E4 | DONE |
| SB-043 | Chat email delivery endpoint | E4 | DONE |
| SB-044 | Scheduled digests | E4 | DONE |
| SB-045 | Email UI | E4 | DONE |
| SB-050 | Versioned API + alias | E5 | DONE |
| SB-051 | Summary/recent endpoints | E5 | DONE |
| SB-052 | Incremental sync | E5 | DONE |
| SB-053 | Quick ask (non-SSE) | E5 | DONE |
| SB-054 | Notebook import | E5 | DONE |
| SB-055 | OpenAPI document | E5 | DONE |
| SB-056 | PWA/offline reading | E5 | DONE |
| SB-057 | Desktop/Android parity check | E5 | DONE |
| SB-058 | Notifications | E5 | DONE |
| SB-060 | Security review of new surfaces | E6 | DONE |
| SB-061 | Data compatibility | E6 | DONE |
| SB-062 | Test strategy and CI | E6 | DONE |
| SB-063 | Background-job observability | E6 | DONE |
| SB-064 | Documentation | E6 | DONE |
| SB-065 | OS keychain for secrets | E6 | DONE |
| SB-066 | Rate limiting | E6 | DONE |
| SB-067 | NVIDIA NIM provider | E6 | DONE |

---

## 6. Definition of done (applies to every ticket)

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test -p <touched crate> --locked` (plus `--no-default-features` for E1+)
- `npm --prefix ui run check` and `npm --prefix ui run build` when UI changed
- New route: 401 without a token, `{"error": …}` shape on failure, no panic on bad input
- No secret in any response, log line, or error string
- 0.2.1 `notebook.toml` / `settings.toml` fixture still loads and exports (SB-061)
- Update this file's status column and the milestone table





