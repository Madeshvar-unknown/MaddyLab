//! Web search, for finding new sources. SearXNG, run by the user, is the
//! recommended backend. DuckDuckGo's HTML page needs no setup but may refuse
//! automated searches. Brave, Tavily, and Exa take the user's API key.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::{Error, Result, ask};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    #[default]
    DuckDuckGo,
    SearXng,
    Brave,
    Tavily,
    Exa,
}

/// A service that finds images. DuckDuckGo needs no key but may refuse
/// automated searches; the others take a key or, for SearXNG, the user's own
/// server.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ImageBackend {
    Google,
    Bing,
    SearXng,
    #[default]
    DuckDuckGo,
}

impl ImageBackend {
    pub fn is_default(&self) -> bool {
        matches!(self, ImageBackend::DuckDuckGo)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SearchSettings {
    #[serde(default)]
    pub backend: Backend,
    /// Base address of the user's SearXNG, such as `http://localhost:8888`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searxng_url: Option<String>,
}

/// Search services that take a key, as (name, key variable).
pub const KEYS: [(&str, &str); 3] = [
    ("Brave Search", "BRAVE_SEARCH_API_KEY"),
    ("Tavily", "TAVILY_API_KEY"),
    ("Exa", "EXA_API_KEY"),
];

/// Image services that take a key, as (name, key variable).
pub const IMAGE_KEYS: [(&str, &str); 2] = [
    ("Google image search", "GOOGLE_CSE_API_KEY"),
    ("Bing image search", "BING_IMAGE_API_KEY"),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hit {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

/// One image result, normalized across services. Only addresses are returned;
/// the image bytes are downloaded later, when the reader adds one.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ImageHit {
    pub title: String,
    /// The page the image was found on, for attribution.
    pub page_url: String,
    pub image_url: String,
    pub thumbnail_url: String,
    pub width: u32,
    pub height: u32,
    pub source_domain: String,
    /// The license as the service reports it; never normalized.
    pub license: Option<String>,
}

const TIMEOUT: Duration = Duration::from_secs(15);
/// Results kept from each query.
pub const PER_QUERY: usize = 6;
/// The most image results one search returns.
pub const IMAGE_LIMIT: usize = 25;
/// The largest metadata answer read from an image service.
const IMAGE_BYTES_MAX: usize = 5 * 1024 * 1024;

const QUERIES_SYSTEM: &str = "You write web search queries that find good sources for the user's research question.
Reply with JSON only, in the form {\"queries\": [\"…\", \"…\", \"…\"]}.
Write three queries that approach the question from different sides, each specific enough to find in-depth articles, papers, or reference pages rather than news snippets. Write them in the language of the question.";

/// Three search queries for a research question, written by the model.
pub async fn queries(client: &genai::Client, model: &str, question: &str) -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Queries {
        queries: Vec<String>,
    }
    let reply = ask::complete(client, model, QUERIES_SYSTEM, question.to_string()).await?;
    let parsed = ask::json_object(&reply)
        .and_then(|json| serde_json::from_str::<Queries>(json).ok())
        .map(|q| q.queries)
        .unwrap_or_default();
    let queries: Vec<String> = parsed
        .into_iter()
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty())
        .take(5)
        .collect();
    Ok(if queries.is_empty() {
        vec![question.to_string()]
    } else {
        queries
    })
}

fn client() -> Result<reqwest::Client> {
    crate::http::client()
        .timeout(TIMEOUT)
        .user_agent(concat!(
            "Mozilla/5.0 (compatible; MaddyLab/",
            env!("CARGO_PKG_VERSION"),
            ")"
        ))
        .build()
        .map_err(|e| Error::Http(e.to_string()))
}

/// Searches with the backend chosen in Settings.
pub async fn search(settings: &Settings, query: &str) -> Result<Vec<Hit>> {
    let http = client()?;
    let hits = match settings.search.backend {
        Backend::DuckDuckGo => duckduckgo(&http, query).await?,
        Backend::SearXng => {
            let base = settings
                .search
                .searxng_url
                .as_deref()
                .filter(|u| !u.trim().is_empty())
                .ok_or_else(|| {
                    Error::Invalid("Add your SearXNG address in Settings first.".into())
                })?;
            let url = url(
                &format!("{}/search", base.trim().trim_end_matches('/')),
                &[("q", query), ("format", "json")],
            )?;
            parse_searxng(&text(|| http.get(url.clone()), "SearXNG").await?)
        }
        Backend::Brave => {
            let token = api_key(settings, "BRAVE_SEARCH_API_KEY", "Brave Search")?;
            let url = url(
                "https://api.search.brave.com/res/v1/web/search",
                &[("q", query)],
            )?;
            parse_brave(
                &text(
                    || http.get(url.clone()).header("X-Subscription-Token", &token),
                    "Brave Search",
                )
                .await?,
            )
        }
        Backend::Tavily => {
            let token = api_key(settings, "TAVILY_API_KEY", "Tavily")?;
            let body = serde_json::json!({ "query": query, "max_results": PER_QUERY });
            parse_tavily(
                &text(
                    || {
                        http.post("https://api.tavily.com/search")
                            .bearer_auth(&token)
                            .header(reqwest::header::CONTENT_TYPE, "application/json")
                            .body(body.to_string())
                    },
                    "Tavily",
                )
                .await?,
            )
        }
        Backend::Exa => {
            let token = api_key(settings, "EXA_API_KEY", "Exa")?;
            let body = serde_json::json!({ "query": query, "numResults": PER_QUERY });
            parse_exa(
                &text(
                    || {
                        http.post("https://api.exa.ai/search")
                            .header("x-api-key", &token)
                            .header(reqwest::header::CONTENT_TYPE, "application/json")
                            .body(body.to_string())
                    },
                    "Exa",
                )
                .await?,
            )
        }
    };
    Ok(hits.into_iter().take(PER_QUERY).collect())
}

fn api_key(settings: &Settings, env: &str, name: &str) -> Result<String> {
    settings
        .key(env)
        .ok_or_else(|| Error::Invalid(format!("No API key for {name}. Add one in Settings.")))
}

/// Searches for images with the backend chosen in Settings. At most
/// `IMAGE_LIMIT` results come back; the image bytes are not fetched here.
pub async fn search_images(
    settings: &Settings,
    query: &str,
    limit: usize,
) -> Result<Vec<ImageHit>> {
    let http = client()?;
    images(&http, settings, query, limit, None).await
}

/// `base` replaces each service's address, so tests can stub the HTTP layer.
async fn images(
    http: &reqwest::Client,
    settings: &Settings,
    query: &str,
    limit: usize,
    base: Option<&str>,
) -> Result<Vec<ImageHit>> {
    let limit = limit.clamp(1, IMAGE_LIMIT);
    let hits = match settings.image_backend {
        ImageBackend::Google => {
            let cx = settings
                .google_cx
                .as_deref()
                .map(str::trim)
                .filter(|cx| !cx.is_empty())
                .ok_or_else(|| {
                    Error::Invalid(
                        "Add your Google image search engine id (cx) in Settings first.".into(),
                    )
                })?;
            let key = api_key(settings, "GOOGLE_CSE_API_KEY", "Google image search")?;
            let num = limit.min(10).to_string();
            let url = url(
                &endpoint(
                    base,
                    "https://customsearch.googleapis.com/customsearch/v1",
                    "/customsearch/v1",
                ),
                &[
                    ("searchType", "image"),
                    ("cx", cx),
                    ("key", &key),
                    ("q", query),
                    ("num", &num),
                ],
            )?;
            parse_google_images(
                &text_within(
                    || http.get(url.clone()),
                    "Google image search",
                    IMAGE_BYTES_MAX,
                )
                .await?,
            )
        }
        ImageBackend::Bing => {
            let key = api_key(settings, "BING_IMAGE_API_KEY", "Bing image search")?;
            let count = limit.to_string();
            let url = url(
                &endpoint(
                    base,
                    "https://api.bing.microsoft.com/v7.0/images/search",
                    "/v7.0/images/search",
                ),
                &[("q", query), ("count", &count)],
            )?;
            parse_bing_images(
                &text_within(
                    || {
                        http.get(url.clone())
                            .header("Ocp-Apim-Subscription-Key", &key)
                    },
                    "Bing image search",
                    IMAGE_BYTES_MAX,
                )
                .await?,
            )
        }
        ImageBackend::SearXng => {
            let address = base
                .map(str::to_string)
                .or_else(|| settings.search.searxng_url.clone())
                .filter(|url| !url.trim().is_empty())
                .ok_or_else(|| {
                    Error::Invalid("Add your SearXNG address in Settings first.".into())
                })?;
            let url = url(
                &format!("{}/search", address.trim().trim_end_matches('/')),
                &[("q", query), ("format", "json"), ("categories", "images")],
            )?;
            parse_searxng_images(
                &text_within(|| http.get(url.clone()), "SearXNG", IMAGE_BYTES_MAX).await?,
            )
        }
        ImageBackend::DuckDuckGo => {
            let landing = endpoint(base, "https://duckduckgo.com/", "/");
            let results = endpoint(base, "https://duckduckgo.com/i.js", "/i.js");
            duckduckgo_images(http, query, limit, landing, results).await?
        }
    };
    Ok(hits.into_iter().take(limit).collect())
}

fn endpoint(base: Option<&str>, real: &str, path: &str) -> String {
    match base {
        Some(base) => format!("{}{path}", base.trim_end_matches('/')),
        None => real.to_string(),
    }
}

async fn duckduckgo_images(
    http: &reqwest::Client,
    query: &str,
    limit: usize,
    landing: String,
    results: String,
) -> Result<Vec<ImageHit>> {
    let landing = url(&landing, &[("q", query)])?;
    let page = text_within(
        || http.get(landing.clone()),
        "DuckDuckGo images",
        IMAGE_BYTES_MAX,
    )
    .await?;
    if page.contains(DUCKDUCKGO_REFUSAL) {
        return Err(Error::Http(DUCKDUCKGO_REFUSAL_MESSAGE.into()));
    }
    let token = vqd(&page).ok_or_else(|| {
        Error::Http(
            "MaddyLab couldn't read DuckDuckGo's image results. Its page may have changed: look for a newer MaddyLab, set up SearXNG, or add a Google or Bing image key in Settings."
                .into(),
        )
    })?;
    let results = url(
        &results,
        &[
            ("l", "us-en"),
            ("o", "json"),
            ("q", query),
            ("vqd", token),
            ("f", ",,,"),
        ],
    )?;
    let body = text_within(
        || http.get(results.clone()),
        "DuckDuckGo images",
        IMAGE_BYTES_MAX,
    )
    .await?;
    Ok(parse_duckduckgo_images(&body)
        .into_iter()
        .take(limit)
        .collect())
}

/// The `vqd` token in DuckDuckGo's page, in any of the quoting its scripts
/// use around it.
fn vqd(page: &str) -> Option<&str> {
    let start = page.find("vqd=")? + "vqd=".len();
    let rest = page[start..].trim_start_matches(['"', '\'']);
    let end = rest
        .find(|c: char| c == '&' || c == '"' || c == '\'' || c.is_whitespace())
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

fn parse_google_images(raw: &str) -> Vec<ImageHit> {
    json(raw)
        .get("items")
        .and_then(|items| items.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let image = item.get("image").unwrap_or(item);
            normalized(ImageHit {
                title: field(item, "title"),
                page_url: field(image, "contextLink"),
                image_url: field(item, "link"),
                thumbnail_url: field(image, "thumbnailLink"),
                width: number(image, "width"),
                height: number(image, "height"),
                source_domain: field(item, "displayLink"),
                license: None,
            })
        })
        .collect()
}

fn parse_bing_images(raw: &str) -> Vec<ImageHit> {
    json(raw)
        .get("value")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let page_url = field(item, "hostPageUrl");
            normalized(ImageHit {
                title: field(item, "name"),
                source_domain: domain(&page_url),
                page_url,
                image_url: field(item, "contentUrl"),
                thumbnail_url: field(item, "thumbnailUrl"),
                width: number(item, "width"),
                height: number(item, "height"),
                license: None,
            })
        })
        .collect()
}

fn parse_searxng_images(raw: &str) -> Vec<ImageHit> {
    json(raw)
        .get("results")
        .and_then(|results| results.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            normalized(ImageHit {
                title: field(item, "title"),
                page_url: field(item, "url"),
                image_url: field(item, "img_src"),
                thumbnail_url: field(item, "thumbnail_src"),
                width: number(item, "img_width"),
                height: number(item, "img_height"),
                source_domain: field(item, "source"),
                license: item
                    .get("license")
                    .and_then(|license| license.as_str())
                    .map(str::to_string),
            })
        })
        .collect()
}

fn parse_duckduckgo_images(raw: &str) -> Vec<ImageHit> {
    json(raw)
        .get("results")
        .and_then(|results| results.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            normalized(ImageHit {
                title: field(item, "title"),
                page_url: field(item, "url"),
                image_url: field(item, "image"),
                thumbnail_url: field(item, "thumbnail"),
                width: number(item, "width"),
                height: number(item, "height"),
                source_domain: field(item, "source"),
                license: None,
            })
        })
        .collect()
}

fn url(base: &str, params: &[(&str, &str)]) -> Result<reqwest::Url> {
    reqwest::Url::parse_with_params(base, params)
        .map_err(|e| Error::Invalid(format!("{base} isn't a usable address: {e}")))
}

/// Sends a request with retries and maps a refusal to a message that says
/// what to change. The body is read by the caller, so no service answer is
/// echoed into an error.
async fn answer(
    request: impl Fn() -> reqwest::RequestBuilder,
    service: &str,
) -> Result<reqwest::Response> {
    let response = crate::retry::with_retries(
        || request().send(),
        |e: &reqwest::Error| crate::retry::transient_status(e.status().map(|s| s.as_u16())),
    )
    .await
    .map_err(|e| {
        Error::Http(if e.is_timeout() {
            format!("{service} took too long to answer.")
        } else {
            format!(
                "MaddyLab couldn't reach {service}. Check the address and your internet connection."
            )
        })
    })?;
    let status = response.status();
    match status.as_u16() {
        401 | 403 if service == "SearXNG" => {
            return Err(Error::Http(
                "Your SearXNG doesn't allow JSON results. Add json under search: formats in its settings.yml."
                    .into(),
            ));
        }
        401 | 403 if service.starts_with("DuckDuckGo") => {
            return Err(Error::Http(DUCKDUCKGO_REFUSAL_MESSAGE.into()));
        }
        401 | 403 => {
            return Err(Error::Http(format!(
                "{service} rejected the API key. Check it in Settings."
            )));
        }
        429 => {
            return Err(Error::Http(format!(
                "{service} is limiting searches right now. Wait a minute, then try again."
            )));
        }
        _ if !status.is_success() => {
            return Err(Error::Http(format!(
                "{service} answered with an error ({status})."
            )));
        }
        _ => {}
    }
    Ok(response)
}

async fn text(request: impl Fn() -> reqwest::RequestBuilder, service: &str) -> Result<String> {
    answer(request, service)
        .await?
        .text()
        .await
        .map_err(|e| Error::Http(format!("{service} broke off its answer: {e}")))
}

/// Reads a service's answer, refusing one larger than `max` before parsing.
async fn text_within(
    request: impl Fn() -> reqwest::RequestBuilder,
    service: &str,
    max: usize,
) -> Result<String> {
    let mut response = answer(request, service).await?;
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| Error::Http(format!("{service} broke off its answer: {e}")))?
    {
        if body.len() + chunk.len() > max {
            return Err(Error::Http(format!(
                "{service} answered with more than {} MB of results.",
                max / (1024 * 1024)
            )));
        }
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body).map_err(|_| Error::Http(format!("{service}'s answer wasn't readable.")))
}

fn field(item: &serde_json::Value, key: &str) -> String {
    item.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn number(item: &serde_json::Value, key: &str) -> u32 {
    item.get(key)
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
        .unwrap_or(0)
        .min(u64::from(u32::MAX)) as u32
}

fn domain(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_default()
}

/// Fills what a service left out and drops a result with no usable image
/// address, so every backend hands back the same shape.
fn normalized(mut hit: ImageHit) -> Option<ImageHit> {
    if !hit.image_url.starts_with("http") {
        return None;
    }
    if !hit.page_url.starts_with("http") {
        hit.page_url = hit.image_url.clone();
    }
    if !hit.thumbnail_url.starts_with("http") {
        hit.thumbnail_url = hit.image_url.clone();
    }
    if hit.source_domain.is_empty() {
        hit.source_domain = domain(&hit.page_url);
    }
    hit.title = hit.title.trim().to_string();
    hit.license = hit
        .license
        .map(|license| license.trim().to_string())
        .filter(|license| !license.is_empty());
    Some(hit)
}

fn hits(value: Option<&serde_json::Value>, title: &str, url: &str, snippet: &str) -> Vec<Hit> {
    value
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|item| Hit {
            title: field(item, title),
            url: field(item, url),
            snippet: field(item, snippet),
        })
        .filter(|h| h.url.starts_with("http"))
        .collect()
}

fn json(raw: &str) -> serde_json::Value {
    serde_json::from_str(raw).unwrap_or_default()
}

fn parse_searxng(raw: &str) -> Vec<Hit> {
    hits(json(raw).get("results"), "title", "url", "content")
}

fn parse_brave(raw: &str) -> Vec<Hit> {
    hits(
        json(raw).get("web").and_then(|w| w.get("results")),
        "title",
        "url",
        "description",
    )
}

fn parse_tavily(raw: &str) -> Vec<Hit> {
    hits(json(raw).get("results"), "title", "url", "content")
}

fn parse_exa(raw: &str) -> Vec<Hit> {
    hits(json(raw).get("results"), "title", "url", "text")
}

/// Reads the results out of a page; None when it finds none.
type PageReader = fn(&str) -> Option<Vec<Hit>>;

/// DuckDuckGo's two pages of plain results, each with the function that
/// reads it. They are laid out differently and change at different times,
/// so the second is read when the first has no results MaddyLab can find.
const DUCKDUCKGO_PAGES: [(&str, PageReader); 2] = [
    ("https://html.duckduckgo.com/html/", parse_duckduckgo),
    ("https://lite.duckduckgo.com/lite/", parse_duckduckgo_lite),
];

/// What DuckDuckGo's page for a search it won't run has all over it.
const DUCKDUCKGO_REFUSAL: &str = "anomaly-modal";
const DUCKDUCKGO_REFUSAL_MESSAGE: &str = "DuckDuckGo is refusing automated searches right now. Set up SearXNG or add a search API key in Settings.";

async fn duckduckgo(http: &reqwest::Client, query: &str) -> Result<Vec<Hit>> {
    for (address, parse) in DUCKDUCKGO_PAGES {
        let url = url(address, &[("q", query)])?;
        let page = text(|| http.get(url.clone()), "DuckDuckGo").await?;
        if let Some(hits) = parse(&page) {
            return Ok(hits);
        }
        // A refusal covers both pages, and asking again only extends it.
        if page.contains(DUCKDUCKGO_REFUSAL) {
            return Err(Error::Http(DUCKDUCKGO_REFUSAL_MESSAGE.into()));
        }
    }
    Err(Error::Http(
        "MaddyLab couldn't read DuckDuckGo's results. Its pages may have changed: look for a newer MaddyLab, or set up SearXNG or add a search API key in Settings."
            .into(),
    ))
}

/// Results from DuckDuckGo's HTML page; None when MaddyLab finds none in it.
fn parse_duckduckgo(page: &str) -> Option<Vec<Hit>> {
    let hits: Vec<Hit> = page
        .split("class=\"result__a\"")
        .skip(1)
        .filter_map(|block| {
            let snippet = block
                .split_once("class=\"result__snippet\"")
                .map(|(_, rest)| inner_text(rest, "</a>"))
                .unwrap_or_default();
            duckduckgo_hit(
                &attribute(block, "href")?,
                inner_text(block, "</a>"),
                snippet,
            )
        })
        .collect();
    (!hits.is_empty()).then_some(hits)
}

/// Results from DuckDuckGo's lite page, a table with a `result-link` anchor
/// in one row and a `result-snippet` cell in the next.
fn parse_duckduckgo_lite(page: &str) -> Option<Vec<Hit>> {
    let hits: Vec<Hit> = page
        // The class comes last in these anchors, so each is read from its start.
        .split("<a ")
        .skip(1)
        .filter(|anchor| {
            anchor
                .split('>')
                .next()
                .is_some_and(|tag| tag.contains("result-link"))
        })
        .filter_map(|anchor| {
            let snippet = anchor
                .split_once("result-snippet")
                .map(|(_, rest)| inner_text(rest, "</td>"))
                .unwrap_or_default();
            duckduckgo_hit(
                &attribute(anchor, "href")?,
                inner_text(anchor, "</a>"),
                snippet,
            )
        })
        .collect();
    (!hits.is_empty()).then_some(hits)
}

/// A result, with its address taken out of DuckDuckGo's redirect, which
/// carries the target in `uddg`.
fn duckduckgo_hit(href: &str, title: String, snippet: String) -> Option<Hit> {
    let url = decode_entities(href);
    let url = reqwest::Url::parse(&format!("https:{}", url.trim_start_matches("https:")))
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "uddg")
                .map(|(_, v)| v.into_owned())
        })
        .unwrap_or(url);
    (url.starts_with("http") && !title.is_empty()).then_some(Hit {
        title,
        url,
        snippet,
    })
}

/// The value of `name="…"` in the tag that `rest` starts inside.
fn attribute(rest: &str, name: &str) -> Option<String> {
    let tag = &rest[..rest.find('>')?];
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let end = start + tag[start..].find('"')?;
    Some(tag[start..end].to_string())
}

/// The text between the end of the current tag and its closing tag.
fn inner_text(rest: &str, closing: &str) -> String {
    let Some(open) = rest.find('>') else {
        return String::new();
    };
    let body = &rest[open + 1..];
    let body = &body[..body.find(closing).unwrap_or(body.len())];
    let mut text = String::new();
    let mut in_tag = false;
    for c in body.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    decode_entities(
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .as_str(),
    )
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Results of several queries in rank order, each address once.
pub fn merge(lists: Vec<Vec<Hit>>) -> Vec<Hit> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    let mut out: Vec<Hit> = Vec::new();
    for rank in 0..longest {
        for list in &lists {
            if let Some(hit) = list.get(rank) {
                let key = hit
                    .url
                    .split('#')
                    .next()
                    .unwrap_or(&hit.url)
                    .trim_end_matches('/');
                if !out.iter().any(|h| {
                    h.url
                        .split('#')
                        .next()
                        .unwrap_or(&h.url)
                        .trim_end_matches('/')
                        == key
                }) {
                    out.push(hit.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duckduckgo_results_lose_the_redirect_and_entities() {
        let page = r#"<div class="result"><h2><a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fen.wikipedia.org%2Fwiki%2FPeace_of_Westphalia&amp;rut=abc">Peace of <b>Westphalia</b> - Wikipedia</a></h2>
            <a class="result__snippet" href="x">The treaties of <b>1648</b> ended the Thirty Years&#x27; War &amp; more.</a></div>
            <div class="result"><a class="result__a" href="https://example.org/direct">Direct link</a></div>"#;
        let hits = parse_duckduckgo(page).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].url,
            "https://en.wikipedia.org/wiki/Peace_of_Westphalia"
        );
        assert_eq!(hits[0].title, "Peace of Westphalia - Wikipedia");
        assert_eq!(
            hits[0].snippet,
            "The treaties of 1648 ended the Thirty Years' War & more."
        );
        assert_eq!(hits[1].url, "https://example.org/direct");
        assert!(parse_duckduckgo("<html>If this persists, please email us.</html>").is_none());
    }

    #[test]
    fn duckduckgo_s_lite_page_gives_the_same_results_from_its_table() {
        // Two results cut from the lite page as DuckDuckGo served it.
        let page = r#"<tr><td valign="top">1.&nbsp;</td><td>
            <a rel="nofollow" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fen.wikipedia.org%2Fwiki%2FPeace_of_Westphalia&amp;rut=e9a4" class='result-link'>Peace of Westphalia - Wikipedia</a></td></tr>
            <tr><td>&nbsp;&nbsp;&nbsp;</td><td class='result-snippet'>
              The <b>Peace</b> <b>of</b> <b>Westphalia</b> was a series of treaties that ended the Thirty Years&#x27; War in <b>1648</b>.
            </td></tr>
            <tr><td>&nbsp;&nbsp;&nbsp;</td><td><span class='link-text'>en.wikipedia.org/wiki/Peace_of_Westphalia</span></td></tr>
            <tr><td valign="top">2.&nbsp;</td><td>
            <a rel="nofollow" href="https://example.org/direct" class='result-link'>Direct link</a></td></tr>
            <tr><td><a href="/lite/?q=next">Next page</a></td></tr>"#;
        let hits = parse_duckduckgo_lite(page).unwrap();
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(
            hits[0].url,
            "https://en.wikipedia.org/wiki/Peace_of_Westphalia"
        );
        assert_eq!(hits[0].title, "Peace of Westphalia - Wikipedia");
        assert_eq!(
            hits[0].snippet,
            "The Peace of Westphalia was a series of treaties that ended the Thirty Years' War in 1648."
        );
        assert_eq!(hits[1].url, "https://example.org/direct");
        assert_eq!(hits[1].snippet, "");
        assert!(parse_duckduckgo_lite(r#"<a href="/x">No results here</a>"#).is_none());
    }

    /// Calls DuckDuckGo, so it runs only with MADDYLAB_LIVE=1. Each page is
    /// read by itself: while one still gives results, a search hides that
    /// the other has changed.
    #[tokio::test]
    async fn each_duckduckgo_page_still_gives_results() {
        if !crate::live_tests() {
            eprintln!("skipped: set MADDYLAB_LIVE=1 to call DuckDuckGo");
            return;
        }
        let http = client().unwrap();
        for (address, parse) in DUCKDUCKGO_PAGES {
            let url = url(address, &[("q", "Peace of Westphalia 1648")]).unwrap();
            // A page that didn't arrive, or a refusal, says nothing about the
            // page's layout. The workflow run shows the warning.
            let page = match text(|| http.get(url.clone()), "DuckDuckGo").await {
                Ok(page) if !page.contains(DUCKDUCKGO_REFUSAL) => page,
                Ok(_) => {
                    println!("::warning title=Skipped: {address}::It refused the search.");
                    continue;
                }
                Err(e) => {
                    println!("::warning title=Skipped: {address}::{e}");
                    continue;
                }
            };
            let hits = parse(&page).unwrap_or_default();
            assert!(hits.len() >= 3, "{address} gave {} results", hits.len());
            assert!(
                hits.iter().all(|hit| hit.url.starts_with("http")),
                "{hits:?}"
            );
        }
    }

    #[test]
    fn api_results_are_read_from_each_service_shape() {
        let searxng = r#"{"results": [{"url": "https://a.org/x", "title": "A", "content": "about a"}, {"url": "ftp://no", "title": "B"}]}"#;
        assert_eq!(
            parse_searxng(searxng),
            [Hit {
                title: "A".into(),
                url: "https://a.org/x".into(),
                snippet: "about a".into()
            }]
        );
        let brave = r#"{"web": {"results": [{"url": "https://b.org", "title": "B", "description": "about b"}]}}"#;
        assert_eq!(parse_brave(brave)[0].snippet, "about b");
        let tavily =
            r#"{"results": [{"url": "https://t.org", "title": "T", "content": "about t"}]}"#;
        assert_eq!(parse_tavily(tavily)[0].url, "https://t.org");
        let exa = r#"{"results": [{"url": "https://e.org", "title": "E"}]}"#;
        assert_eq!(parse_exa(exa)[0].title, "E");
        assert!(parse_searxng("not json").is_empty());
    }

    /// A server on a free loopback port answering every request with `body`.
    async fn serve(body: String) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let body = body.clone();
                tokio::spawn(async move {
                    let mut request = [0; 4096];
                    let _ = stream.read(&mut request).await;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(body.as_bytes()).await;
                });
            }
        });
        base
    }

    /// DuckDuckGo's landing page and `i.js` answer from one stub, chosen by
    /// the request path.
    async fn serve_duckduckgo(landing: &'static str, results: &'static str) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut request = [0; 4096];
                    let read = stream.read(&mut request).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&request[..read]);
                    let body = if request.contains("/i.js?") {
                        results
                    } else {
                        landing
                    };
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes()).await;
                    let _ = stream.write_all(body.as_bytes()).await;
                });
            }
        });
        base
    }

    fn image_settings(backend: ImageBackend) -> Settings {
        Settings {
            image_backend: backend,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn each_image_service_normalizes_its_results() {
        let http = client().unwrap();

        let google = serve(
            r#"{"items":[{"title":" Satin Riflebird ","link":"https://img.example/bird.jpg","displayLink":"example.org","image":{"contextLink":"https://example.org/birds","thumbnailLink":"https://img.example/thumb.jpg","width":1200,"height":800}}]}"#
                .into(),
        )
        .await;
        let mut settings = image_settings(ImageBackend::Google);
        settings.google_cx = Some("cx-123".into());
        settings
            .keys
            .insert("GOOGLE_CSE_API_KEY".into(), "secret".into());
        let hits = images(&http, &settings, "riflebird", 5, Some(&google))
            .await
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Satin Riflebird");
        assert_eq!(hits[0].page_url, "https://example.org/birds");
        assert_eq!(hits[0].image_url, "https://img.example/bird.jpg");
        assert_eq!(hits[0].thumbnail_url, "https://img.example/thumb.jpg");
        assert_eq!((hits[0].width, hits[0].height), (1200, 800));
        assert_eq!(hits[0].source_domain, "example.org");

        let bing = serve(
            r#"{"value":[{"name":"Regent Riflebird","contentUrl":"https://img.example/regent.jpg","thumbnailUrl":"https://img.example/regent-thumb.jpg","hostPageUrl":"https://birds.example/regent","width":"800","height":"600"}]}"#
                .into(),
        )
        .await;
        let mut settings = image_settings(ImageBackend::Bing);
        settings
            .keys
            .insert("BING_IMAGE_API_KEY".into(), "secret".into());
        let hits = images(&http, &settings, "regent", 5, Some(&bing))
            .await
            .unwrap();
        assert_eq!(hits[0].image_url, "https://img.example/regent.jpg");
        assert_eq!(hits[0].source_domain, "birds.example");
        assert_eq!((hits[0].width, hits[0].height), (800, 600));

        let searxng = serve(
            r#"{"results":[{"title":"Riflebird nest","url":"https://birds.example/nest","img_src":"https://img.example/nest.jpg","thumbnail_src":"https://img.example/nest-thumb.jpg","img_width":640,"img_height":480,"source":"birds.example","license":"CC BY 4.0"}]}"#
                .into(),
        )
        .await;
        let settings = image_settings(ImageBackend::SearXng);
        let hits = images(&http, &settings, "nest", 5, Some(&searxng))
            .await
            .unwrap();
        assert_eq!(hits[0].license.as_deref(), Some("CC BY 4.0"));
        assert_eq!(hits[0].page_url, "https://birds.example/nest");

        let base = serve_duckduckgo(
            r#"<script>vqd="4-1234567890"</script>"#,
            r#"{"results":[{"title":"Satin riflebird","url":"https://birds.example/satin","image":"https://img.example/satin.jpg","thumbnail":"https://img.example/satin-thumb.jpg","width":1024,"height":768,"source":"birds.example"}]}"#,
        )
        .await;
        let hits = images(
            &http,
            &image_settings(ImageBackend::DuckDuckGo),
            "satin",
            5,
            Some(&base),
        )
        .await
        .unwrap();
        assert_eq!(hits[0].image_url, "https://img.example/satin.jpg");
        assert_eq!(hits[0].thumbnail_url, "https://img.example/satin-thumb.jpg");
        assert_eq!(hits[0].source_domain, "birds.example");
        assert_eq!((hits[0].width, hits[0].height), (1024, 768));
    }

    #[test]
    fn duckduckgo_image_tokens_are_read_in_each_quoting() {
        assert_eq!(vqd(r#"<script>vqd="4-abc"</script>"#), Some("4-abc"));
        assert_eq!(vqd("<script>vqd='4-abc'</script>"), Some("4-abc"));
        assert_eq!(vqd("https://x/?vqd=4-abc&f=,,,"), Some("4-abc"));
        assert_eq!(vqd("no token here"), None);
    }

    #[tokio::test]
    async fn image_search_names_the_setting_that_is_missing() {
        let http = client().unwrap();
        let settings = Settings {
            image_backend: ImageBackend::Google,
            google_cx: Some("cx-123".into()),
            ..Default::default()
        };
        let error = images(&http, &settings, "birds", 5, Some("http://127.0.0.1:9"))
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("No API key for Google image search"),
            "{error}"
        );

        let settings = Settings {
            image_backend: ImageBackend::Bing,
            ..Default::default()
        };
        let error = images(&http, &settings, "birds", 5, Some("http://127.0.0.1:9"))
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("No API key for Bing image search"),
            "{error}"
        );

        let settings = Settings {
            image_backend: ImageBackend::SearXng,
            ..Default::default()
        };
        let error = images(&http, &settings, "birds", 5, None)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("SearXNG address"), "{error}");

        let settings = Settings {
            image_backend: ImageBackend::Google,
            ..Default::default()
        };
        let error = images(&http, &settings, "birds", 5, None)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("engine id (cx)"), "{error}");
    }

    #[tokio::test]
    async fn an_image_search_stops_at_the_cap_and_at_5_mb() {
        let items: Vec<serde_json::Value> = (0..30)
            .map(|i| {
                serde_json::json!({
                    "title": format!("Bird {i}"),
                    "url": format!("https://birds.example/{i}"),
                    "img_src": format!("https://img.example/{i}.jpg"),
                })
            })
            .collect();
        let base = serve(serde_json::json!({ "results": items }).to_string()).await;
        let hits = images(
            &client().unwrap(),
            &image_settings(ImageBackend::SearXng),
            "birds",
            100,
            Some(&base),
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), IMAGE_LIMIT);

        let large = "x".repeat(32);
        let base = serve(large).await;
        let http = client().unwrap();
        let url = format!("{base}/");
        let error = text_within(|| http.get(url.clone()), "Test service", 16)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("MB of results"), "{error}");
    }

    #[test]
    fn merged_results_alternate_queries_and_keep_each_page_once() {
        let hit = |url: &str| Hit {
            title: url.into(),
            url: url.into(),
            snippet: String::new(),
        };
        let merged = merge(vec![
            vec![hit("https://a.org/1"), hit("https://a.org/2")],
            vec![hit("https://a.org/1/"), hit("https://b.org/1#history")],
            vec![hit("https://b.org/1")],
        ]);
        let urls: Vec<&str> = merged.iter().map(|h| h.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://a.org/1", "https://b.org/1", "https://a.org/2"]
        );
    }
}
