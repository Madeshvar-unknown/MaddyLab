//! Questions and answers: asking with streamed, cited answers, and the saved conversations.

use std::convert::Infallible;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use futures::Stream;
use maddylab_core::ask::{self, Answer, Citation, Exchange, Timings};
use maddylab_core::cite::{self, Piece};
use maddylab_core::email;
use maddylab_core::export;
use maddylab_core::index::Index;
use maddylab_core::notebook::Notebook;
use maddylab_core::retrieve::{self, Context};
use maddylab_core::settings::Thinking;
use serde::{Deserialize, Serialize};

use crate::sources::{FigureView, cited_figures};
use crate::{ApiError, ApiResult, AppState, Body, blocking, notebook_dir, open_notebook};

/// Earlier turns sent with a question, so follow-ups make sense.
const HISTORY_TURNS: usize = 3;
/// Appended when a conversation is too long for one email.
const CHAT_TOO_LONG: &str =
    "\n\nThis conversation is too long to email in full. Export it from MaddyLab to read the rest.";
/// A quick ask carries a question and a few overrides; anything larger is a
/// mistake or an attack, not a question.
pub(crate) const QUICK_ASK_BODY_LIMIT: usize = 64 * 1024;
/// The whole answer, not just the first token, must arrive within this time.
/// The timeout is short under test so the 504 path can be proved quickly.
#[cfg(not(test))]
const QUICK_ASK_TIMEOUT: Duration = Duration::from_secs(60);
#[cfg(test)]
const QUICK_ASK_TIMEOUT: Duration = Duration::from_millis(300);

#[derive(Deserialize)]
pub(crate) struct Question {
    question: String,
    /// Let the model pick sections from the outline first.
    #[serde(default)]
    deep: bool,
    model: Option<String>,
    thinking: Option<Thinking>,
    /// Conversation to continue. Without one, the question starts a new one.
    chat: Option<String>,
}

/// Streams the answer as server-sent events: `passages` (the conversation id,
/// and how many passages from which sources), `text` (a JSON string), `cite`
/// (a checked citation), then `done` (the saved turn) or `error`.
pub(crate) async fn ask_question(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<Question>,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let started = Instant::now();
    check_question(&body.question)?;
    check_notebook(&state, &slug, body.chat.as_deref()).await?;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<SseEvent>();
    tokio::spawn(async move {
        // The channel closes when the reader leaves. Dropping `run_ask` then
        // stops the model stream, so an answer nobody reads isn't billed to
        // the end or saved.
        let outcome = tokio::select! {
            outcome = run_ask(state, slug, body, started, tx.clone()) => outcome,
            () = tx.closed() => return,
        };
        if let Err(ApiError(_, message)) = outcome {
            send_event(&tx, "error", &serde_json::json!({ "error": message }));
        }
    });
    let events =
        futures::stream::unfold(
            rx,
            |mut rx| async move { rx.recv().await.map(|e| (Ok(e), rx)) },
        );
    Ok(Sse::new(events).keep_alive(KeepAlive::default()))
}

/// Whether a question has anything to answer. Shared by the streaming and
/// one-shot paths so both refuse the same requests.
fn check_question(question: &str) -> ApiResult<()> {
    if question.trim().is_empty() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Type a question first.".into(),
        ));
    }
    Ok(())
}

/// Refuses a question the notebook cannot answer: no such chat, or every
/// source switched off. Runs before any model call.
async fn check_notebook(state: &AppState, slug: &str, chat: Option<&str>) -> ApiResult<()> {
    let (state, slug, chat) = (state.clone(), slug.to_string(), chat.map(str::to_string));
    blocking(move || {
        let nb = Notebook::open(&notebook_dir(&state.library, &slug)?)?;
        if let Some(chat) = &chat {
            nb.item_path("chats", chat, "jsonl")?;
        }
        usable_sources(&nb)
    })
    .await
}

pub(crate) fn send_event(
    tx: &tokio::sync::mpsc::UnboundedSender<SseEvent>,
    name: &str,
    data: &(impl Serialize + ?Sized),
) {
    let _ = tx.send(
        SseEvent::default()
            .event(name)
            .data(serde_json::to_string(data).unwrap_or_default()),
    );
}

/// Refuses work that needs sources when every source is switched off.
pub(crate) fn usable_sources(nb: &Notebook) -> ApiResult<()> {
    if !nb.sources.is_empty() && nb.included().next().is_none() {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "Every source is switched off. Switch one on first.".into(),
        ));
    }
    Ok(())
}

/// A conversation's turns, oldest first. A line cut short by a crash
/// shouldn't hide the rest.
pub(crate) fn read_chat(nb: &Notebook, id: &str) -> ApiResult<Vec<Answer>> {
    match std::fs::read_to_string(nb.item_path("chats", id, "jsonl")?) {
        Ok(raw) => Ok(raw
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(maddylab_core::Error::from(e).into()),
    }
}

/// What an answer emits while it is produced. The streaming and one-shot
/// endpoints both read these, so their answers cannot drift apart.
pub(crate) enum AnswerEvent {
    /// The conversation, and the passages the answer will draw on.
    Passages {
        chat: String,
        count: usize,
        sources: Vec<String>,
    },
    Text(String),
    Citation(Citation),
    Thinking(String),
}

/// One finished answer: its conversation, question and saved turn.
pub(crate) struct Answered {
    pub chat: String,
    pub question: String,
    pub turn: TurnView,
}

/// Answers a question, reporting progress as `AnswerEvent`s. This is the only
/// answer path: streaming and one-shot callers differ only in what they do
/// with the events.
pub(crate) async fn answer_question(
    state: AppState,
    slug: String,
    body: Question,
    started: Instant,
    mut on: impl FnMut(AnswerEvent) + Send,
) -> ApiResult<Answered> {
    let question = body.question.trim().to_string();

    let (history, chat, search, foreign, deep, style) = {
        let (state, slug, deep, chat, question) = (
            state.clone(),
            slug.clone(),
            body.deep,
            body.chat,
            question.clone(),
        );
        blocking(move || {
            // Before opening: the sync below drops what the opened notebook
            // doesn't list, such as a source added while waiting for the lock.
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let dir = notebook_dir(&state.library, &slug)?;
            let nb = Notebook::open(&dir)?;
            let style = nb.chat.clone();
            let chat = chat.unwrap_or_else(|| nb.new_item_id("chats", "jsonl"));
            let log = read_chat(&nb, &chat)?;
            let history: Vec<Exchange> = log[log.len().saturating_sub(HISTORY_TURNS)..]
                .iter()
                .map(Exchange::from)
                .collect();
            let search =
                retrieve::search_text(&question, history.last().map(|e| e.question.as_str()));
            let (index, _) = Index::open_synced(&nb)?;
            let foreign = retrieve::foreign_question(&index, &nb, &search)?;
            if !deep {
                return Ok((history, chat, search, foreign, None, style));
            }
            let ids: Vec<&str> = nb.included().map(|s| s.id.as_str()).collect();
            let outline = retrieve::outline(&index, &nb, &ids, true)?;
            Ok((history, chat, search, foreign, Some((nb, outline)), style))
        })
        .await?
    };
    // A question's own choice wins over the notebook's, which wins over Settings.
    let (model, thinking) = {
        let (model, thinking) = state.settings().for_notebook(&style);
        (
            body.model.filter(|m| !m.trim().is_empty()).unwrap_or(model),
            body.thinking.unwrap_or(thinking),
        )
    };
    let session = format!("{slug}:{chat}");
    let client = ask::client_for_session(state.settings.clone(), thinking, &session)?;
    let (helper_client, helper_model) =
        ask::helper_for_session(&state.settings, &client, &model, &session)?;
    // A question in another language than the sources is searched in theirs
    // as well; the answer still follows the question's language.
    let search = match foreign {
        Some(sample) => {
            let translated =
                ask::translate_for_search(&helper_client, &helper_model, &search, &sample).await?;
            format!("{translated} {search}")
        }
        None => search,
    };
    let picks = match &deep {
        Some((nb, outline)) => {
            Some(ask::pick_sections(&helper_client, &helper_model, nb, outline, &search).await?)
        }
        None => None,
    };

    let (nb, ctx, prompt) = {
        let (question, state) = (question.clone(), state.clone());
        blocking(move || -> ApiResult<(Notebook, Context, String)> {
            let lock = state.lock_for(&slug);
            let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let nb = Notebook::open(&notebook_dir(&state.library, &slug)?)?;
            let (index, _) = Index::open_synced(&nb)?;
            let mut ctx = match &picks {
                Some(picks) => retrieve::gather_with_sections(&index, &nb, &search, picks)?,
                None => retrieve::gather(&index, &nb, &search)?,
            };
            if ctx.passages.is_empty() {
                ctx = retrieve::gather_overview(&index, &nb)?;
            }
            let prompt = ask::prompt(&index, &nb, &ctx, &question)?;
            Ok((nb, ctx, prompt))
        })
        .await?
    };
    if ctx.passages.is_empty() {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "This notebook has no readable text yet. Add a PDF, a link, or pasted text first."
                .into(),
        ));
    }
    let mut letters: Vec<&str> = Vec::new();
    for passage in &ctx.passages {
        if let Some(source) = nb.source(&passage.source_id)
            && !letters.contains(&source.letter.as_str())
        {
            letters.push(&source.letter);
        }
    }
    on(AnswerEvent::Passages {
        chat: chat.clone(),
        count: ctx.passages.len(),
        sources: letters.iter().map(|letter| letter.to_string()).collect(),
    });

    let mut answer = ask::answer(
        &client,
        &model,
        &ask::system_prompt(&nb.chat),
        started,
        &question,
        prompt,
        &ctx,
        &history,
        |event| match event {
            ask::Event::Text(text) => on(AnswerEvent::Text(text.to_string())),
            ask::Event::Citation(c) => on(AnswerEvent::Citation(c.clone())),
            ask::Event::Thinking(text) => on(AnswerEvent::Thinking(text.to_string())),
        },
    )
    .await?;
    answer.deep = body.deep;

    let asked = chat.clone();
    let turn = blocking(move || {
        nb.append_chat(&asked, &answer)?;
        TurnView::new(answer, &Index::open(&nb.index_path())?)
    })
    .await?;
    Ok(Answered {
        chat,
        question,
        turn,
    })
}

async fn run_ask(
    state: AppState,
    slug: String,
    body: Question,
    started: Instant,
    tx: tokio::sync::mpsc::UnboundedSender<SseEvent>,
) -> ApiResult<()> {
    let answered = answer_question(state, slug, body, started, |event| match event {
        AnswerEvent::Passages {
            chat,
            count,
            sources,
        } => send_event(
            &tx,
            "passages",
            &serde_json::json!({ "chat": chat, "count": count, "sources": sources }),
        ),
        AnswerEvent::Text(text) => send_event(&tx, "text", &text),
        AnswerEvent::Citation(citation) => send_event(&tx, "cite", &citation),
        AnswerEvent::Thinking(text) => send_event(&tx, "thinking", &text),
    })
    .await?;
    send_event(&tx, "done", &answered.turn);
    Ok(())
}

/// The conversation and the sources an answer was written from, as the SSE
/// `passages` event reports them.
#[derive(Serialize)]
pub(crate) struct Passages {
    chat: String,
    count: usize,
    sources: Vec<String>,
}

/// One answer in one JSON body: the content of the SSE events for the same
/// question, so a client that cannot read a stream gets the same answer.
#[derive(Serialize)]
pub(crate) struct QuickAnswer {
    chat_id: String,
    question: String,
    passages: Passages,
    /// The answer text as the `text` events stream it, citations removed.
    answer: String,
    citations: Vec<Citation>,
}

/// Answers a question with one JSON response. The model call is the one the
/// streaming endpoint makes; only the events' destination differs.
pub(crate) async fn quick_ask_question(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
    Body(body): Body<Question>,
) -> ApiResult<Json<QuickAnswer>> {
    let started = Instant::now();
    check_question(&body.question)?;
    check_notebook(&state, &slug, body.chat.as_deref()).await?;

    let mut answer = String::new();
    let mut citations = Vec::new();
    let mut passages = None;
    let asked = answer_question(state, slug, body, started, |event| match event {
        AnswerEvent::Passages {
            chat,
            count,
            sources,
        } => {
            passages = Some(Passages {
                chat,
                count,
                sources,
            });
        }
        AnswerEvent::Text(text) => answer.push_str(&text),
        AnswerEvent::Citation(citation) => citations.push(citation),
        // A one-shot client cannot show reasoning as it arrives.
        AnswerEvent::Thinking(_) => {}
    });
    // Dropping the future on timeout closes the model stream. The turn is only
    // saved after the last token, so a timed-out answer leaves no trace.
    let answered = match tokio::time::timeout(QUICK_ASK_TIMEOUT, asked).await {
        Ok(result) => result?,
        Err(_) => {
            return Err(ApiError(
                StatusCode::GATEWAY_TIMEOUT,
                "The answer took longer than a minute. Try again, or ask a shorter question."
                    .into(),
            ));
        }
    };
    let passages = passages.unwrap_or(Passages {
        chat: answered.chat.clone(),
        count: 0,
        sources: Vec::new(),
    });
    Ok(Json(QuickAnswer {
        chat_id: answered.chat,
        question: answered.question,
        passages,
        answer,
        citations,
    }))
}

/// Answer text split by the core's citation parser, so the UI never parses markers itself.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum PieceView {
    Text {
        text: String,
    },
    /// Index into `TurnView::citations`.
    Cite {
        cite: usize,
    },
}

#[derive(Serialize)]
pub(crate) struct TurnView {
    ts: u64,
    question: String,
    model: String,
    pieces: Vec<PieceView>,
    citations: Vec<Citation>,
    timings: Timings,
    deep: bool,
    /// Pictures in the passages the answer cites.
    figures: Vec<FigureView>,
}

impl TurnView {
    fn new(answer: Answer, index: &Index) -> ApiResult<TurnView> {
        let figures = cited_figures(index, &answer.citations)?;
        Ok(TurnView {
            figures,
            ..TurnView::from(answer)
        })
    }
}

/// Text with citation markers, split into text and numbered citations.
pub(crate) fn pieces(text: &str) -> Vec<PieceView> {
    let mut parser = cite::Parser::default();
    let mut pieces = parser.feed(text);
    pieces.extend(parser.finish());
    let mut next_cite = 0;
    pieces
        .into_iter()
        .map(|p| match p {
            Piece::Text(text) => PieceView::Text { text },
            Piece::Cite { .. } => {
                next_cite += 1;
                PieceView::Cite {
                    cite: next_cite - 1,
                }
            }
        })
        .collect()
}

impl From<Answer> for TurnView {
    fn from(a: Answer) -> Self {
        TurnView {
            ts: a.ts,
            question: a.question,
            model: a.model,
            pieces: pieces(&a.text),
            citations: a.citations,
            timings: a.timings,
            deep: a.deep,
            figures: Vec::new(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct ChatSummary {
    pub(crate) id: String,
    /// The conversation's first question.
    pub(crate) title: String,
    pub(crate) turns: usize,
    pub(crate) updated: u64,
}

pub(crate) async fn list_chats(
    State(state): State<AppState>,
    UrlPath(slug): UrlPath<String>,
) -> ApiResult<Json<Vec<ChatSummary>>> {
    blocking(move || {
        let nb = open_notebook(&state, &slug)?;
        let mut out = Vec::new();
        for item in nb.items("chats", "jsonl")? {
            let turns = read_chat(&nb, &item.id)?;
            let Some(first) = turns.first() else {
                continue;
            };
            out.push(ChatSummary {
                title: first.question.clone(),
                turns: turns.len(),
                id: item.id,
                updated: item.updated,
            });
        }
        Ok(Json(out))
    })
    .await
}

/// A conversation's turns; none for a conversation not started yet.
pub(crate) async fn chat(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<Json<Vec<TurnView>>> {
    blocking(move || {
        let nb = open_notebook(&state, &slug)?;
        let index = Index::open(&nb.index_path())?;
        read_chat(&nb, &id)?
            .into_iter()
            .map(|answer| TurnView::new(answer, &index))
            .collect::<ApiResult<_>>()
            .map(Json)
    })
    .await
}

pub(crate) async fn export_chat(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<Response> {
    blocking(move || {
        let nb = open_notebook(&state, &slug)?;
        let turns = read_chat(&nb, &id)?;
        if turns.is_empty() {
            return Err(ApiError(
                StatusCode::NOT_FOUND,
                "This conversation is empty.".into(),
            ));
        }
        let markdown = export::chat_markdown(&nb, &turns);
        let filename = format!("{slug}-{id}.md");
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/markdown; charset=utf-8"),
        );
        if let Ok(disposition) = HeaderValue::from_str(&format!(
            "attachment; filename=\"{}\"",
            filename.replace('"', "")
        )) {
            headers.insert(header::CONTENT_DISPOSITION, disposition);
        }
        Ok((headers, markdown).into_response())
    })
    .await
}

#[derive(Deserialize)]
pub(crate) struct ChatEmail {
    /// One or more mailboxes, separated by commas or semicolons.
    to: String,
    format: MailFormat,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MailFormat {
    Markdown,
    Html,
    Plain,
}

#[derive(Serialize)]
pub(crate) struct Sent {
    sent: bool,
}

/// Sends a saved conversation through the SMTP server from Settings, as
/// Markdown, HTML or plain text. The notebook is read and rendered without its
/// lock, before the network send.
pub(crate) async fn email_chat(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
    Body(body): Body<ChatEmail>,
) -> ApiResult<Json<Sent>> {
    let config = state.settings().email.clone().ok_or_else(|| {
        ApiError(
            StatusCode::BAD_REQUEST,
            "Configure email in Settings first.".into(),
        )
    })?;
    let recipients = email::recipients(&body.to, email::RECIPIENTS_MAX)?;
    let key = format!("{slug}/email");
    let (subject, text, html) = {
        let state = state.clone();
        let format = body.format;
        blocking(move || {
            let nb = open_notebook(&state, &slug)?;
            let turns = read_chat(&nb, &id)?;
            let Some(first) = turns.first() else {
                return Err(ApiError(
                    StatusCode::NOT_FOUND,
                    "This conversation is empty.".into(),
                ));
            };
            let subject = subject(first);
            let (text, html) = match format {
                MailFormat::Markdown => {
                    let markdown = export::chat_markdown(&nb, &turns);
                    (markdown.clone(), export::preformatted_html(&markdown))
                }
                MailFormat::Plain => {
                    let plain = export::chat_plain(&nb, &turns);
                    (plain.clone(), export::preformatted_html(&plain))
                }
                MailFormat::Html => (
                    export::chat_plain(&nb, &turns),
                    export::chat_html(&nb, &turns),
                ),
            };
            let (text, html) = fit(text, html, email::BODY_MAX, CHAT_TOO_LONG);
            Ok((subject, text, html))
        })
        .await?
    };

    state
        .tracked(&key, "Sending the conversation by email", async {
            for to in &recipients {
                email::send(&config, to, &subject, &text, &html).await?;
            }
            Ok(Json(Sent { sent: true }))
        })
        .await
}

/// Fits both versions of a message into the email body cap. An over-long
/// message keeps its first part and `note`; the HTML version is rebuilt from
/// the shortened text so the two versions agree.
pub(crate) fn fit(text: String, html: String, max: usize, note: &str) -> (String, String) {
    if text.len() + html.len() <= max {
        return (text, html);
    }
    let mut keep = text.len().min(max / 2);
    loop {
        while keep > 0 && !text.is_char_boundary(keep) {
            keep -= 1;
        }
        let mut shortened = text[..keep].to_string();
        shortened.push_str(note);
        let html = export::preformatted_html(&shortened);
        if shortened.len() + html.len() <= max || keep == 0 {
            return (shortened, html);
        }
        keep /= 2;
    }
}

/// The first question becomes the subject; whitespace collapses so a line
/// break can't end the header early, and a very long question is shortened.
fn subject(turn: &Answer) -> String {
    let question = turn
        .question
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut subject = format!("MaddyLab: {question}");
    if subject.chars().count() > 120 {
        subject = subject.chars().take(117).collect::<String>() + "...";
    }
    subject
}

pub(crate) async fn delete_chat(
    State(state): State<AppState>,
    UrlPath((slug, id)): UrlPath<(String, String)>,
) -> ApiResult<StatusCode> {
    blocking(move || {
        let lock = state.lock_for(&slug);
        let _guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        open_notebook(&state, &slug)?.delete_item("chats", &id, "jsonl")?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::tests::test_state;

    #[tokio::test(flavor = "multi_thread")]
    async fn a_question_waiting_for_the_notebook_keeps_what_was_added_meanwhile() {
        let (state, library) = test_state("ask-race");
        let mut nb = Notebook::open_or_create(&library.join("history"), "History").unwrap();
        nb.add_text("Westphalia", "The Peace of Westphalia was signed in 1648.")
            .unwrap();
        Index::open_synced(&nb).unwrap();
        // The question arrives during a slow upload, which holds the lock.
        let lock = state.lock_for("history");
        let guard = lock.lock().unwrap();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let asking = tokio::spawn(run_ask(
            state.clone(),
            "history".to_string(),
            Question {
                question: "When was the peace signed?".to_string(),
                deep: false,
                model: Some("heabsy::some-model".to_string()),
                thinking: None,
                chat: None,
            },
            Instant::now(),
            tx,
        ));
        std::thread::sleep(Duration::from_millis(200));
        // The upload indexes its source, whose vectors took time to make.
        nb.add_text("Augsburg", "The Peace of Augsburg came earlier, in 1555.")
            .unwrap();
        let (mut index, _) = Index::open_synced(&nb).unwrap();
        let rows = index.unembedded(100).unwrap();
        index
            .store_vectors(&rows, &vec![vec![0.0; 4]; rows.len()])
            .unwrap();
        let vectors = index.vector_count().unwrap();
        drop(guard);
        // It stops at the model, which has no key here.
        let _ = asking.await;
        let index = Index::open(&nb.index_path()).unwrap();
        assert_eq!(index.vector_count().unwrap(), vectors);
    }

    #[test]
    fn an_over_long_message_keeps_its_first_part_and_a_note() {
        let text = "Line one.\n".repeat(200);
        let html = export::preformatted_html(&text);
        let (text, html) = fit(text, html, 1024, CHAT_TOO_LONG);
        assert!(
            text.len() + html.len() <= 1024,
            "{}",
            text.len() + html.len()
        );
        assert!(text.starts_with("Line one."), "{text}");
        assert!(text.contains("too long to email in full"), "{text}");
        assert!(html.starts_with("<pre"), "{html}");
        // The cut lands on a character boundary even for multi-byte text.
        let multibyte = "é".repeat(500);
        let (text, _) = fit(
            multibyte.clone(),
            export::preformatted_html(&multibyte),
            1024,
            CHAT_TOO_LONG,
        );
        assert!(text.len() + export::preformatted_html(&text).len() <= 1024);
    }
}
