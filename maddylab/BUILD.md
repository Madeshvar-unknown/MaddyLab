# Building MaddyLab

MaddyLab is a fork of the Bowerbird 0.2.1 source tree (see `STATUS.md` and `README.md`).
This file records the hosts and steps that are actually verified, so a new
developer can build from the docs alone. Upstream only tests Linux; the native
Windows path below was verified on this machine and is the supported host for
now.

## Supported hosts

| Host | Status | Notes |
|---|---|---|
| Windows 11 x64, native MSVC | **Verified** | Builds core, server, CLI and the workspace tests; verified gates below. |
| WSL2 / Ubuntu 24.04 | Supported fallback | Steps below; use it if a native Windows dependency breaks, and to match CI. |
| Linux / macOS | Supported (upstream) | CI is `ubuntu-24.04`; `scripts/fetch-pdfium.sh` maps linux/mac/android. |

Windows-specific caveats:

- `maddylab-desktop.exe` is not produced natively upstream (it is cross-built
  from Linux with `cargo-xwin` in `scripts/windows.sh`). The server, core, CLI
  and speech crates build and run natively.
- `scripts/fetch-pdfium.sh` has no Windows branch, so step 3 below downloads
  the Windows archive by hand.

## WSL2 / Ubuntu 24.04

Use this when a native Windows dependency breaks, or to match CI
(`ubuntu-24.04`). Inside the distro, with the repository mounted:

```sh
sudo apt-get install build-essential cmake clang pkg-config \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
# Node.js 22.17 or newer: the distro package is older, so use nvm or NodeSource.
scripts/fetch-pdfium.sh
export MADDYLAB_PDFIUM_DIR="$PWD/vendor/pdfium/lib"
npm --prefix ui ci && npm --prefix ui run build
cargo test --workspace --locked
cargo run -p maddylab-server -- --library /tmp/maddylab-lib
```

The `--features local-models` build needs CMake and libclang there as well;
install `libclang-dev` and, if bindgen cannot find it, set `LIBCLANG_PATH` to
`/usr/lib/llvm-<version>/lib`. Building the Tauri desktop app also needs the
`webkit2gtk` and `librsvg` packages above.

## Prerequisites

Verified versions are in parentheses; newer patch releases are fine.

1. **Rust** via rustup. `rust-toolchain.toml` pins `1.99.1` (rustc 1.99.1),
   so the first `cargo` invocation downloads that toolchain automatically.
   ```powershell
   winget install Rustlang.Rustup
   rustup toolchain install 1.99.1
   rustup component add clippy rustfmt
   ```
2. **Visual Studio 2022 Build Tools** with *Desktop development with C++*
   (MSVC linker + Windows SDK). CMake 3.31 ships with it and is needed by
   `whisper-rs-sys` in the on-device build; add it to `PATH` for that build:
   ```powershell
   $env:PATH = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin;$env:PATH"
   ```
3. **PDFium 7881 (Windows x64)**. The build number must match the
   `pdfium_7881` feature in `crates/core/Cargo.toml`.
   ```powershell
   Invoke-WebRequest -Uri "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F7881/pdfium-win-x64.tgz" -OutFile pdfium-win-x64.tgz
   tar xzf pdfium-win-x64.tgz -C vendor\pdfium
   Copy-Item vendor\pdfium\bin\pdfium.dll vendor\pdfium\lib\pdfium.dll
   $env:MADDYLAB_PDFIUM_DIR = "$PWD\vendor\pdfium\lib"
   ```
   PDFium is loaded dynamically at runtime (`Pdfium::bind_to_library`), so it is
   not a link-time dependency. Without the DLL, PDF ingest fails with the
   message in `crates/core/src/pdf.rs`; everything else still runs.
4. **libclang**, only for the on-device build: `bindgen` needs it for
   `whisper-rs-sys`. A system-wide LLVM install is not required; a portable
   copy works:
   ```powershell
   $env:LIBCLANG_PATH = "C:\Users\<you>\AppData\Local\opencode\libclang\clang\native"
   ```
   Without it, a `--features local-models` build fails with
   `Unable to find libclang`.
   Do **not** try `WHISPER_DONT_GENERATE_BINDINGS=1` on Windows: the bundled
   bindings are Linux-only and fail with `E0080` (`_G_fpos_t` / `_IO_FILE`).
5. **Node.js** (verified v26.13.1 / npm 11.20.0; upstream CI uses Node 22).
   ```powershell
   npm --prefix ui ci
   npm --prefix ui run build
   ```
   `ui/build` is embedded by the desktop crate at compile time and served by
   the server, so build the UI before `cargo build -p maddylab-desktop`.

## Build and run

Run from the repository root in a shell with `PATH`, `LIBCLANG_PATH` and
`MADDYLAB_PDFIUM_DIR` (or the older `STUDYBOT_PDFIUM_DIR`) set as above.

```powershell
# Faster type check first (recommended while working)
cargo check --workspace --locked

# Server binary
cargo build -p maddylab-server --locked

# Run with a throwaway library and a random token
$lib = Join-Path $env:TEMP "maddylab-lib"
cargo run -p maddylab-server -- --library $lib --addr 127.0.0.1:7477
```

The server prints `http://127.0.0.1:7477/#token=<token>`. The API requires
`Authorization: Bearer <token>`:

```powershell
Invoke-WebRequest http://127.0.0.1:7477/api/notebooks -Headers @{Authorization="Bearer <token>"}
```

`MADDYLAB_TOKEN` (or the older `STUDYBOT_TOKEN`) sets a fixed token (the
sign-in password) and suppresses
printing it. `--ui ui/build` serves the web app; without `ui/build/200.html`
the server degrades to API-only and says so on startup.

## Cloud-only by default, on-device on request

This fork ships cloud-only. The default build compiles and downloads no ONNX
Runtime, OCR, Whisper, or Kokoro:

```powershell
cargo build -p maddylab-server --locked
```

The on-device engines sit behind the `local-models` feature and are opt-in:

```powershell
cargo build -p maddylab-server --locked --features local-models   # server
cargo build -p maddylab --locked --features local-models          # CLI
```

In the default build:

- **Search is keyword-only.** SQLite FTS5 (BM25) ranks passages. The `vectors`
  table and the reciprocal-rank-fusion path stay in the schema and code, but no
  vectors are produced or read, so `/search` and `/ask` answer from keyword
  hits alone. Questions worded very differently from their sources will score
  worse than in an on-device build; that is expected.
- **No model download or background embed job.** Adding a source starts no
  embedding work, and no `maddylab/models/embeddinggemma` directory appears.
  `maddylab index` (CLI) only syncs the keyword index.
- **`NotebookView.embedding` is absent**, so the UI shows no "indexing by
  meaning" progress and stops polling for one.
- **Scanned PDFs, recordings, and audio overviews are refused or reported with
  an explicit message** rather than starting a job that can never finish
  (SB-012 and SB-013). Adding a scan stores the source with its failure reason;
  adding an audio or video file is refused; audio study sets are not created.
  Stored audio sources and study sets from older notebooks still open.

The default build still links `pdfium-render`, so PDF text extraction works.

Two crates are kept out of the default graph on purpose:

- `crates/speech` (Whisper, Kokoro, g2p) is excluded from the workspace
  members and pulled in only by `maddylab-server`'s optional
  `local-models` feature. That keeps `cargo build --workspace` cloud-only.
  Its own tests are not part of `cargo test --workspace`; run them with
  `cargo test --manifest-path crates/speech/Cargo.toml`.
- `fastembed` and `oar-ocr` are optional dependencies of `maddylab-core`.

## Quality gates

These are the gates from `Tickets.md` §6 and were all run on Windows. The
default graph is cloud-only; the last line checks the opt-in on-device graph.

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked --features maddylab-core/local-models,maddylab-server/local-models,maddylab/local-models -- -D warnings
cargo test --workspace --locked --features maddylab-core/local-models,maddylab-server/local-models,maddylab/local-models
npm --prefix ui run check
npm --prefix ui run build
```

Unit tests make no network call. The opt-in tests — live Google, SMTP, search
and YouTube, plus the end-to-end browser suite — are listed in
[`docs/LIVE_TESTS.md`](docs/LIVE_TESTS.md) and run only with
`MADDYLAB_LIVE=1` (the older `STUDYBOT_LIVE=1` still works).

Verified results on this machine (rustc 1.99.1, MSVC Build Tools 2022, CMake
3.31.6, PDFium 7881):

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` (cloud) | exit 0, no issues |
| `cargo clippy … --features maddylab-core/local-models,…` (on-device) | exit 0, no issues |
| `cargo test --workspace --locked` (cloud) | exit 0; 250 tests (core 169, fixture 6, live stubs 6, SMTP 1, server 66, desktop 2), 1 ignored |
| `cargo test --workspace --locked --features …local-models` | exit 0; 250 tests (core 173, fixture 6, live stubs 6, SMTP 1, server 62, desktop 2), 1 ignored |
| `cargo build --workspace --no-default-features --locked` | exit 0; warm build 8.7 s |
| `cargo tree -p maddylab-server -i ort` (and `fastembed`) | `did not match any packages`: neither is in the cloud graph |
| cloud server start + `GET /api/notebooks` with bearer | HTTP 200 `[]` |
| `GET /api/notebooks` without token | HTTP 401 |
| `GET /` with `ui/build` present | HTTP 200 |
| Headless Chromium smoke test | `#token=` shows **Notebooks** + **New notebook**; a fresh tab shows the **Sign in** form; 0 console errors |
| `npm --prefix ui run check` | 0 errors, 0 warnings |
| `npm --prefix ui run build` | writes `ui/build/200.html` |

A cold `--features local-models` build is far longer than the numbers above:
`ort` downloads ONNX Runtime (network required), `oar-ocr` compiles OCR, and
`whisper`/`kokoro`/`g2p` compile native code. `GGML_NATIVE=OFF` is recommended
(as in CI) so the binary does not assume the build machine's CPU. The default
build needs none of that, nor CMake or libclang.

## Known issues

| Symptom | Cause / fix |
|---|---|
| `Unable to find libclang` | Set `LIBCLANG_PATH` to a libclang directory (prerequisite 4). |
| `E0080` / `_IO_FILE` size overflow in `whisper-rs-sys` | `WHISPER_DONT_GENERATE_BINDINGS=1` on Windows; remove it and provide libclang. |
| `whisper-rs-sys` build can't find CMake | The VS Build Tools CMake directory is not on `PATH` (prerequisite 2). |
| PDF ingest says PDFium is missing | `MADDYLAB_PDFIUM_DIR` (or `STUDYBOT_PDFIUM_DIR`) points at the wrong directory, or `pdfium.dll` is still in `bin\` instead of `lib\`. |
| Desktop crate fails on missing `ui/build` | Run `npm --prefix ui run build` first (prerequisite 5). |
| Node/SvelteKit warnings on Node 26 | Upstream CI uses Node 22; the build still passes here. Pin `.nvmrc`/`engines` only if a future dependency rejects Node 26. |
| `npm --prefix ui run test:flows` fails with `'..' is not recognized` | The Playwright `webServer` command starts with `../target/...`, which `cmd.exe` cannot parse. Start `target\debug\maddylab-server.exe` yourself and drive the page, or set the command through a Windows-friendly path. |
