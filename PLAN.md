# MaddyLab Reverse-Engineering & Extension Plan

---

## 1. Data Flow: PDF/YouTube/Image → Styled Answer

```
┌─────────────────────────────────────────────────────────────────────────────┐
│                         INGESTION PIPELINE                                   │
└─────────────────────────────────────────────────────────────────────────────┘

USER ACTION                          CORE MODULE                    OUTPUT
─────────────────────────────────────────────────────────────────────────────
Upload PDF              →  notebook::add.rs → check_file()  →  sources/<sha>.pdf
Upload audio/video      →  add_file()                         →  sources/<sha>.<ext>
Drop folder/.zip        →  add_zip()                          →  multiple sources
Paste text              →  add_text()                         →  sources/<sha>.md
Add URL                 →  web::fetch()                       →  Page { bytes, transcript? }
  ├─ YouTube URL        →  youtube::video_id() → transcript() →  markdown + timestamps
  ├─ PDF URL            →  fetch() → pdf::check()             →  PDF source
  └─ Web page           →  fetch() → web::extract()           →  HTML → Markdown

EXTRACTION (synchronous, before index)
─────────────────────────────────────────────────────────────────────────────
PDF            →  pdf.rs (PDFium)           →  Doc { text, sections, pages }
Word/EPUB      →  zipdoc/docx.rs, epub.rs   →  Doc (via unzip + XML parsing)
Web HTML       →  web/extract.rs (readability) → Doc
YouTube        →  transcript already markdown
Audio/Video    →  speech::listen (Whisper)  →  transcript.md (background job)
Scanned PDF    →  ocr.rs (PP-OCRv5)         →  OCR text file (background job)

INDEXING (synchronous)
─────────────────────────────────────────────────────────────────────────────
chunk.rs       →  splits by section boundaries (never crosses headings)
index.rs       →  SQLite + FTS5 (BM25)      →  chunks + chunks_fts tables
               →  source searchable immediately

BACKGROUND JOBS (async, via server)
─────────────────────────────────────────────────────────────────────────────
embedding.rs   →  EmbeddingGemma (ONNX)    →  vectors table (768-dim, q4)
scans.rs       →  OCR for scanned PDFs     →  sources/<sha>.ocr.txt
speech.rs      →  Whisper transcription    →  sources/<sha>.transcript.md

┌─────────────────────────────────────────────────────────────────────────────┐
│                         ANSWERING PIPELINE                                   │
└─────────────────────────────────────────────────────────────────────────────┘

QUESTION → retrieve::rank() → keyword (FTS5) + dense (vectors) → RRF fusion
                    ↓
            retrieve::gather() → top hits + neighbors in same section
                    ↓ (Deep search: ask::pick_sections() lets model pick outline sections)
            ask::prompt() → labels passages "B12", builds prompt with citations
                    ↓
            ask::client.rs → genai → streams answer via SSE
                    ↓
            cite::Parser → extracts [[B12|quote]] markers from stream
                    ↓
            ask::resolve + cite::verify → checks each quote against passage text
                    ↓
            UI receives: passages event → text chunks → cite events → done event
                    ↓
            CitedText.svelte renders answer with verified quotes in margin
```

**Key invariants:**
- Source identity = first 12 hex chars of SHA-256 (dedupes identical files)
- Letters never reused (A, B, C...) so citations in saved answers stay valid
- Passages never cross section boundaries
- Quote verification: letters+digits only, ellipsis skip limited

---

## 2. Every API Endpoint in `crates/server` + Authentication

### Authentication
```
Token: 64-char hex string from `maddylab_server::new_token()` (or MADDYLAB_TOKEN env)
Delivered: 
  - Bearer header: `Authorization: Bearer <token>`
  - Cookie: `maddylab_session=<sha256("maddylab session " + token)>` (30-day, HttpOnly, SameSite=Strict)
  - URL fragment on desktop: `http://localhost:7478/#token=<token>`
Middleware: `require_token` on all `/api/*` routes (lib.rs:274-292)
```

### API Endpoints (all under `/api`)

| Method | Path | Handler | Purpose |
|--------|------|---------|---------|
| **Settings** |
| GET | `/settings` | `settings::get_settings` | Get settings (keys never sent) |
| PUT | `/settings` | `settings::put_settings` | Update model, keys, search, OCR, server |
| POST | `/settings/test` | `settings::test_model` | Test current model+key |
| GET | `/settings/models?provider=X` | `settings::list_models` | Browse provider's models |
| **Notebooks** |
| GET | `/notebooks` | `notebooks::list_notebooks` | List all notebooks |
| POST | `/notebooks` | `notebooks::create_notebook` | Create notebook |
| GET | `/notebooks/{slug}` | `notebooks::notebook` | Full notebook view + sources |
| PATCH | `/notebooks/{slug}` | `notebooks::rename_notebook` | Rename / change chat style |
| DELETE | `/notebooks/{slug}` | `notebooks::delete_notebook` | Move to `.trash/` |
| GET | `/notebooks/{slug}/search?q=X` | `notebooks::search_notebook` | Hybrid search (passages, notes, chats) |
| GET | `/notebooks/{slug}/bibtex` | `notebooks::export_bibtex` | BibTeX export |
| GET | `/notebooks/{slug}/export` | `notebooks::export_notebook` | ZIP of entire notebook |
| **Sources** |
| POST | `/notebooks/{slug}/sources/file` | `sources::add_files` | Multipart upload (files, folders, zip) |
| POST | `/notebooks/{slug}/sources/url` | `sources::add_url` | Add web page / YouTube / PDF link |
| POST | `/notebooks/{slug}/sources/text` | `sources::add_text` | Paste text |
| PATCH | `/notebooks/{slug}/sources/{id}` | `sources::update_source` | Rename / toggle excluded |
| DELETE | `/notebooks/{slug}/sources/{id}` | `sources::remove_source` | Remove source |
| POST | `/notebooks/{slug}/sources/{id}/reread` | `sources::reread_source` | Re-OCR scanned PDF |
| GET | `/notebooks/{slug}/sources/{id}/file` | `sources::source_file` | Download original file |
| GET | `/notebooks/{slug}/sources/{id}/images/{file}` | `sources::source_image` | Get saved image |
| GET | `/notebooks/{slug}/sources/{id}/passages/{ord}` | `sources::passage` | Passage + neighbors + figures |
| GET | `/notebooks/{slug}/sources/{id}/outline` | `sources::outline` | Section headings with passage ords |
| **Chats / Questions** |
| POST | `/notebooks/{slug}/ask` | `chats::ask_question` | SSE stream: passages → text → cite → done/error |
| GET | `/notebooks/{slug}/chats` | `chats::list_chats` | List conversations |
| GET | `/notebooks/{slug}/chats/{id}` | `chats::chat` | Full conversation history |
| DELETE | `/notebooks/{slug}/chats/{id}` | `chats::delete_chat` | Delete conversation |
| GET | `/notebooks/{slug}/chats/{id}/export` | `chats::export_chat` | Markdown with footnote citations |
| **Notes / Reports** |
| GET | `/notebooks/{slug}/notes` | `notes::list_notes` | List notes |
| POST | `/notebooks/{slug}/notes` | `notes::create_note` | Create note |
| GET | `/notebooks/{slug}/notes/{id}` | `notes::note` | Get note (body + citations) |
| PUT | `/notebooks/{slug}/notes/{id}` | `notes::update_note` | Save note |
| DELETE | `/notebooks/{slug}/notes/{id}` | `notes::delete_note` | Delete note |
| POST | `/notebooks/{slug}/notes/{id}/source` | `notes::note_to_source` | Add note as source |
| POST | `/notebooks/{slug}/reports` | `notes::write_report` | SSE: study-guide/briefing/timeline/faq/custom → note |
| **Guide** |
| GET | `/notebooks/{slug}/guide` | `guide::guide` | Get overview + suggested questions |
| POST | `/notebooks/{slug}/guide` | `guide::write_guide` | Regenerate guide |
| **Research** |
| POST | `/notebooks/{slug}/research` | `research::research` | Model writes queries → search backend → merged results |
| **Studio (Study Material)** |
| GET | `/notebooks/{slug}/studio` | `studio::list_studio` | List study sets |
| POST | `/notebooks/{slug}/studio` | `studio::create_study` | Create flashcards/quiz/mindmap/table/slides/infographic/audio |
| POST | `/notebooks/{slug}/studio/stream` | `studio::create_study_stream` | SSE: stage → thinking → done |
| GET | `/notebooks/{slug}/studio/{id}` | `studio::study_set` | Get study set |
| DELETE | `/notebooks/{slug}/studio/{id}` | `studio::delete_study` | Delete study set |
| PUT | `/notebooks/{slug}/studio/{id}/review` | `studio::review_card` | Flashcard review (SM-2) |
| GET | `/notebooks/{slug}/studio/{id}/pptx` | `studio::slides_pptx` | Export slides as .pptx |
| GET | `/notebooks/{slug}/studio/{id}/audio` | `studio::study_audio` | Get audio overview .ogg |
| POST | `/notebooks/{slug}/studio/{id}/attempts` | `studio::record_attempt` | Record quiz attempt |
| **Library Search** |
| GET | `/search?q=X` | `notebooks::search_library` | Cross-notebook search |
| **Auth** |
| POST | `/login` | `sign_in` | Password → session cookie |

---

## 3. Stripping Heavy Local-Only Parts (for Free Gemini/Groq)

### What You Can Remove / Disable

| Component | What It Does | How to Disable | Savings |
|-----------|--------------|----------------|---------|
| **EmbeddingGemma** (200 MB) | Search by meaning (vector search) | Don't call `embed::download()`; comment out `embed::fill()` in `server/embedding.rs` | ~200 MB download, ~1s/query CPU |
| **PP-OCRv5** (12-32 MB) | OCR for scanned PDFs | Don't call `ocr::download()`; disable `scans::start_reading()` | ~12-32 MB, CPU per PDF |
| **Whisper.cpp** (~150 MB) | Audio/video transcription | Don't call `speech::download_transcriber()`; disable `speech::start_transcriptions()` | ~150 MB, heavy CPU |
| **Kokoro TTS** (163 MB) | Audio overviews (read-aloud) | Don't call `speech::download_voices()`; remove `studio::record_audio()` | ~163 MB, GPU/CPU |
| **PDFium** (vendor/pdfium) | PDF text extraction | Keep — needed for PDFs (but you could use `pdf-extract` crate instead) | Required for PDFs |
| **ONNX Runtime** | Runs all local models | Remove from `Cargo.toml` if all above removed | ~50 MB |

### Minimal Build for Cloud-Only (Gemini/Groq)

**In `crates/core/Cargo.toml` - remove these dependencies:**
```toml
# Remove or comment out:
# fastembed = { version = "0.3", features = ["onnx"] }     # EmbeddingGemma
# loqui_kokoro = "0.2"                                     # Kokoro TTS
# loqui_g2p = "0.2"                                        # Grapheme-to-phoneme
# opus_pure = "0.1"                                        # Opus encoding
# whisper-rs = { version = "0.7", features = ["full"] }    # Whisper
# ort = { version = "1.19", features = ["load-dynamic"] }  # ONNX Runtime
# pdfium-render = { version = "0.9", features = ["pdfium-sys"] } # PDFium (or use pdf-extract instead)
```

**In `crates/server/src/embedding.rs`:**
```rust
// Comment out the embedding background job entirely
pub fn start_embedding(_state: &AppState, _view: &NotebookView) {
    // Disabled for cloud-only mode
}
```

**In `crates/server/src/scans.rs`:**
```rust
pub fn start_reading(_state: &AppState, _view: &NotebookView) {
    // Disabled - no OCR
}
```

**In `crates/server/src/speech.rs`:**
```rust
pub fn start_transcriptions(_state: &AppState, _view: &NotebookView) {
    // Disabled - no transcription
}
pub async fn record_audio(_state: AppState, _slug: String, _id: String) {
    // Disabled - no audio overviews
}
```

**In `crates/core/src/notebook/add.rs`:**
- Remove `SourceKind::Audio` from `check_file()` 
- Remove audio handling from `add_bytes()`

**In `crates/core/src/settings.rs`:**
- Remove `OcrScript` setting (or keep but it won't do anything)

**In `ui/src/lib/api.ts`:**
- Remove `StudyKind::Audio` and `AudioFormat` types
- Remove `studyAudio` API call

**In `ui/src/routes/n/[slug]/studio/` components:**
- Hide audio overview UI

### What Still Works (Cloud-Only)
✅ PDF text extraction (via PDFium or `pdf-extract`)  
✅ Web page / YouTube caption ingestion  
✅ Word / EPUB / Markdown / text  
✅ Keyword search (SQLite FTS5 / BM25) — **works immediately, no model needed**  
✅ All LLM features: answers, reports, study material (flashcards, quizzes, mind maps, tables, slides, infographics)  
✅ Deep search (model picks sections from outline)  
✅ Citation verification  
✅ Export (Markdown, BibTeX, ZIP, PPTX)  
✅ Cross-notebook search  

### What Breaks (Expected)
❌ Search by meaning (semantic/vector search) — falls back to keyword-only  
❌ Scanned PDF OCR — scanned PDFs become unreadable  
❌ Audio/video transcription — audio files can't be added  
❌ Audio overviews — study sets can't generate audio  
❌ Read-aloud (Kokoro) — no TTS  

---

## 4. Step-by-Step Plan: Google Docs + Image Search + Email + Mobile API

### Phase 1: Google Docs Ingestion

**1.1 Add Google Drive API client to `crates/core/src/web.rs` or new `gdocs.rs`**
```rust
// New file: crates/core/src/gdocs.rs
use reqwest::Client;
use serde::{Deserialize, Serialize};

const GOOGLE_DOCS_EXPORT: &str = "https://docs.googleapis.com/v1/documents/{id}:export";
const GOOGLE_DRIVE_FILES: &str = "https://www.googleapis.com/drive/v3/files";

#[derive(Deserialize)]
pub struct GDocExport { pub content: String, pub mime_type: String }

pub async fn fetch_gdoc(client: &Client, access_token: &str, doc_id: &str) -> Result<Page> {
    let url = GOOGLE_DOCS_EXPORT.replace("{id}", doc_id);
    let resp = client.get(&url)
        .bearer_auth(access_token)
        .query(&[("mimeType", "text/markdown")]) // or text/plain
        .send().await?.error_for_status()?;
    let export: GDocExport = resp.json().await?;
    Ok(Page { content_type: "text/markdown".into(), bytes: export.content.into_bytes(), transcript: None })
}

pub async fn list_gdocs(client: &Client, access_token: &str, query: &str) -> Result<Vec<GDocFile>> {
    // Drive API: q="mimeType='application/vnd.google-apps.document' and name contains '...'"
}
```

**1.2 Add OAuth flow to Settings**
- `crates/core/src/settings.rs`: Add `google_oauth_token`, `google_refresh_token`, `google_client_id`, `google_client_secret`
- `crates/server/src/settings.rs`: Add endpoints to save/test Google credentials
- `ui/src/routes/settings/+page.svelte`: Add "Connect Google Drive" button → OAuth popup

**1.3 Add "Add Google Doc" to UI**
- `ui/src/lib/components/AddSources.svelte`: New tab "Google Docs"
- Shows file picker (search Drive API) or paste doc URL
- Calls new endpoint: `POST /api/notebooks/{slug}/sources/gdoc { doc_id }`

**1.4 Server endpoint**
```rust
// crates/server/src/sources.rs
#[derive(Deserialize)]
pub struct NewGDoc { doc_id: String }

pub async fn add_gdoc(State(state), UrlPath(slug), Body(body)) {
    // 1. Get valid access token (refresh if needed)
    // 2. Fetch doc as markdown via gdocs::fetch_gdoc()
    // 3. nb.add_web_page() with the markdown content
    // 4. Return NotebookView
}
```

---

### Phase 2: Image Search

**2.1 Extend `crates/core/src/search.rs`**
```rust
pub struct ImageSearchSettings {
    pub backend: ImageBackend,  // google, bing, duckduckgo, searxng
    pub api_key: Option<String>,
    pub cx: Option<String>,      // Google Custom Search CX
}

pub async fn search_images(settings: &Settings, query: &str, limit: usize) -> Result<Vec<ImageHit>> {
    // Use Google Custom Search API: https://customsearch.googleapis.com/customsearch/v1
    // Or Bing Image Search, or DuckDuckGo HTML scrape
}

#[derive(Serialize)]
pub struct ImageHit {
    pub url: String,
    pub thumbnail: String,
    pub width: u32,
    pub height: u32,
    pub source: String,  // domain
}
```

**2.2 Add to research flow**
- `crates/server/src/research.rs`: New endpoint `POST /notebooks/{slug}/imagesearch { query }`
- Model can call this as a tool (add to `ask::prompt` system prompt)

**2.3 UI: Image picker in "Add Sources"**
- `ui/src/lib/components/AddSources.svelte`: New "Image Search" tab
- Grid of thumbnails, click to add → downloads image → `add_file()`

---

### Phase 3: Email Delivery

**3.1 Add email module: `crates/core/src/email.rs`**
```rust
use lettre::{Message, SmtpTransport, Transport};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct EmailConfig {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub username: String,
    pub password: String,
    pub from: String,
}

pub async fn send_email(config: &EmailConfig, to: &str, subject: &str, body: &str) -> Result<()> {
    let email = Message::builder()
        .from(config.from.parse().unwrap())
        .to(to.parse().unwrap())
        .subject(subject)
        .body(body.to_string())
        .unwrap();
    let mailer = SmtpTransport::relay(&config.smtp_host)?
        .port(config.smtp_port)
        .credentials(Credentials::new(config.username.clone(), config.password.clone()))
        .build();
    mailer.send(&email).map_err(|e| Error::Http(e.to_string()))?;
    Ok(())
}
```

**3.2 Add to Settings**
- `crates/core/src/settings.rs`: Add `EmailConfig` field
- `crates/server/src/settings.rs`: Save/test email config endpoint

**3.3 Delivery endpoints**
```rust
// crates/server/src/chats.rs or new delivery.rs
#[derive(Deserialize)]
pub struct EmailDelivery { to: String, chat_id: String, format: EmailFormat }

#[derive(Deserialize)]
pub enum EmailFormat { Markdown, Html, Plain }

pub async fn email_chat(State(state), UrlPath(slug), Body(body)) {
    let chat = read_chat(&nb, &body.chat_id)?;
    let formatted = match body.format {
        EmailFormat::Markdown => export::chat_markdown(&nb, &chat),
        EmailFormat::Html => export::chat_html(&nb, &chat), // new function
        EmailFormat::Plain => export::chat_plain(&nb, &chat), // new function
    };
    let config = state.settings().email_config.ok_or(...)?;
    send_email(&config, &body.to, &format!("MaddyLab: {}", chat[0].question), &formatted).await?;
    Ok(Json(()))
}
```

**3.4 Scheduled digests (optional)**
- Background job: `cron` crate or `tokio-cron-scheduler`
- Daily/weekly email of new notes, guides, or unread conversations

---

### Phase 4: Mobile-Friendly API

**4.1 Current API is already mobile-usable** — it's REST + SSE, works on any device. But improvements:

**4.2 Add API versioning & OpenAPI spec**
```rust
// crates/server/src/lib.rs
let api = Router::new()
    .nest("/v1", v1_router())  // versioned
    .route("/openapi.json", get(openapi_spec));
```

**4.3 Add push notifications (for mobile apps)**
```rust
// New: crates/server/src/push.rs
#[derive(Deserialize)]
pub struct PushSubscription { endpoint: String, keys: PushKeys }

pub async fn subscribe_push(State(state), UrlPath(slug), Body(sub)) {
    // Save subscription to notebook.toml or separate file
    // Use web-push crate to send notifications
}
```

**4.4 Optimize for mobile bandwidth**
- Add `?compact=true` to notebook endpoint: omits full source text, only metadata
- Add `?fields=sources,chats` sparse fieldsets
- Compress SSE with `Content-Encoding: gzip` (axum `CompressionLayer`)
- Add `/api/v1/notebooks/{slug}/sync?since=<timestamp>` for incremental sync

**4.5 Offline-first support (for PWA/Android)**
- Export/import notebook as ZIP (already exists: `export_notebook`)
- Add `/api/v1/notebooks/import` multipart endpoint
- Service worker in UI: cache `ui/build/` assets, cache API GET responses

**4.6 Mobile-specific endpoints**
```rust
// Lightweight endpoints for mobile apps
GET  /api/v1/notebooks/{slug}/summary     // title, source count, last updated
GET  /api/v1/notebooks/{slug}/recent      // last 5 chats + last 3 notes
POST /api/v1/notebooks/{slug}/quick-ask   // question only, returns answer JSON (no SSE)
GET  /api/v1/search?q=X&scope=all         // unified search across everything
```

---

### Implementation Order (Recommended)

| Week | Task | Files to Touch |
|------|------|----------------|
| 1 | Google Docs: OAuth + fetch + endpoint | `gdocs.rs`, `settings.rs`, `sources.rs`, `AddSources.svelte` |
| 2 | Image Search: backend + UI picker | `search.rs`, `research.rs`, `AddSources.svelte` |
| 3 | Email: config + send + chat delivery | `email.rs`, `settings.rs`, `chats.rs`, `export.rs` |
| 4 | Mobile API: versioning, compact, sync, OpenAPI | `lib.rs`, `notebooks.rs`, `chats.rs`, `openapi.rs` |

---

### Minimal Diff to Start (Google Docs Only)

```bash
# 1. Add google-api-client to Cargo.toml
# 2. Create crates/core/src/gdocs.rs
# 3. Add google_oauth fields to Settings (core + server)
# 4. Add POST /notebooks/{slug}/sources/gdoc to sources.rs + router
# 5. Add "Google Docs" tab to AddSources.svelte calling the new endpoint
```