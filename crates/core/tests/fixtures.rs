//! SB-061: a library and settings file written by MaddyLab 0.2.1 must keep
//! opening, reading and exporting after every later change to the formats.
//!
//! The fixture is a checked-in copy under `tests/fixtures/v0.2.1`, so these
//! tests fail the moment a rename, a missing `#[serde(default)]`, or a
//! non-rebuilding index change breaks old data. Each test copies the library
//! first because it writes an index and change log while it works.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use maddylab_core::ask::{Answer, Guide};
use maddylab_core::export;
use maddylab_core::index::Index;
use maddylab_core::notebook::{Goal, Length, Notebook, Source, SourceKind};
use maddylab_core::search::{Backend, ImageBackend};
use maddylab_core::settings::{Settings, Thinking};
use maddylab_core::study::{Kind, StudySet};

/// The checked-in 0.2.1 files.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v0.2.1")
}

/// A fresh copy of the fixture library, at a path only this test uses.
fn copied_library(name: &str) -> Notebook {
    let dir = fixtures().join("library/rust-ownership");
    let dest = std::env::temp_dir().join(format!("maddylab-fixture-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    copy_dir(&dir, &dest);
    Notebook::open(&dest).unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn the_0_2_1_fixture_library_opens_and_indexes_its_sources() {
    let nb = copied_library("open");
    assert_eq!(nb.title, "Rust Ownership");
    assert_eq!(nb.chat.goal, Goal::Tutor);
    assert_eq!(nb.chat.length, Length::Longer);
    assert_eq!(nb.chat.model.as_deref(), Some("deepseek-chat"));
    assert_eq!(nb.chat.thinking, Some(Thinking::High));

    let kinds: Vec<SourceKind> = nb.sources.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![SourceKind::Web, SourceKind::Markdown, SourceKind::Text]
    );
    let letters: Vec<&str> = nb.sources.iter().map(|s| s.letter.as_str()).collect();
    assert_eq!(letters, ["A", "B", "C"]);
    // 0.2.1 left an unexcluded source's `excluded` out of the file.
    assert!(nb.sources.iter().all(|s| !s.excluded));
    assert_eq!(
        nb.sources[0].url.as_deref(),
        Some("https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html")
    );

    // Every source reads back without a network or a model.
    for source in &nb.sources {
        let doc = nb.extract(source).unwrap();
        assert!(!doc.text.is_empty(), "{} is empty", source.title);
    }

    // The derived index was not in the fixture; opening rebuilds all of it.
    let (index, report) = Index::open_synced(&nb).unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.added.len(), nb.sources.len());
    assert!(index.chunk_count().unwrap() > 0);
    let hits = index.search("borrowing", 10).unwrap();
    assert!(!hits.is_empty(), "the old text is not searchable");
    assert!(
        hits.iter()
            .all(|h| nb.sources.iter().any(|s| s.id == h.source_id))
    );
}

#[test]
fn the_0_2_1_fixture_source_kinds_all_still_read() {
    // A source kind that 0.2.1 wrote and a later release renamed or dropped
    // would make an old notebook.toml unopenable, so every old value is read
    // back here. The fixture library only carries the three kinds whose files
    // are checked in; this covers the rest without their bytes.
    let old = [
        ("pdf", SourceKind::Pdf),
        ("markdown", SourceKind::Markdown),
        ("text", SourceKind::Text),
        ("web", SourceKind::Web),
        ("docx", SourceKind::Docx),
        ("epub", SourceKind::Epub),
        ("youtube", SourceKind::Youtube),
        ("audio", SourceKind::Audio),
    ];
    for (name, kind) in old {
        let raw = format!(
            r#"{{"id":"3a5c1e0f9b7d","title":"t","kind":"{name}","file":"f","letter":"A","color":0}}"#
        );
        let source: Source = serde_json::from_str(&raw).unwrap();
        assert_eq!(source.kind, kind, "kind {name} changed");
        assert!(!source.excluded);
    }
}

#[test]
fn the_0_2_1_fixture_settings_load_with_their_keys_and_profiles() {
    let settings = Settings::load_from(&fixtures().join("settings.toml")).unwrap();
    assert_eq!(settings.chat_model.as_deref(), Some("deepseek-chat"));
    assert_eq!(settings.helper_model.as_deref(), Some("deepseek-chat"));
    assert_eq!(settings.thinking, Thinking::Medium);
    assert_eq!(
        settings.model_server.as_deref(),
        Some("http://192.168.1.20:11434")
    );
    assert_eq!(settings.profiles.len(), 2);
    assert_eq!(settings.profiles[0].name, "Fast");
    assert_eq!(settings.profiles[1].thinking, Thinking::High);
    assert_eq!(
        settings.keys.get("DEEPSEEK_API_KEY").map(String::as_str),
        Some("sk-fixture-00000000000000000000000000000000")
    );
    assert_eq!(settings.search.backend, Backend::SearXng);
    assert_eq!(
        settings.search.searxng_url.as_deref(),
        Some("http://localhost:8888")
    );

    // Fields added after 0.2.1 fall back to their defaults rather than
    // failing the file.
    assert_eq!(settings.image_backend, ImageBackend::DuckDuckGo);
    assert_eq!(settings.google_cx, None);
    assert!(settings.google.is_none());
    assert!(settings.email.is_none());

    // Saving without touching anything keeps the file's meaning.
    let saved = std::env::temp_dir()
        .join(format!("maddylab-fixture-settings-{}", std::process::id()))
        .join("settings.toml");
    settings.save_to(&saved).unwrap();
    assert_eq!(Settings::load_from(&saved).unwrap(), settings);
}

#[test]
fn the_0_2_1_fixture_study_sets_still_load_and_are_reviewable() {
    let nb = copied_library("study");

    let raw = std::fs::read_to_string(nb.item_path("studio", "7f3a2c9d", "json").unwrap()).unwrap();
    let mut deck: StudySet = serde_json::from_str(&raw).unwrap();
    assert_eq!(deck.kind, Kind::Flashcards);
    assert_eq!(deck.topic, "ownership");
    assert_eq!(deck.cards.len(), 2);
    let cited = deck.cards[0].citation.as_ref().unwrap();
    assert_eq!((cited.letter.as_str(), cited.verified), ("A", true));
    assert_eq!(deck.due(0), 1);
    deck.review(0, true, 1_000).unwrap();
    assert_eq!(
        (deck.cards[0].level, deck.cards[0].due),
        (2, 1_000 + 3 * 86_400)
    );

    let raw = std::fs::read_to_string(nb.item_path("studio", "2e4b6a1c", "json").unwrap()).unwrap();
    let mut quiz: StudySet = serde_json::from_str(&raw).unwrap();
    assert_eq!(quiz.kind, Kind::Quiz);
    assert_eq!(quiz.questions.len(), 2);
    assert_eq!(quiz.attempts.len(), 1);
    let score = quiz.record(vec![Some(0), Some(1)], 2_000).unwrap();
    assert_eq!(score, 2);
    assert_eq!(quiz.attempts.len(), 2);
}

#[test]
fn the_0_2_1_fixture_chat_and_guide_still_render() {
    let nb = copied_library("chat");
    let raw = std::fs::read_to_string(nb.item_path("chats", "a1b2c3d4", "jsonl").unwrap()).unwrap();
    let turns: Vec<Answer> = raw
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[1].timings.first_token_ms, None);

    let markdown = export::chat_markdown(&nb, &turns);
    assert!(markdown.starts_with("# Rust Ownership\n"), "{markdown}");
    assert!(markdown.contains("## 1. What does ownership mean in Rust?"));
    assert!(
        markdown.contains("**[A] Understanding Ownership**"),
        "{markdown}"
    );
    assert!(
        markdown.contains("quote not verified in source"),
        "{markdown}"
    );
    let plain = export::chat_plain(&nb, &turns);
    assert!(plain.contains("[1]"), "{plain}");
    let html = export::chat_html(&nb, &turns);
    assert!(
        html.contains("Rust Ownership") && html.contains("<sup>"),
        "{html}"
    );

    let raw = std::fs::read_to_string(nb.dir.join("guide.json")).unwrap();
    let guide: Guide = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        guide.sources,
        ["3a5c1e0f9b7d", "9f2b7c4d1e80", "0c7d8e5a2b41"]
    );
    assert_eq!(guide.questions.len(), 3);
    assert!(guide.citations.iter().all(|c| c.verified));
}

#[test]
fn the_0_2_1_fixture_library_exports_and_imports_again() {
    let nb = copied_library("export");
    let mut zip = Cursor::new(Vec::new());
    export::notebook_zip(&nb, &mut zip).unwrap();

    let dest = std::env::temp_dir().join(format!("maddylab-fixture-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dest);
    let restored = export::notebook_unzip(zip.get_ref(), &dest, 200 * 1024 * 1024).unwrap();

    assert_eq!(restored.title, nb.title);
    assert_eq!(restored.chat, nb.chat);
    assert_eq!(restored.sources, nb.sources);
    assert_eq!(
        restored.read_note("5b1d9c3e").unwrap().0,
        "Ownership checklist"
    );
    assert!(
        restored
            .item_path("chats", "a1b2c3d4", "jsonl")
            .unwrap()
            .is_file()
    );
    assert!(
        restored
            .item_path("studio", "7f3a2c9d", "json")
            .unwrap()
            .is_file()
    );
    assert!(
        restored
            .item_path("studio", "2e4b6a1c", "json")
            .unwrap()
            .is_file()
    );
    assert!(restored.dir.join("guide.json").is_file());
}
