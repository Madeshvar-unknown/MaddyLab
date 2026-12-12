# MaddyLab

<img src="crates/desktop/icons/source/icon.svg" alt="" width="112" align="right">

An open-source NotebookLM alternative where your files stay yours and every
quote is checked.

Add PDFs, books, web pages, YouTube videos and recordings, then ask
questions. Answers cite the passages they draw on, and each quoted phrase is
looked up in the source it cites. Notebooks are plain folders on your disk,
search, OCR and speech run on your machine, and answers come from any model
you choose.

![An answer about the Peace of Westphalia, with cited quotes in the margin](docs/screenshots/answer.png)

## MaddyLab provenance

This repository is **MaddyLab**, a fork of
[Bowerbird](https://github.com/jolovicdev/bowerbird) starting at version
**0.2.1** (upstream commit `b11862031f3ae88233aadb03c5b40bba006d8ec0`,
"Release 0.2.1 (#43)", 2026-12-04). The upstream git history was imported
unchanged; `origin` still points at upstream so fixes can be merged. Crate
names, environment variables and default folders all use `maddylab`; the
upstream MIT license and `THIRD_PARTY_NOTICES.md` are preserved verbatim.

## What the default build does

This fork builds **cloud-only** by default. Questions, reports and study
material go to the model provider you choose; search uses SQLite FTS5 keywords
alone. That build has no ONNX Runtime, OCR, Whisper or Kokoro, so a scanned PDF
is stored with a short explanation instead of being read, an audio or video file
is refused, and audio overviews are not made. OCR text, transcripts and audio
study sets already in a notebook still open. Add `--features local-models` to
compile the on-device engines back in; [BUILD.md](BUILD.md) lists the extra
tools they need. The feature notes below say where the two builds differ.

## Every quote is checked

Each citation in an answer carries the words it quotes. MaddyLab looks those
words up in the source the citation names: in the cited passage, or in
another passage of the same source, since a quote can run across a
passage boundary. A quote that isn't there, or that the answer attributes to
the wrong source, is marked unverified, and the footer counts how many were
found. A quote shortened with an ellipsis counts only when each of its
pieces is long enough to stand on its own and the pieces sit close together.

The check shows that the quoted words are in the source, not that the answer
reads them correctly. Click a citation to open the passage with the quoted
words highlighted, or, for a PDF, the printed page, and judge for yourself.

![The cited passage opened beside the answer, quoted words highlighted](docs/screenshots/passage.png)

## What leaves your machine

Notebooks, the search index, OCR, transcription and the voices of audio
overviews stay on your machine. MaddyLab sends no analytics and doesn't
check for updates. This is everything that goes out:

| What | Where it goes | When |
| --- | --- | --- |
| Your question, the earlier turns of that conversation, and the parts of your sources found for it | The model provider you choose, DeepSeek by default | Each question |
| The parts of your sources behind the notebook's overview | The same model provider | When you open a notebook whose sources changed |
| The parts of your sources a report or study material draws on | The same model provider | Each time you make one |
| A link you add | That website, and the sites its pictures are on | When you add it |
| A Google Doc you add | Google Drive, with the account you connected | When you add it |
| An image you add | The site hosting the picture | When you add it |
| A conversation you email | Your SMTP server, and the recipients' mail servers | When you send it |
| A digest of new chats and notes | Your SMTP server, and the recipients' mail servers | Once a day or week, while MaddyLab runs |
| A YouTube video you add | YouTube, for the video's captions | When you add it |
| A web search for sources | The search service set in Settings: your own SearXNG, DuckDuckGo, Brave, Tavily or Exa | Each search |
| Requests for the local models | Hugging Face and GitHub; each file is checked against its recorded SHA-256 | Each model's first use |
| A short test message, with nothing from your notebooks | The model provider you choose | Each time you press Test model and key in Settings |

API keys go only to their own provider. Choose an
[Ollama](https://ollama.com) model running on your machine, or a model on a
server of your own, and questions and passages go nowhere else.

## What it does

- **Sources:** PDF, Word (.docx), EPUB, Markdown, plain text, web pages,
  YouTube captions, and audio or video recordings (MP3, M4A, WAV, MP4, MOV,
  MKV and more), which are transcribed on your machine with Whisper in a
  `local-models` build. Add them one at a time, as a folder, as a `.zip`
  archive, or as a YouTube playlist link, which adds up to 50 of its videos.
  Scanned PDFs are read with OCR on your machine (PP-OCRv5), also only in a
  `local-models` build. The script is chosen in Settings: Latin, Cyrillic,
  Chinese and Japanese, Korean, Arabic, Devanagari, Greek, Thai, Tamil or
  Telugu. Pictures in web pages, Word documents and EPUBs are kept beside their
  captions.
- **Search by keyword and by meaning:** passages are found with SQLite FTS5
  (BM25) and, in a `local-models` build, with EmbeddingGemma vectors fused by
  weighted reciprocal rank, so a question worded differently from the source
  still finds it. Questions can be asked in a different language from the
  sources. The same search is there to use directly, with no model call:
  inside a notebook (Ctrl+K) over its passages, notes and conversations, and
  from the library page across every notebook.
- **Notes:** save answers to notes, edit them, and add a note back as a
  source.
- **Reports:** a study guide, briefing, timeline, FAQ, or a report you
  describe, written into a note with citations.
- **Study material:** flashcards (with Anki export), quizzes, mind maps (SVG),
  data tables (CSV), slide decks (PPTX), infographics (SVG, PNG), and audio
  overviews in four formats, voiced on your machine with Kokoro in a
  `local-models` build.
- **Finding sources:** search the web through DuckDuckGo, SearXNG, Brave,
  Tavily or Exa, and add what you pick.
- **Google Docs:** connect your Google account in Settings with an OAuth client
  from your own Google Cloud project, then search your Drive by name or paste a
  Docs link in Add sources. A Doc is saved as Markdown, so the notebook keeps
  working offline.
- **Images:** search pictures from Add sources, pick several, and add them with
  their title, page and license. DuckDuckGo is the default picture search; a
  different `image_backend` in `settings.toml` uses Google, Bing or your own
  SearXNG. Only pictures from the public internet are fetched, at most 15 MB,
  and SVG is refused.
- **Offline reading:** the web app registers a service worker, so its shell
  loads with no network. A notebook you have opened keeps its sources,
  conversation and answers in the browser cache; reload it offline and it still
  reads. The next online visit replaces those cached reads. Settings, search,
  exports, files and new questions stay online.
- **Email:** send a saved conversation from its tools bar through your own SMTP
  server, as Markdown, HTML or plain text, with the citations kept. In Settings,
  turn on a daily or weekly digest of the chats and notes added since the last
  one. The SMTP password goes to the OS keychain, or to `settings.toml` when
  there is none, and is never sent back to the page.
- **Export:** a conversation as Markdown with its citations as footnotes,
  a notebook's sources as BibTeX, and a whole notebook as a `.zip` of its
  plain files.
- **Runs where you work:** a web app served from your machine, a desktop app
  for Linux, macOS and Windows, and an Android app. Light and dark themes.

![A mind map of the notebook's sources, every topic open](docs/screenshots/mind-map.png)

<p>
  <img src="docs/screenshots/answer-dark.png" alt="The same answer in the dark theme" width="72%">
  <img src="docs/screenshots/phone.png" alt="The notebook on a phone" width="24%">
</p>

## Download

Builds for Linux (`.deb`, AppImage), macOS 13.4 or later (Apple Silicon
`.dmg`), Windows (portable `.zip`) and Android (64-bit ARM `.apk`) are
attached to each [upstream release](https://github.com/jolovicdev/bowerbird/releases).
Those are Bowerbird builds: they do not carry this fork's changes, so build
MaddyLab from source below. The macOS app is signed ad hoc, not notarized, so
macOS blocks its first launch: allow it under System Settings, Privacy &
Security, Open Anyway. For a home server or NAS there is a Docker image, see
[Run with Docker](#run-with-docker).

## Run with Docker

The image holds the server and its web app, for `amd64` and `arm64` Linux.
`ghcr.io/jolovicdev/bowerbird` is the upstream image; build this
repository's `Dockerfile` to get the fork's changes. Save this as
`compose.yaml`, put a password of at least 16 characters in
`MADDYLAB_TOKEN` (the older `STUDYBOT_TOKEN` still works), and run `docker compose up -d`:

```yaml
services:
  maddylab:
    image: ghcr.io/jolovicdev/bowerbird
    restart: unless-stopped
    ports:
      - "127.0.0.1:7477:7477"
    environment:
      MADDYLAB_TOKEN: "change me: 16 or more characters"
    volumes:
      - maddylab:/data
    extra_hosts:
      - "host.docker.internal:host-gateway"
volumes:
  maddylab:
```

Open `http://localhost:7477` and sign in with that password. The browser stays
signed in for 30 days; changing `MADDYLAB_TOKEN` signs every browser out.
`/data` holds the notebooks and `settings.toml`, and the search, OCR and
speech models downloaded on first use. A container has no OS keychain, so
`settings.toml` is where your API keys stay.

To reach it from other devices, put HTTPS in front, so the password and your
notebooks never cross the network as plain text. With
[Caddy](https://caddyserver.com) on the same machine, this `Caddyfile` does it:

```text
notebooks.example.org {
	reverse_proxy localhost:7477
}
```

Or keep it on [Tailscale](https://tailscale.com), where `tailscale serve`
adds HTTPS inside your tailnet.

For a model server on the same machine, enter
`http://host.docker.internal:11434` under **Your own server** in Settings.
Inside the container, `localhost` is the container itself.

## How it works

1. A source is extracted to text with its heading tree: PDF bookmarks or
   font sizes, HTML and Markdown headings, EPUB and Word structure. In a
   `local-models` build, scanned PDFs and recordings are first read by OCR or
   Whisper in the background.
2. The text is split into passages and indexed in SQLite with FTS5. The
   source is searchable as soon as that finishes.
3. In the background, each passage gets an EmbeddingGemma vector in a
   `local-models` build. Until a passage has one, keyword search answers
   alone.
4. A question's keyword hits and nearest passages by meaning (when vectors
   exist) are fused, each hit brings its neighbors in the same section, and a
   source that ranks among the candidates gets its best passage even if it
   misses the top 8. **Deep search** also lets the model pick whole sections
   from the outline.
5. The model answers with citations to passage labels such as `B12`, and each
   quoted span is matched against that passage's text.

## Models

The default model is `deepseek-flash`. Any provider that
[genai](https://github.com/jeremychone/rust-genai) supports works, including
OpenAI, Anthropic, Gemini, DeepSeek, Mistral, Groq, xAI, OpenRouter and
Ollama. NVIDIA also works through its OpenAI-compatible API: add the free key
from NVIDIA in Settings, then put `nvidia::` in front of a model name, as in
`nvidia::meta/llama-3.3-70b-instruct`, or pick one with **Browse models**. In
Settings, enter the model name (prefix it with the provider, as in
`groq::model-name`, to choose the provider yourself) and paste the provider's
API key. A name in Ollama's `model:tag` form, such as `qwen3.8:27b`, stays
with Ollama. **Test model and key** sends one short message to check that they
work, and shows the provider's reason when they don't. **Browse models**
lists what a provider or your own server offers, so a name can be picked
instead of typed.

**Thinking** asks a reasoning model for less or more of it; Default sends
nothing and leaves the model as it is. A cloud model that thinks for 3
minutes without starting an answer is stopped. A model and thinking level
can be saved as a profile, picked for one question, or set for one notebook
under **Answer style**. An optional **helper model** takes the small calls
beside an answer: translating a search, picking Deep search sections and
writing web queries. Without one, they go to the model that answers.

To use a model server on another computer, such as Ollama, LM Studio or
llama.cpp, enter its address under **Your own server** in Settings, for
example `http://192.168.1.20:11434`. The models that would go to Ollama on this
device go there instead, through the OpenAI-compatible API these servers offer
at `/v1`: names no cloud provider uses, and any name with `ollama::` in front. This is how the phone app uses local models. Each of these servers
listens only on its own computer until told otherwise: start Ollama with
`OLLAMA_HOST=0.0.0.0`, turn on **Serve on Local Network** in LM Studio, or give
`llama-server` the option `--host 0.0.0.0`.

Keys go to the OS keychain — Windows Credential Manager, macOS Keychain, or
the Secret Service on Linux — so they don't sit in a file. On a host without
one, or when the keychain refuses, they are written to `settings.toml`
instead, readable only by your user account: `~/.config/maddylab/` on Linux
and macOS, `%APPDATA%\maddylab\` on Windows, or the path in
`$MADDYLAB_CONFIG`. An existing `studybot` folder or `$STUDYBOT_CONFIG` is
used when the new one is absent, so an upgrade keeps its settings. A `settings.toml` from 0.2.1 moves its keys, the SMTP
password and Google tokens into the keychain on first load, and keys an
earlier version saved there are still read. A key set as an
environment variable, such as `DEEPSEEK_API_KEY`, works too.

The local models download on first use into `~/.local/share/maddylab/models`
(`%LOCALAPPDATA%\maddylab\models` on Windows) in a `local-models` build:
EmbeddingGemma 4-bit for search (200 MB) when the first source is added, the
OCR models (12 MB for Latin script, 8 to 16 MB more for each other script) for
the first scanned PDF, and the speech models when they are first used. An
existing `studybot` folder is used when the new one is absent, so an upgrade
needn't download them again. The
default build makes none of these downloads. Their licenses, including the
Gemma Terms of Use that cover EmbeddingGemma, are in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Your data

Each notebook is a folder in `~/MaddyLab`, or in `$MADDYLAB_HOME`. The older
`$STUDYBOT_HOME` and an existing `~/StudyBot` still work, and `notebook.toml`
never moves:

```text
<notebook>/
  notebook.toml            title, answer style, sources (order, letters)
  sources/                 originals as added, plus OCR text and transcripts
  notes/<id>.md            Markdown notes
  chats/<id>.jsonl         one conversation: questions, answers, citations
  studio/<id>.json         flashcards, quizzes and other study material
  guide.json               overview and suggested questions
  .maddylab/index.sqlite  search index and vectors, rebuilt when missing
```

Copying the folder backs up or moves the notebook.

## API

The app is one client of a documented HTTP API, and the desktop and phone apps
use the same routes. [`docs/API.md`](docs/API.md) is the guide, and a running
server serves the OpenAPI 3.1 document at `GET /api/v1/openapi.json` (no token
needed, since it describes no secret). `/api` and `/api/v1` are aliases of the
same routes.

Every other request needs `Authorization: Bearer <token>` or the
`maddylab_session` cookie set by `POST /login`. Errors use one shape:
`{"error": "No such notebook."}`. The stable surface for clients is the
notebook reads, `summary`, `recent`, `sync`, `quick-ask`, asking over
server-sent events, import and export; settings, ingestion, studio, Google and
email routes are internal and may change.

## Build and run

Needs Rust 1.95 or newer and Node.js 22.17 or newer. On Debian or Ubuntu,
install the build tools and the desktop app's libraries first:

```sh
sudo apt-get install cmake clang libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
```

```sh
scripts/fetch-pdfium.sh                  # PDFium, which reads PDFs, into vendor/pdfium
export MADDYLAB_PDFIUM_DIR="$PWD/vendor/pdfium/lib"
npm --prefix ui ci
npm --prefix ui run build
cargo run --release -p maddylab-server
```

That build is cloud-only: keyword search, and no ONNX, OCR, Whisper, or Kokoro
toolchain or model download. Add `--features local-models` to
`maddylab-server` (and to `maddylab` for the CLI) to compile the on-device
search, OCR, transcription, and text-to-speech engines; `BUILD.md` lists the
extra build tools those need.

The server makes an access token at each start and prints a link with it.
Open the link in a browser, or open the address and sign in with the token as
the password. `MADDYLAB_TOKEN` (or the older `STUDYBOT_TOKEN`) sets a token
of your own instead, which the
server then doesn't print. It listens on
`127.0.0.1:7477`; `--addr` changes that, and anything other than a loopback
address exposes your notebooks to the network, protected only by the token,
so the server then refuses a token shorter than 16 characters. Links added through the server may only point at the public
internet, not at the server's own machine or its local network, unless it runs
with `--allow-private-links`. Leave that off when anyone else can reach the
server, directly or through a reverse proxy. The desktop app allows such links.

### Command line

The `maddylab` command works on the same library:

```sh
cargo run --release -p maddylab -- add history treaty.pdf https://en.wikipedia.org/wiki/Peace_of_Westphalia
cargo run --release -p maddylab -- ask history "Who signed the treaty at Osnabrück?"
```

### Desktop app

On Linux, install [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/),
then:

```sh
ui/node_modules/.bin/tauri build --config crates/desktop/tauri.conf.json
```

The `.deb` and AppImage land in `target/release/bundle/`. On a Mac with
Apple Silicon, run `scripts/fetch-pdfium.sh` first and add
`--bundles app,dmg`; the `.dmg` lands in `target/release/bundle/dmg/`.

The Windows app cross-compiles from Linux with
[cargo-xwin](https://github.com/rust-cross/cargo-xwin) (needs clang 19 or
newer, lld and llvm):

```sh
scripts/windows.sh
```

The portable folder lands in `dist/maddylab-windows`: `MaddyLab.exe` with
`DirectML.dll`, `pdfium\pdfium.dll` and the licenses beside it.

### Android

```sh
scripts/android.sh
```

Builds a 64-bit ARM APK. Needs the Android SDK and NDK, found through
`ANDROID_HOME` and `NDK_HOME`. The APK is signed with the release key that
`crates/desktop/gen/android/keystore.properties` names (`storeFile`, relative
to that folder, `keyAlias` and `password`; kept out of git), or with the
debug key when that file is missing.

## Tests

```sh
cargo test --workspace
cargo test --workspace --features maddylab-core/local-models,maddylab-server/local-models,maddylab/local-models
cargo test --manifest-path crates/speech/Cargo.toml
npm --prefix ui run check
ui/node_modules/.bin/playwright install chromium     # once
cargo build -p maddylab-server && npm --prefix ui run test:flows
cargo build -p maddylab-server && npm --prefix ui run test:e2e
MADDYLAB_LIVE=1 cargo test -p maddylab-core --test live
MADDYLAB_LIVE=1 cargo test -p maddylab-core --lib --features local-models -- "ocr::" "embed::" "retrieve::"
MADDYLAB_LIVE=1 cargo test -p maddylab-core --lib -- "youtube::" "search::"
```

The first line tests the cloud build; the second adds the on-device engines,
and `crates/speech` is outside the workspace so its tests run by manifest path.

The lines starting with `MADDYLAB_LIVE=1` are opt-in: without the variable they
print `skipped:` and make no network call. [`docs/LIVE_TESTS.md`](docs/LIVE_TESTS.md)
lists every live test, what it reaches, and what stays stubbed; the older
`STUDYBOT_LIVE=1` still works. The on-device OCR line downloads models on its
first run, so it needs network access and disk space.

`test:flows` runs the browser tests that need no API key: search, export,
the model list, profiles, and what the page does when a request goes wrong.
The app answers from a stand-in model server (`ui/tests/model-server.mjs`)
and keeps its library and settings in a throwaway folder. `test:e2e` and the
live test ask the default model real questions, so they need
`DEEPSEEK_API_KEY`. Both browser suites serve the UI from `ui/build`, so
build it first.

The live test also checks YouTube captions and playlists, web page extraction
and DuckDuckGo. The line after it downloads the OCR and search models and
reads a scanned page. The last line tries each way of reading YouTube and
DuckDuckGo by itself: the two caption clients, the playlist feed, and both
result pages. A feature with a second way keeps working when the first one
breaks, and only that line says so. YouTube and DuckDuckGo turn away many
data center addresses. A check that is refused or times out is skipped and
prints a `::warning::` line, which GitHub shows on the run; a page that
arrives and can't be read fails.

`cargo test -p maddylab-core --release --lib -- --ignored vector_search_at_scale --nocapture`
times the search by meaning at 10k, 100k and 500k passages.

### Continuous integration

- `.github/workflows/ci.yml`, on every push and pull request: formatting,
  clippy with warnings as errors, tests and builds for the cloud graph (the
  default, `--no-default-features`) and for the on-device `local-models` graph,
  each in its own job so one failure cannot hide the other; the browser tests
  that need no API key, the UI type check, and `cargo deny` for licenses
  (`deny.toml`) and advisories. A third job builds and tests core, server and
  CLI natively on Windows; it is allowed to fail until it has stayed green.
- `.github/workflows/live.yml`, daily: the live tests, each reader of YouTube
  and DuckDuckGo by itself, and the end-to-end tests. Needs the
  `DEEPSEEK_API_KEY` repository secret.
- `.github/workflows/release.yml`, on `v*` tags and manual runs: the Linux,
  macOS, Windows and Android builds and the Docker image; a tag publishes the
  builds as a GitHub release and the image to `ghcr.io/jolovicdev/bowerbird`. It also runs weekly without macOS, whose runner minutes cost ten
  times as much. The APK gets the release key from the `ANDROID_KEYSTORE`
  (base64 of the keystore) and `ANDROID_KEYSTORE_PASSWORD` repository
  secrets.

## License

[MIT](LICENSE). The software by others in the releases, and the models the
app downloads, are listed with their licenses in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
[ARCHITECTURE.md](ARCHITECTURE.md) describes how the code fits together,
[CONTRIBUTING.md](CONTRIBUTING.md) how to send a change, and
[SECURITY.md](SECURITY.md) how to report a vulnerability.
