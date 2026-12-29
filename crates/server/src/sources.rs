//! Sources: adding files, links and text, switching them on and off, and reading them back.

use std::collections::HashSet;
use std::sync::PoisonError;

use axum::Json;
use axum::extract::{Multipart, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use maddylab_core::ask::Citation;
use maddylab_core::index::Index;
use maddylab_core::notebook::{self, Notebook, SourceKind};
use maddylab_core::{gdocs, search, web, youtube, zipdoc};
use serde::{Deserialize, Serialize};

#[cfg(feature = "local-models")]
use crate::jobs::Progress;
use crate::notebooks::{
    NotebookView, add_noting_duplicate, notebook_view, notebook_view_fast, start_indexing,
};
#[cfg(feature = "local-models")]
use crate::speech::start_transcriptions;
use crate::{ApiError, ApiResult, AppState, Body, blocking, detached, notebook_dir, too_large};

#[derive(Deserialize)]
pub(crate) struct SourceUpdate {
    title: Option<String>,
    /// Leave the source out of answers and study material.
    excluded: Option<bool>,
}

pub(crate) async fn update_source(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
    Body(body): Body<SourceUpdate>,
) -> ApiResult<Json<NotebookView>> {
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let lock = state.lock_for(&slug);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut nb = Notebook::open(&dir)?;
        if let Some(title) = &body.title {
            nb.rename_source(&id, title)?;
        }
        if let Some(excluded) = body.excluded {
            nb.set_excluded(&id, excluded)?;
        }
        notebook_view(&state, slug).map(Json)
    })
    .await
}

pub(crate) async fn remove_source(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<Json<NotebookView>> {
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let lock = state.lock_for(&slug);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        Notebook::open(&dir)?.remove_source(&id)?;
        notebook_view(&state, slug).map(Json)
    })
    .await
}

/// Re-reads a scanned PDF using the currently selected OCR script in Settings.
pub(crate) async fn reread_source(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<Json<NotebookView>> {
    blocking(move || {
        #[cfg(not(feature = "local-models"))]
        {
            let _ = (state, slug, id);
            Err(ApiError(
                StatusCode::BAD_REQUEST,
                "OCR is disabled in this build, so a scanned PDF can't be read again.".into(),
            ))
        }
        #[cfg(feature = "local-models")]
        {
            let dir = notebook_dir(&state.library, &slug)?;
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let nb = Notebook::open(&dir)?;
            let Some(source) = nb.source(&id) else {
                return Err(ApiError(
                    StatusCode::NOT_FOUND,
                    "No source with that id.".into(),
                ));
            };
            if source.kind != SourceKind::Pdf {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "Only scanned PDFs can be re-read with OCR.".into(),
                ));
            }
            // A read under way would finish after the new one starts and put its
            // text, in the script it began with, in place of the new one's.
            let key = format!("{slug}/sources/{id}");
            if state
                .job(&key)
                .is_some_and(|job| !matches!(job, Progress::Failed { .. }))
            {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "This scan is still being read. Read it again once that is done.".into(),
                ));
            }
            for path in [nb.ocr_path(source), nb.ocr_failure_path(source)] {
                match std::fs::remove_file(path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(maddylab_core::Error::from(e).into());
                    }
                    _ => {}
                }
            }
            let mut index = Index::open(&nb.index_path())?;
            index.remove(&source.id)?;
            state.finish_job(&key);
            notebook_view(&state, slug).map(Json)
        }
    })
    .await
}

pub(crate) async fn add_files(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    mut form: Multipart,
) -> ApiResult<Json<NotebookView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let bad_upload = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return too_large();
        }
        ApiError(
            StatusCode::BAD_REQUEST,
            format!("The upload broke off: {e}"),
        )
    };
    // A `folder` field names the folder the files after it were dropped in.
    let mut folder = String::new();
    let mut files = Vec::new();
    while let Some(field) = form.next_field().await.map_err(bad_upload)? {
        if field.name() == Some("folder") {
            folder = field.text().await.map_err(bad_upload)?;
            continue;
        }
        let name = field.file_name().unwrap_or("Untitled").to_string();
        let bytes = field.bytes().await.map_err(bad_upload)?;
        files.push((folder.clone(), name, bytes));
    }
    let is_zip = |name: &str| {
        std::path::Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    };
    detached(async move {
        let view = blocking({
            let state = state.clone();
            move || {
                for (_, name, bytes) in &files {
                    if !is_zip(name) {
                        notebook::check_file(name, bytes)?;
                    }
                }
                let lock = state.lock_for(&slug);
                let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                let mut nb = Notebook::open(&dir)?;
                let mut already = Vec::new();
                let mut skipped = Vec::new();
                for (folder, name, bytes) in &files {
                    if is_zip(name) {
                        let report = nb.add_zip(bytes)?;
                        already.extend(report.already);
                        skipped.extend(report.skipped);
                    } else {
                        add_noting_duplicate(&mut nb, &mut already, |nb| {
                            nb.add_named_in(folder, name, bytes)
                        })?;
                    }
                }
                let total_bytes: usize = files.iter().map(|(_, _, b)| b.len()).sum();
                let large_upload = total_bytes > 2 * 1024 * 1024;
                if large_upload {
                    let (mut view, _) = notebook_view_fast(&state, slug.clone())?;
                    view.already = already;
                    view.skipped = skipped;
                    Ok((view, true))
                } else {
                    Ok((
                        NotebookView {
                            already,
                            skipped,
                            ..notebook_view(&state, slug)?
                        },
                        false,
                    ))
                }
            }
        })
        .await?;
        let (view, needs_index) = view;
        if needs_index {
            start_indexing(state.clone(), view.slug.clone());
        }
        #[cfg(feature = "local-models")]
        start_transcriptions(&state, &view);
        Ok(Json(view))
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct NewUrl {
    url: String,
}

pub(crate) async fn add_url(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<NewUrl>,
) -> ApiResult<Json<NotebookView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let url = body.url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Links need to start with http:// or https://.".into(),
        ));
    }
    if let Some(list_id) = youtube::playlist_id(&url) {
        let known: HashSet<String> = Notebook::open(&dir)?
            .sources
            .into_iter()
            .filter_map(|source| source.url)
            .collect();
        return detached(async move {
            let playlist = youtube::playlist(&list_id).await?;
            let mut skipped = Vec::new();
            if playlist.cut_short {
                skipped.push(format!(
                    "the videos after the first {} (YouTube's playlist page couldn't be read)",
                    playlist.videos.len()
                ));
            }
            // Only the videos the notebook lacks are fetched, so adding a
            // playlist again costs one request, not one for each video.
            let (present, missing): (Vec<String>, Vec<String>) = playlist
                .videos
                .into_iter()
                .partition(|video| known.contains(video));
            let mut fetched = Vec::new();
            for video_url in missing {
                match web::fetch(&video_url, state.reach).await {
                    Ok(page) => fetched.push((video_url, page)),
                    Err(e) => skipped.push(format!("{video_url} ({e})")),
                }
            }
            if fetched.is_empty() && present.is_empty() {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    skipped
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| "No videos in this playlist could be added.".into()),
                ));
            }
            blocking(move || {
                let lock = state.lock_for(&slug);
                let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                let mut nb = Notebook::open(&dir)?;
                let mut already: Vec<String> = present
                    .iter()
                    .filter_map(|video| nb.source_with_url(video))
                    .map(|source| source.letter.clone())
                    .collect();
                for (video_url, page) in &fetched {
                    if let Some(existing) = nb.source_with_url(video_url) {
                        already.push(existing.letter.clone());
                    } else if let Err(e) = add_noting_duplicate(&mut nb, &mut already, |nb| {
                        nb.add_web_page(video_url, page)
                    }) {
                        skipped.push(format!("{video_url} ({})", e.1));
                    }
                }
                Ok(Json(NotebookView {
                    already,
                    skipped,
                    ..notebook_view(&state, slug)?
                }))
            })
            .await
        })
        .await;
    }
    let known = Notebook::open(&dir)?.source_with_url(&url).is_some();
    detached(async move {
        // Fetched before taking the lock, so a slow site doesn't block the notebook.
        let page = if known {
            None
        } else {
            Some(web::fetch(&url, state.reach).await?)
        };
        // The page's pictures are saved before its first index sync, which is
        // the only time its figures are read.
        let (page, images) = match page {
            Some(page) => {
                let page_url = url.clone();
                let (page, srcs) = tokio::task::spawn_blocking(move || {
                    let srcs = web::figure_sources(&page, &page_url);
                    (page, srcs)
                })
                .await
                .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
                let images = web::fetch_images(&srcs, &url, state.reach).await;
                (Some(page), images)
            }
            None => (None, Vec::new()),
        };
        blocking(move || {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let mut nb = Notebook::open(&dir)?;
            let mut already = Vec::new();
            match (&page, nb.source_with_url(&url)) {
                (_, Some(existing)) => already.push(existing.letter.clone()),
                (Some(page), None) => {
                    add_noting_duplicate(&mut nb, &mut already, |nb| nb.add_web_page(&url, page))?;
                    if let Some(source) = nb.source_with_url(&url) {
                        for (src, ext, bytes) in &images {
                            nb.save_image(source, src, ext, bytes)?;
                        }
                    }
                }
                // The link was a source when this request began, so its page
                // wasn't fetched, and the source has since been removed.
                (None, None) => {
                    return Err(ApiError(
                        StatusCode::CONFLICT,
                        "That source was removed while the link was being added. Add the link again."
                            .into(),
                    ));
                }
            }
            Ok(Json(NotebookView {
                already,
                ..notebook_view(&state, slug)?
            }))
        })
        .await
    })
    .await
}

/// The most a picture may weigh. `web::fetch` bounds the page at 200 MB, which
/// is far more than a picture needs; the handler refuses the rest before
/// anything is saved.
const IMAGE_BYTES_MAX: usize = 15 * 1024 * 1024;

#[derive(Deserialize)]
pub(crate) struct NewImage {
    image_url: String,
    #[serde(default)]
    page_url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    alt: String,
    #[serde(default)]
    license: String,
}

#[derive(Deserialize)]
pub(crate) struct ImageSearchQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    license: String,
}

#[derive(Serialize)]
pub(crate) struct ImageHitView {
    #[serde(flatten)]
    hit: search::ImageHit,
    already: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct ImageSearchView {
    images: Vec<ImageHitView>,
}

pub(crate) async fn search_images(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Query(query): Query<ImageSearchQuery>,
) -> ApiResult<Json<ImageSearchView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let query_text = query.q.trim().to_string();
    if query_text.is_empty() {
        return Ok(Json(ImageSearchView { images: Vec::new() }));
    }
    let nb = blocking(move || Ok(Notebook::open(&dir)?)).await?;
    let settings = state.settings().clone();
    let hits = search::search_images(&settings, &query_text, search::IMAGE_LIMIT).await?;
    let license = query.license.trim().to_string();
    let images = hits
        .into_iter()
        .filter(|hit| license.is_empty() || hit.license.as_deref() == Some(license.as_str()))
        .map(|hit| ImageHitView {
            already: nb
                .source_with_url(&hit.image_url)
                .map(|source| source.letter.clone()),
            hit,
        })
        .collect();
    Ok(Json(ImageSearchView { images }))
}

pub(crate) async fn add_image(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<NewImage>,
) -> ApiResult<Json<NotebookView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let image_url = body.image_url.trim().to_string();
    if !web::is_web_address(&image_url) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Picture links need to start with http:// or https://.".into(),
        ));
    }

    // A picture already here answers without downloading it again.
    let known = Notebook::open(&dir)?
        .source_with_url(&image_url)
        .map(|source| source.letter.clone());
    if let Some(letter) = known {
        return blocking(move || {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(Json(NotebookView {
                already: vec![letter],
                ..notebook_view(&state, slug)?
            }))
        })
        .await;
    }

    // Fetched before the lock is taken, so a slow host doesn't stall the
    // notebook. `web::fetch` is the SSRF boundary: the host is checked as it
    // resolves, and redirects are checked as they come.
    let page = web::fetch(&image_url, state.reach)
        .await
        .map_err(|e| match e {
            maddylab_core::Error::Http(_) => ApiError(
                StatusCode::BAD_REQUEST,
                format!("That picture couldn't be fetched: {e}"),
            ),
            e => e.into(),
        })?;
    if page.bytes.len() > IMAGE_BYTES_MAX {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            format!(
                "That picture is larger than {} MB, the most MaddyLab saves.",
                IMAGE_BYTES_MAX >> 20
            ),
        ));
    }
    let declared = page
        .content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    if declared == "image/svg+xml" {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "SVG pictures can carry scripts, so MaddyLab doesn't save them. Choose a JPEG, PNG, GIF, WebP or AVIF picture.".into(),
        ));
    }
    let Some((ext, _, _)) = zipdoc::picture_kind(&page.bytes) else {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "That link isn't a picture MaddyLab can save. It reads JPEG, PNG, GIF, WebP and AVIF pictures.".into(),
        ));
    };
    let expected = match ext {
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "That picture's format is unknown.".into(),
            ));
        }
    };
    if declared.starts_with("image/") && declared != expected {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            format!(
                "The link says it holds a {declared} file, but the picture inside is {expected}."
            ),
        ));
    }

    let title = match body.title.trim() {
        "" => "Picture".to_string(),
        title => title.to_string(),
    };
    let alt = match body.alt.trim() {
        "" => title.clone(),
        alt => alt.replace(['[', ']'], " "),
    };
    let page_url = body.page_url.trim();
    let license = match body.license.trim() {
        "" => "unknown".to_string(),
        license => license.to_string(),
    };
    // The picture's own address is the source's URL, so adding it again finds
    // this source even though the date below changes.
    let mut markdown = format!("![{alt}]({image_url})");
    if !page_url.is_empty() {
        markdown.push_str(&format!("\nSource: {page_url}"));
    }
    markdown.push_str(&format!("\nLicense: {license}\nRetrieved: {}\n", today()));

    blocking(move || {
        let lock = state.lock_for(&slug);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut nb = Notebook::open(&dir)?;
        let mut already = Vec::new();
        let before = nb.sources.len();
        let source = nb.add_markdown(&image_url, &title, &markdown)?;
        if nb.sources.len() == before {
            already.push(source.letter.clone());
        }
        nb.save_image(&source, &image_url, ext, &page.bytes)?;
        Ok(Json(NotebookView {
            already,
            ..notebook_view(&state, slug)?
        }))
    })
    .await
}

/// The day in `YYYY-MM-DD`, for the `Retrieved:` line of a picture's source.
fn today() -> String {
    let (year, month, day) = civil_from_days((crate::unix_now() / 86_400) as i64);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Days since 1970-01-01 as a calendar date, by Howard Hinnant's algorithm.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[derive(Deserialize)]
pub(crate) struct NewGDoc {
    url: Option<String>,
    id: Option<String>,
}

pub(crate) async fn add_gdoc(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<NewGDoc>,
) -> ApiResult<Json<NotebookView>> {
    add_gdoc_from(state, slug, body, None).await
}

/// `base` names a Drive-compatible address for tests; `None` is Google.
async fn add_gdoc_from(
    state: AppState,
    slug: String,
    body: NewGDoc,
    base: Option<&str>,
) -> ApiResult<Json<NotebookView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let id = body
        .id
        .as_deref()
        .and_then(gdocs::document_id)
        .or_else(|| body.url.as_deref().and_then(gdocs::document_id))
        .ok_or_else(|| {
            ApiError(
                StatusCode::BAD_REQUEST,
                "Give the link to a Google Doc, or its id.".into(),
            )
        })?
        .to_string();
    let url = gdocs::doc_url(&id);

    // A Doc already here answers without Drive, so the link and the id find
    // the same source even when the connection has since lapsed.
    let known = Notebook::open(&dir)?
        .source_with_url(&url)
        .map(|source| source.letter.clone());
    if let Some(letter) = known {
        return blocking(move || {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(Json(NotebookView {
                already: vec![letter],
                ..notebook_view(&state, slug)?
            }))
        })
        .await;
    }

    let token = crate::google::access_token(&state).await?;
    let key = format!("{slug}/gdoc");
    let base = base.map(str::to_string);
    state
        .clone()
        .tracked(
            &key,
            "Adding the Google Doc",
            detached(async move {
                let drive = match base.as_deref() {
                    Some(base) => gdocs::Drive::at(base, &token),
                    None => gdocs::Drive::new(&token),
                };
                // Name and text come before the lock, so Drive's pace doesn't stall
                // the notebook.
                let doc = drive.file(&id).await?;
                let text = drive.export(&id).await?;
                blocking(move || {
                    let lock = state.lock_for(&slug);
                    let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
                    let mut nb = Notebook::open(&dir)?;
                    let mut already = Vec::new();
                    let before = nb.sources.len();
                    let title = if doc.name.trim().is_empty() {
                        "Google Doc"
                    } else {
                        doc.name.trim()
                    };
                    let source = nb.add_markdown(&url, title, &text)?;
                    if nb.sources.len() == before {
                        already.push(source.letter);
                    }
                    Ok(Json(NotebookView {
                        already,
                        ..notebook_view(&state, slug)?
                    }))
                })
                .await
            }),
        )
        .await
}

/// A Google Doc as Add Sources lists it.
#[derive(Serialize)]
pub(crate) struct GDocView {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified_time: Option<String>,
    /// The address the source is stored under, so adding it finds the same
    /// source however the Doc was reached.
    url: String,
    /// Letter of the source when the notebook already has this Doc.
    #[serde(skip_serializing_if = "Option::is_none")]
    already: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct GDocList {
    docs: Vec<GDocView>,
}

#[derive(Deserialize)]
pub(crate) struct GDocQuery {
    #[serde(default)]
    q: String,
}

pub(crate) async fn search_gdocs(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Query(query): Query<GDocQuery>,
) -> ApiResult<Json<GDocList>> {
    search_gdocs_from(state, slug, query.q, None).await
}

/// Finds Docs by name. `base` names a Drive-compatible address for tests.
async fn search_gdocs_from(
    state: AppState,
    slug: String,
    query: String,
    base: Option<&str>,
) -> ApiResult<Json<GDocList>> {
    let dir = notebook_dir(&state.library, &slug)?;
    let query = query.trim();
    if query.is_empty() {
        return Ok(Json(GDocList { docs: Vec::new() }));
    }
    let token = crate::google::access_token(&state).await?;
    let base = base.map(str::to_string);
    let docs = match base.as_deref() {
        Some(base) => gdocs::Drive::at(base, &token).search(query).await?,
        None => gdocs::Drive::new(&token).search(query).await?,
    };
    blocking(move || {
        let nb = Notebook::open(&dir)?;
        let docs = docs
            .into_iter()
            .map(|doc| {
                let url = gdocs::doc_url(&doc.id);
                let already = nb.source_with_url(&url).map(|source| source.letter.clone());
                GDocView {
                    id: doc.id,
                    name: doc.name,
                    modified_time: doc.modified_time,
                    url,
                    already,
                }
            })
            .collect();
        Ok(Json(GDocList { docs }))
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct NewText {
    title: String,
    text: String,
}

pub(crate) async fn add_text(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<NewText>,
) -> ApiResult<Json<NotebookView>> {
    let dir = notebook_dir(&state.library, &slug)?;
    if body.text.trim().is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Paste some text to add.".into(),
        ));
    }
    blocking(move || {
        let lock = state.lock_for(&slug);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut nb = Notebook::open(&dir)?;
        let title = if body.title.trim().is_empty() {
            "Pasted text"
        } else {
            body.title.trim()
        };
        let mut already = Vec::new();
        add_noting_duplicate(&mut nb, &mut already, |nb| nb.add_text(title, &body.text))?;
        Ok(Json(NotebookView {
            already,
            ..notebook_view(&state, slug)?
        }))
    })
    .await
}

#[derive(Serialize)]
pub(crate) struct HeadingView {
    title: String,
    depth: u8,
    /// First passage of the section.
    ord: u32,
}

pub(crate) async fn outline(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<axum::Json<Vec<HeadingView>>> {
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let nb = Notebook::open(&dir)?;
        let index = Index::open(&nb.index_path())?;
        let headings = index
            .section_chunks(&id)?
            .into_iter()
            .map(|(s, ord)| HeadingView {
                title: s.title,
                depth: s.depth,
                ord,
            })
            .collect();
        Ok(axum::Json(headings))
    })
    .await
}

#[derive(Serialize)]
pub(crate) struct PassageView {
    section: String,
    page_start: Option<u32>,
    page_end: Option<u32>,
    text: String,
    /// Neighboring chunks in the same section, for reading context.
    before: Option<String>,
    after: Option<String>,
    figures: Vec<FigureView>,
}

/// A picture from a source, served by `source_image`.
#[derive(Serialize)]
pub(crate) struct FigureView {
    file: String,
    caption: String,
    width: u32,
    height: u32,
    /// Where it stands in a passage's text, in UTF-16 units as browsers
    /// count; set for pictures shown inside a passage.
    #[serde(skip_serializing_if = "Option::is_none")]
    at: Option<usize>,
    /// Index of the answer's citation whose passage holds it; set for
    /// pictures shown under an answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    citation: Option<usize>,
}

/// Most pictures shown under one answer.
const ANSWER_FIGURES: usize = 4;

/// The pictures in an answer's verified passages, a few at most, each once.
pub(crate) fn cited_figures(index: &Index, citations: &[Citation]) -> ApiResult<Vec<FigureView>> {
    let mut out: Vec<FigureView> = Vec::new();
    for (i, c) in citations.iter().enumerate() {
        let Some(source_id) = c.source_id.as_deref().filter(|_| c.verified) else {
            continue;
        };
        let Some(ord) = c.label.get(c.letter.len()..).and_then(|o| o.parse().ok()) else {
            continue;
        };
        let Some(row) = index.chunk(source_id, ord)? else {
            continue;
        };
        for f in index.figures_between(source_id, row.start, row.start + row.text.len())? {
            if out.len() == ANSWER_FIGURES {
                return Ok(out);
            }
            // Files are named by the picture's address, so a name is one picture.
            if !out.iter().any(|o| o.file == f.file) {
                out.push(FigureView {
                    file: f.file,
                    caption: f.caption,
                    width: f.width,
                    height: f.height,
                    at: None,
                    citation: Some(i),
                });
            }
        }
    }
    Ok(out)
}

pub(crate) async fn passage(
    State(state): State<AppState>,
    UrlPath((slug, id, ord)): UrlPath<(String, String, String)>,
) -> ApiResult<axum::Json<PassageView>> {
    let ord: u32 = ord.parse().map_err(|_| {
        ApiError(
            StatusCode::BAD_REQUEST,
            format!("\"{ord}\" isn't a passage number."),
        )
    })?;
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let nb = Notebook::open(&dir)?;
        let index = Index::open(&nb.index_path())?;
        let Some(row) = index.chunk(&id, ord)? else {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                "That passage isn't in the index.".into(),
            ));
        };
        let neighbor = |ord: Option<u32>| -> ApiResult<Option<String>> {
            Ok(match ord {
                Some(o) => index
                    .chunk(&id, o)?
                    .filter(|n| n.section == row.section)
                    .map(|n| n.text),
                None => None,
            })
        };
        let figures = index
            .figures_between(&id, row.start, row.start + row.text.len())?
            .into_iter()
            .filter_map(|f| {
                let at = row.text.get(..f.start - row.start)?.encode_utf16().count();
                Some(FigureView {
                    file: f.file,
                    caption: f.caption,
                    width: f.width,
                    height: f.height,
                    at: Some(at),
                    citation: None,
                })
            })
            .collect();
        Ok(axum::Json(PassageView {
            before: neighbor(ord.checked_sub(1))?,
            after: neighbor(ord.checked_add(1))?,
            figures,
            section: row.section,
            page_start: row.page_start,
            page_end: row.page_end,
            text: row.text,
        }))
    })
    .await
}

pub(crate) async fn source_file(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let nb = Notebook::open(&dir)?;
        let Some(source) = nb.source(&id) else {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                "No source with that id.".into(),
            ));
        };
        let bytes = std::fs::read(nb.source_path(source)).map_err(maddylab_core::Error::from)?;
        let content_type = match source.kind {
            SourceKind::Pdf => "application/pdf",
            // Saved web pages are untrusted HTML; never render them in this origin.
            SourceKind::Markdown | SourceKind::Text | SourceKind::Web | SourceKind::Youtube => {
                "text/plain; charset=utf-8"
            }
            SourceKind::Docx => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            SourceKind::Epub => "application/epub+zip",
            SourceKind::Audio => match source.file.rsplit('.').next().unwrap_or_default() {
                "mp3" => "audio/mpeg",
                "m4a" | "aac" => "audio/mp4",
                "wav" => "audio/wav",
                "flac" => "audio/flac",
                "webm" => "audio/webm",
                "mp4" | "m4v" => "video/mp4",
                "mov" => "video/quicktime",
                "mkv" => "video/x-matroska",
                _ => "audio/ogg",
            },
        };
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
        Ok((headers, bytes).into_response())
    })
    .await
}

/// A picture saved beside a web page. Names are hashes with a picture
/// extension, so a request can't reach other files.
pub(crate) async fn source_image(
    State(state): State<AppState>,
    UrlPath((slug, id, file)): UrlPath<(String, String, String)>,
) -> ApiResult<Response> {
    let content_type = file
        .split_once('.')
        .filter(|(stem, _)| stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|(_, ext)| match ext {
            "jpg" => Some("image/jpeg"),
            "png" => Some("image/png"),
            "gif" => Some("image/gif"),
            "webp" => Some("image/webp"),
            "avif" => Some("image/avif"),
            _ => None,
        })
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No such picture.".into()))?;
    blocking(move || {
        let dir = notebook_dir(&state.library, &slug)?;
        let nb = Notebook::open(&dir)?;
        let source = nb
            .source(&id)
            .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "No source with that id.".into()))?;
        let bytes = std::fs::read(nb.images_dir(source).join(&file))
            .map_err(|_| ApiError(StatusCode::NOT_FOUND, "No such picture.".into()))?;
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        headers.insert(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        );
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox"),
        );
        Ok((headers, bytes).into_response())
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::tests::{test_state, test_state_with_reach};

    #[cfg(feature = "local-models")]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_scan_still_being_read_is_not_read_again() {
        let (state, library) = test_state("reread-busy");
        let mut nb = Notebook::open_or_create(&library.join("scans"), "Scans").unwrap();
        let source = nb.add_text("In place of a scan", "Some text.").unwrap();
        nb.sources[0].kind = SourceKind::Pdf;
        nb.save().unwrap();
        std::fs::write(nb.ocr_path(&source), "Text read so far.").unwrap();
        let key = format!("scans/sources/{}", source.id);
        assert!(state.claim_job(&key));

        let refused = reread_source(
            State(state.clone()),
            UrlPath(("scans".to_string(), source.id.clone())),
        )
        .await;
        assert_eq!(refused.err().map(|e| e.0), Some(StatusCode::CONFLICT));
        assert!(nb.ocr_path(&source).exists(), "the text in hand is kept");
        assert!(
            state.job(&key).is_some(),
            "the read under way keeps its place"
        );
    }

    #[cfg(not(feature = "local-models"))]
    #[tokio::test(flavor = "multi_thread")]
    async fn re_reading_a_scan_is_refused_when_ocr_is_off() {
        let (state, library) = test_state("reread-cloud");
        let mut nb = Notebook::open_or_create(&library.join("scans"), "Scans").unwrap();
        let source = nb.add_text("In place of a scan", "Some text.").unwrap();
        nb.sources[0].kind = SourceKind::Pdf;
        nb.save().unwrap();
        let refused = reread_source(
            State(state.clone()),
            UrlPath(("scans".to_string(), source.id.clone())),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(refused.0, StatusCode::BAD_REQUEST);
        assert!(refused.1.contains("OCR is disabled"), "{}", refused.1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_source_removed_while_its_link_is_added_again_is_reported() {
        const URL: &str = "https://example.org/bowers";
        let (state, library) = test_state("link-race");
        let mut nb = Notebook::open_or_create(&library.join("birds"), "Birds").unwrap();
        let page = web::Page {
            content_type: "text/html".into(),
            bytes: b"<html><title>Bowers</title><body><p>Satin riflebirds prefer blue objects.</p></body></html>".to_vec(),
            transcript: None,
        };
        let source = nb.add_web_page(URL, &page).unwrap();
        // The request finds the link already there, then waits for the notebook.
        let lock = state.lock_for("birds");
        let guard = lock.lock().unwrap();
        let adding = tokio::spawn(add_url(
            State(state.clone()),
            UrlPath("birds".to_string()),
            Body(NewUrl {
                url: URL.to_string(),
            }),
        ));
        std::thread::sleep(Duration::from_millis(200));
        nb.remove_source(&source.id).unwrap();
        drop(guard);
        let refused = adding.await.unwrap().err().unwrap();
        assert_eq!(refused.0, StatusCode::CONFLICT, "{}", refused.1);
    }

    /// A stand-in for Drive: `status` not 2xx fails every call, otherwise a
    /// file lookup names the Doc and an export returns the Markdown.
    async fn stand_in_drive(status: u16, name: &'static str, markdown: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut conn, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                    match conn.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&request);
                let path = head
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default();
                let (kind, payload) = if !(200..300).contains(&status) {
                    ("application/json", String::new())
                } else if path.contains("/export") {
                    ("text/markdown", markdown.to_string())
                } else if path.contains("q=") {
                    let list = serde_json::json!({ "files": [{ "id": "1AbC_dEf-GhI234567890abcdefghijklmnopqrst", "name": name, "modifiedTime": "2026-01-02T03:04:05Z" }] }).to_string();
                    ("application/json", list)
                } else {
                    let doc = serde_json::json!({ "id": "1AbC_dEf-GhI234567890abcdefghijklmnopqrst", "name": name }).to_string();
                    ("application/json", doc)
                };
                let reason = if (200..300).contains(&status) {
                    "OK"
                } else {
                    "Not Found"
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = conn.write_all(response.as_bytes()).await;
            }
        });
        address
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_google_doc_is_added_from_a_link_and_found_again_by_id() {
        let (state, library) = test_state("gdoc-add");
        Notebook::open_or_create(&library.join("birds"), "Birds").unwrap();
        state.settings.write().unwrap().google = Some(maddylab_core::settings::GoogleAuth {
            client_id: "id.apps.googleusercontent.com".into(),
            client_secret: "client-secret".into(),
            refresh_token: Some("refresh-token".into()),
            access_token: Some("access-token".into()),
            expires_at: Some(crate::unix_now() + 3600),
            ..Default::default()
        });
        let base = stand_in_drive(200, "Birds of Europe", "# Birds\n\nDucks and geese.").await;
        let link = "https://docs.google.com/document/d/1AbC_dEf-GhI234567890abcdefghijklmnopqrst/edit?usp=sharing";
        let view = add_gdoc_from(
            state.clone(),
            "birds".into(),
            NewGDoc {
                url: Some(link.into()),
                id: None,
            },
            Some(&base),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1))
        .0;
        let nb = Notebook::open(&library.join("birds")).unwrap();
        assert_eq!(nb.sources.len(), 1);
        assert_eq!(nb.sources[0].title, "Birds of Europe");
        assert_eq!(nb.sources[0].kind, SourceKind::Markdown);
        assert_eq!(
            nb.sources[0].url.as_deref(),
            Some(gdocs::doc_url("1AbC_dEf-GhI234567890abcdefghijklmnopqrst").as_str())
        );
        assert!(view.already.is_empty());

        // The id alone finds the source the link added, as one identity.
        let again = add_gdoc_from(
            state.clone(),
            "birds".into(),
            NewGDoc {
                url: None,
                id: Some("1AbC_dEf-GhI234567890abcdefghijklmnopqrst".into()),
            },
            Some(&base),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1))
        .0;
        assert_eq!(
            Notebook::open(&library.join("birds"))
                .unwrap()
                .sources
                .len(),
            1
        );
        assert_eq!(again.already, vec![nb.sources[0].letter.clone()]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_drive_refusal_reads_as_a_missing_doc_without_the_token() {
        let (state, library) = test_state("gdoc-missing");
        Notebook::open_or_create(&library.join("birds"), "Birds").unwrap();
        state.settings.write().unwrap().google = Some(maddylab_core::settings::GoogleAuth {
            client_id: "id.apps.googleusercontent.com".into(),
            client_secret: "client-secret".into(),
            refresh_token: Some("refresh-token".into()),
            access_token: Some("access-token".into()),
            expires_at: Some(crate::unix_now() + 3600),
            ..Default::default()
        });
        let base = stand_in_drive(404, "Gone", "").await;
        let (code, message) = add_gdoc_from(
            state.clone(),
            "birds".into(),
            NewGDoc {
                url: None,
                id: Some("1AbC_dEf-GhI234567890abcdefghijklmnopqrst".into()),
            },
            Some(&base),
        )
        .await
        .err()
        .map(|e| (e.0, e.1))
        .expect("a refused Drive call is an error");
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert!(message.contains("wasn't found"), "{message}");
        assert!(!message.contains("access-token"), "{message}");

        // The refusal is still visible on the notebook after the request.
        let view = {
            let lock = state.lock_for("birds");
            let _guard = lock.lock().unwrap();
            notebook_view(&state, "birds".into())
        };
        let Ok(view) = view else {
            panic!("the notebook view should read");
        };
        let failure = view
            .failures
            .iter()
            .find(|f| f.what == "Adding the Google Doc")
            .expect("the refused Doc is listed");
        assert!(
            failure.problem.contains("wasn't found"),
            "{}",
            failure.problem
        );
        assert!(
            !failure.problem.contains("access-token"),
            "{}",
            failure.problem
        );
    }

    fn connect_google(state: &AppState) {
        state.settings.write().unwrap().google = Some(maddylab_core::settings::GoogleAuth {
            client_id: "id.apps.googleusercontent.com".into(),
            client_secret: "client-secret".into(),
            refresh_token: Some("refresh-token".into()),
            access_token: Some("access-token".into()),
            expires_at: Some(crate::unix_now() + 3600),
            ..Default::default()
        });
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_drive_search_lists_docs_and_marks_the_ones_already_added() {
        const ID: &str = "1AbC_dEf-GhI234567890abcdefghijklmnopqrst";
        let (state, library) = test_state("gdoc-search");
        let mut nb = Notebook::open_or_create(&library.join("birds"), "Birds").unwrap();
        let source = nb
            .add_markdown(&gdocs::doc_url(ID), "Birds", "# Birds")
            .unwrap();
        connect_google(&state);
        let base = stand_in_drive(200, "Birds of Europe", "").await;
        let list = search_gdocs_from(state, "birds".into(), " Birds ".into(), Some(&base))
            .await
            .unwrap_or_else(|e| panic!("{}", e.1))
            .0;
        assert_eq!(list.docs.len(), 1);
        let doc = &list.docs[0];
        assert_eq!(doc.url, gdocs::doc_url(ID));
        assert_eq!(doc.modified_time.as_deref(), Some("2026-01-02T03:04:05Z"));
        assert_eq!(doc.already.as_deref(), Some(source.letter.as_str()));

        // An empty search asks Drive nothing, so it works without a connection.
        let (fresh, fresh_library) = test_state("gdoc-search-empty");
        Notebook::open_or_create(&fresh_library.join("birds"), "Birds").unwrap();
        let none = search_gdocs_from(fresh, "birds".into(), "   ".into(), None)
            .await
            .unwrap_or_else(|e| panic!("{}", e.1))
            .0;
        assert!(none.docs.is_empty());
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.extend([8, 6, 0, 0, 0]);
        bytes
    }

    /// A stand-in host that answers every request with one picture.
    async fn serve_picture(content_type: &'static str, bytes: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut conn, _)) = listener.accept().await {
                let mut request = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    if request.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                    match conn.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&chunk[..n]),
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = conn.write_all(head.as_bytes()).await;
                let _ = conn.write_all(&bytes).await;
            }
        });
        address
    }

    fn new_image(image_url: &str) -> NewImage {
        NewImage {
            image_url: image_url.to_string(),
            page_url: String::new(),
            title: String::new(),
            alt: String::new(),
            license: String::new(),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_added_picture_is_saved_under_its_source_and_served() {
        let (state, library) = test_state("image-add");
        Notebook::open_or_create(&library.join("pictures"), "Pictures").unwrap();
        let base = serve_picture("image/png", png(400, 300)).await;
        let image_url = format!("{base}/bower.png");
        let view = add_image(
            State(state.clone()),
            UrlPath("pictures".to_string()),
            Body(NewImage {
                image_url: image_url.clone(),
                page_url: "https://example.org/bowers".into(),
                title: "Satin bower".into(),
                alt: "A satin riflebird's bower".into(),
                license: "CC BY 4.0".into(),
            }),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1))
        .0;
        assert!(view.already.is_empty());

        let nb = Notebook::open(&library.join("pictures")).unwrap();
        assert_eq!(nb.sources.len(), 1);
        let source = &nb.sources[0];
        assert_eq!(source.kind, SourceKind::Markdown);
        assert_eq!(source.url.as_deref(), Some(image_url.as_str()));
        let body = format!(
            "![A satin riflebird's bower]({image_url})\nSource: https://example.org/bowers\nLicense: CC BY 4.0\nRetrieved: {}\n",
            today()
        );
        assert_eq!(
            std::fs::read_to_string(nb.source_path(source)).unwrap(),
            body
        );

        let file = notebook::image_file(&image_url, "png");
        assert_eq!(
            std::fs::read(nb.images_dir(source).join(&file)).unwrap(),
            png(400, 300)
        );

        // The index reads the picture where the Markdown had it.
        let doc = nb.extract(source).unwrap();
        assert_eq!(
            doc.text,
            format!(
                "\nSource: https://example.org/bowers\nLicense: CC BY 4.0\nRetrieved: {}\n",
                today()
            )
        );
        assert_eq!(doc.figures.len(), 1);
        assert_eq!(doc.figures[0].file, file);
        assert_eq!((doc.figures[0].width, doc.figures[0].height), (400, 300));

        // Served back from the source, with a type the browser won't guess at.
        let response = source_image(
            State(state),
            UrlPath(("pictures".to_string(), source.id.clone(), file.clone())),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1));
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(
            response.headers()[header::X_CONTENT_TYPE_OPTIONS],
            "nosniff"
        );
        let served = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(served.as_ref(), png(400, 300).as_slice());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn adding_the_same_picture_again_keeps_one_source() {
        let (state, library) = test_state("image-twice");
        Notebook::open_or_create(&library.join("pictures"), "Pictures").unwrap();
        let base = serve_picture("image/png", png(40, 30)).await;
        let image_url = format!("{base}/same.png");
        let first = add_image(
            State(state.clone()),
            UrlPath("pictures".to_string()),
            Body(NewImage {
                license: "CC0".into(),
                ..new_image(&image_url)
            }),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1))
        .0;
        assert!(first.already.is_empty());
        let letter = Notebook::open(&library.join("pictures")).unwrap().sources[0]
            .letter
            .clone();

        // A different license and, tomorrow, a different date must still find
        // the source the URL already names, without downloading it again.
        let again = add_image(
            State(state),
            UrlPath("pictures".to_string()),
            Body(NewImage {
                license: "CC BY 4.0".into(),
                ..new_image(&image_url)
            }),
        )
        .await
        .unwrap_or_else(|e| panic!("{}", e.1))
        .0;
        assert_eq!(again.already, vec![letter]);
        assert_eq!(
            Notebook::open(&library.join("pictures"))
                .unwrap()
                .sources
                .len(),
            1
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn svg_and_mismatched_pictures_are_refused() {
        let (state, library) = test_state("image-refused");
        Notebook::open_or_create(&library.join("pictures"), "Pictures").unwrap();
        let svg = serve_picture(
            "image/svg+xml",
            b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
        )
        .await;
        let refused = add_image(
            State(state.clone()),
            UrlPath("pictures".to_string()),
            Body(new_image(&format!("{svg}/bower.svg"))),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(refused.0, StatusCode::BAD_REQUEST);
        assert!(refused.1.contains("SVG"), "{}", refused.1);

        // The bytes are a PNG even though the host calls them a JPEG.
        let lying = serve_picture("image/jpeg", png(10, 10)).await;
        let refused = add_image(
            State(state.clone()),
            UrlPath("pictures".to_string()),
            Body(new_image(&format!("{lying}/bower.jpg"))),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(refused.0, StatusCode::BAD_REQUEST);
        assert!(refused.1.contains("image/png"), "{}", refused.1);

        // A loopback address is private, so the public reach never connects.
        let (public, public_library) = test_state_with_reach("image-private", web::Reach::Public);
        Notebook::open_or_create(&public_library.join("pictures"), "Pictures").unwrap();
        let refused = add_image(
            State(public),
            UrlPath("pictures".to_string()),
            Body(new_image("http://127.0.0.1:9/bower.png")),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(refused.0, StatusCode::BAD_REQUEST);
        assert!(
            Notebook::open(&public_library.join("pictures"))
                .unwrap()
                .sources
                .is_empty()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_oversize_picture_is_refused_before_it_is_saved() {
        let (state, library) = test_state("image-big");
        Notebook::open_or_create(&library.join("pictures"), "Pictures").unwrap();
        let base = serve_picture("image/png", vec![0u8; IMAGE_BYTES_MAX + 1]).await;
        let refused = add_image(
            State(state),
            UrlPath("pictures".to_string()),
            Body(new_image(&format!("{base}/huge.png"))),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(refused.0, StatusCode::PAYLOAD_TOO_LARGE);
        assert!(refused.1.contains("15 MB"), "{}", refused.1);
        assert!(
            Notebook::open(&library.join("pictures"))
                .unwrap()
                .sources
                .is_empty()
        );
    }

    #[test]
    fn days_map_to_calendar_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }
}
