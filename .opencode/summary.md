# MaddyLab — Work Summary

Current: **all planned tickets are done; the MaddyLab rename landed (`maddylab`
crates/binaries, `MADDYLAB_*` env/folders with `STUDYBOT_*` fallbacks, the earlier
`studybot` keychain service still read, `maddylab_session` cookie: one re-login).** Completed:
SB-001–003, 004, 005, 010–015, 020–026, 030–034, 040–045, 050–067; SB-058 is local-first. The `Default` answer style writes structured Markdown study guides (`###` sections, bold subheadings, one bullet per subtopic, ASCII diagrams, 16-mark depth): the prompt grounds each point in the sources, asks for 3–4 sentences per point, keeps quotes to 3–5 words and at most one citation per bullet, and limits tables to 2–3 columns with citations outside cells. Answers read as plain text (no inline superscript sigla or quote callouts), and the quote list is folded behind a collapsed `View sources (N)` disclosure at the answer's foot; opening it, or the unverified-quotes button, reveals entries that open the source. Model calls carry a 4096-token output ceiling. Answer tables use a fixed layout with a full-width scroll wrapper and wrapping cells. `markdown.ts` now normalizes table blocks before parsing (`normalizeTables`): wrapped cell lines are pulled back onto their row, every row gains leading/closing pipes and is padded with empty cells to the header's column count, and every `tr` has a bottom border beside the existing `th`/`td` borders, so a short model row no longer leaves an unbordered gap. The `Default` prompt demands single-line rows, all columns filled, a closing pipe, and no truncated table before Section 6. `cargo check --workspace`, the ask unit test, UI check and build are green.

## Build and environment (reproduce with `BUILD.md`)

- Windows x64 verified: rustc/cargo `1.99.1`, MSVC Build Tools 2022, CMake
  `3.31.6-msvc6`, Node `v26.13.1`/npm `11.20.0`. `LIBCLANG_PATH` points at a
  portable `libclang.dll` for `whisper-rs-sys`; `MADDYLAB_PDFIUM_DIR` (older
  `STUDYBOT_PDFIUM_DIR` works) at PDFium 7881 in `vendor/pdfium`;
  `GGML_NATIVE=OFF` in CI.
- UI: `npm run check` 0/0; `npm run build` writes `ui/build`; `npm run test:flows`
  starts the server. PowerShell prints "Exit code: 1" after successful builds;
  judge by `Finished`. Ignored: `target/`, `vendor/`, `ui/node_modules/`,
  `ui/build/`, `crates/desktop/gen/schemas/`;
  `crates/speech` is outside the workspace (`--manifest-path`).

## SB-001–SB-015

- **SB-001–005:** imported upstream; verified Windows build, UI smoke test and
  CI seed. `BUILD.md` records the toolchain.
- **SB-004:** visible surface renamed. `env_var`/`folder_in` read `MADDYLAB_*`
  first and fall back to `STUDYBOT_*`; the new settings/library/model folders
  are used only when the old `studybot` one is absent, so old data still
  opens and `notebook.toml` never moves. Cookie is `maddylab_session`; its
  hash salt changed, so an upgrade signs browsers in again. `MADDYLAB_TOKEN` falls back to
  the old name; UI copy and docs say MaddyLab. Crate/binary names say maddylab.
- **SB-010:** `maddylab-core` gained `local-models` (optional engines); server
  mirrors it and makes `maddylab-speech` optional. `retrieve::rank` works from
  FTS5 alone.
- **SB-011/013:** `retrieve.rs` is BM25 alone (a cloud test asserts no
  `embedding` key); audio/video refused in cloud builds, stored audio loads.
- **SB-012:** a scanned PDF without `local-models` returns
  `Invalid("This PDF is scanned. OCR is disabled in this build.")` and refuses
  `…/reread`.
- **SB-014:** `default = []` in core/server/CLI; `crates/speech` left the
  workspace; `ci.yml` has cloud and on-device graphs.
- **SB-015:** tests gain `stand_in_model` and a multipart `upload` helper;
  answers cite, flashcards cite, briefings stream, refused OCR stores its error.

## SB-020–SB-026 (Google Drive)

- **SB-020/021:** `Settings.google` plus `server/google.rs`: consent URL
  (drive.readonly, offline, prompt=consent, PKCE S256), single-use
  state/verifier for 10 minutes, callback guarded by token + state + PKCE.
  Settings expose `{connected, account, expires_at}` and never a secret.
- **SB-022:** `core::gdocs::Drive::{search, file, export}`; Docs links and bare
  ids parse; 429/502–504 retry, 401 asks to reconnect, 403/404 is not found,
  and no error carries a token.
- **SB-023/024:** `add_markdown` dedupes by URL; `POST …/sources/gdoc` takes
  `{url}` or `{id}` under one canonical URL, `already` skips Drive, the fetch
  runs before the lock, `detached` finishes a dropped request.
- **SB-025/026:** Settings Drive card (popup, poll, Reconnect/Disconnect) and
  Add Sources Docs search/paste share `GET …/sources/gdoc?q=`; two Playwright
  flows stub Drive and settings.

## SB-030–SB-034 (images)

- **SB-030/031:** an added image is a Markdown source (`![alt](…)` plus title
  and attribution, stored with `Notebook::save_image`); `search_images` covers
  Google CSE, Bing, SearXNG and DuckDuckGo (`vqd` + `i.js`), limit 25, no bytes
  fetched; `Settings` gained the two image keys and `google_cx`.
- **SB-032:** `POST …/images` fetches only via `web::fetch` (SSRF, redirect,
  size), refuses >15 MB (413), SVG, non-pictures and declared/sniffed
  mismatch; a repeat add answers `already` without downloading.
- **SB-033/034:** authenticated `GET …/images/search` reuses the backends,
  marks duplicates and filters licenses; Add Sources has a debounced grid,
  license filter and sequential adds. Attribution stays in the Markdown body
  and appears in chat footnotes and BibTeX.

## SB-040–SB-064

- **SB-040:** `core/src/email.rs` uses `lettre 0.11` (`tokio1-rustls-tls`): `EmailConfig`, `Security`, `validate`, `send`; plain SMTP only on loopback;
  2 MB cap; CR/LF refused; password scrubbed; loopback sink test.
- **SB-041:** `Settings.email`; `GET /api/settings` shows the config with `has_password`, never the password;
  `PUT` keeps an empty password and clears on empty host/sender; `POST /api/settings/email/test` sends once per 10 s.
- **SB-042:** `export.rs` builds one `Chat { title, turns, references }` from answers, so Markdown, plain text and HTML share citations;
  `chat_plain` uses `[n]`; `chat_html` renders with `comrak` (raw HTML off), links citations and demotes images.
- **SB-043:** `POST …/chats/{id}/email` takes `{to, format}`, needs configured
  email, caps recipients at 5, renders outside the lock; over 2 MB adds a note.
- **SB-045:** `EmailChatDialog` sends the saved chat from the chat tools bar:
  recipient, Markdown/HTML/plain, inline errors, disabled while sending; success
  clears the recipient; a Playwright flow stubs the POST.
- **SB-050:** one route tree at `/api/v1` and `/api`; alias/404 parity tested.
- **SB-051:** `GET …/summary` counts filesystem items; `…/recent` the five newest
  chats and three newest notes; shape, bounds, alias and auth tested.
- **SB-052:** `GET …/sync?since=` reads an append-only `.maddylab/changes.jsonl` of source/chat/note/studio writes and deletions;
  `changed` grouped per kind, `now` the next inclusive watermark, capped at 500.
- **SB-053:** `POST …/quick-ask` returns the shared `answer_question` result as
  `{chat_id, question, passages, answer, citations}`; 64 KB body cap, 60 s
  timeout → 504 unsaved; test compares it with the SSE events.
- **SB-054:** `POST …/import` unpacks through `export::notebook_unzip`: entries checked before any write (no `..`, absolute/Windows paths, symlinks; size capped),
  `notebook.toml` required, then renamed in under a free slug.
- **SB-055:** `GET /api/v1/openapi.json` serves a hand-written OpenAPI 3.1 document (bearer/cookie auth, `{error}`, notebook reads, sync, quick-ask, SSE,
  import/export); `docs/API.md` is the client guide; test checks refs and shape.
- **SB-057:** desktop binary builds/launches; 7478 served `/` and
  `/api/v1/openapi.json` 200, `/api/notebooks` 401; 13 flows pass; Android in CI.
- **SB-060:** `docs/SECURITY.md` maps fetches, secrets, OAuth, email, import, cookies and dependencies to code and tests;
  a 401 sweep of every route under both mounts, a symlink test, and `cargo deny` in CI.
- **SB-061:** a checked-in 0.2.1 library and `settings.toml` (`tests/fixtures/v0.2.1`) open, index, review, render and re-import;
  six fixture tests pin old `SourceKind`s and keys.
- **SB-062:** `core::live_tests()` is the one live gate (`MADDYLAB_LIVE=1`, older `STUDYBOT_LIVE=1` still works);
  `ci.yml` splits cloud, on-device and Windows jobs; `live.yml` sets the new name; `docs/LIVE_TESTS.md` lists what is opt-in and stubbed.
- **SB-063:** `jobs.rs` owns `Progress`, the `Jobs` map and the four `AppState`
  helpers; `Failed` entries expire after 10 minutes (a retry can re-claim the key).
  `AppState::tracked` labels work with no meta line, leaves a failure on error and
  nothing on success; the Drive add and email send use it under `{slug}/gdoc` and
  `{slug}/email`. `NotebookView.failures` (omitted when empty) carries
  `{what, problem}` and the notebook page shows each as an alert line.
- **SB-064:** README covers the cloud-only default, Docs, images, email, the digest, job failures and `/api/v1`/`docs/API.md`; BUILD.md and ARCHITECTURE.md document the WSL2 build, host table and server modules.
- **SB-065:** `core::secrets::Secrets` wraps the OS keychain (`Os`), an in-memory
  test store and `none`. Provider keys, SMTP and Google secrets leave
  `settings.toml` (empty markers load them back); `load_with`/`save_with` migrate.
  Entries filed under the earlier `studybot` service still load.
- **SB-066:** `server/src/throttle.rs` has a token bucket per costly class
  (Drive 30/2/s, images 20/1/s, email 5/0.2/s, quick ask 5/0.5/s), per server =
  per token; a trip is 429 with `Retry-After`; uploads are not limited.
- **SB-044:** opt-in `digest: {to, cadence}` (daily 86 400 s / weekly 604 800 s
  from the last send), validated like a chat email and needing SMTP. An hourly
  tick in server/desktop renders one email for all notebooks from `digest.json`
  (mailboxes + watermarks); the first tick baselines, a crash repeats at most one.
- **SB-056:** `ui/src/service-worker/index.ts` precaches the `200.html` shell and
  `$app/manifest` assets under a stamped cache; notebook reads are network-first
  with a cache fallback, and `Authorization`/non-GET requests are never cached.
  `api.ts` trades `#token=` for the session cookie so reads replay offline; the
  flow test proves it and checks the cache for tokens.
- **SB-067:** genai 0.7.5 has no NVIDIA adapter, so `ask/client.rs` has a `Compat`
  table: NVIDIA speaks OpenAI's protocol at `https://integrate.api.nvidia.com/v1/`
  with key `NVIDIA_API_KEY` and namespace `nvidia`. The mapper rewrites `nvidia::x`
  to that adapter (bare names fall back to Ollama), auth/endpoint resolvers key off
  the namespace, the OpenAI adapter sends only the bare model, `settings::providers`
  gains the row, and Browse models prefixes its picks.
- **SB-058:** `notify.rs` keeps the last 32 notices; `GET …/notifications?after=` serves
  them (with `boot`) behind the token; `tracked` and the digest loop publish on finish.
  Desktop asks taskbar attention; the UI polls 5 s with toasts and browser `Notification`.

## Verification gates (current tree)

- Cloud: fmt, clippy `--all-targets`, workspace tests (core 182 + 6 fixture,
  server 82, desktop 2; 1 ignored), UI check/build, 15 keyless flows. On-device:
  clippy/tests with `local-models` (core 179, server 62); `crates/speech` by
  manifest. 401 sweep, 6 fixture tests, `cargo deny`, four keychain tests.

## Ticket status

- DONE: SB-001–005, 010–015, 020–026, 030–034, 040–045, 050–058, 060–067. None open.
