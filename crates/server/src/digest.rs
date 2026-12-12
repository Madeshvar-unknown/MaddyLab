//! Scheduled digests: one email listing the chats and notes added since the
//! last digest, per notebook.
//!
//! The schedule is measured from the last send, not from a wall-clock time, so
//! a restart or a time-zone change can't move it. The state lives beside
//! `settings.toml` in `digest.json`, never in it: the file holds mailboxes and
//! watermarks, not SMTP credentials.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use maddylab_core::email;
use maddylab_core::notebook::{Change, ChangeKind, Notebook};
use maddylab_core::secrets::Secrets;
use maddylab_core::settings::{Cadence, Settings};
use maddylab_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::chats::{fit, read_chat};
use crate::notify::Notifications;

/// Durable digest state, beside the settings file.
const STATE_FILE: &str = "digest.json";
/// How often the loop looks; a digest goes out only when its cadence is up.
const TICK: Duration = Duration::from_secs(60 * 60);
/// One notebook's change log is read in one pass. A larger log is picked up on
/// the next tick from the last change that did fit.
const CHANGES_MAX: usize = 10_000;
const DIGEST_TOO_LONG: &str =
    "\n\nThis digest is too long to email in full. Open MaddyLab to read the rest.";

/// What the digest loop remembers between runs.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct DigestState {
    /// Unix seconds of the last digest, or zero before the first baseline.
    #[serde(default)]
    pub last_run: u64,
    /// One past the last change included in a digest, by notebook slug.
    #[serde(default)]
    pub notebooks: BTreeMap<String, u64>,
}

impl DigestState {
    fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let raw = serde_json::to_string_pretty(self).map_err(|e| Error::Invalid(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, raw)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    /// A first run (no state yet) is always due; after that, one cadence after
    /// the last send.
    fn due(&self, cadence: Cadence, now: u64) -> bool {
        self.last_run == 0 || now >= self.last_run.saturating_add(cadence.seconds())
    }
}

/// What one turn of the loop did, so a test can tell "off" from "nothing new".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// No digest or no SMTP server is configured.
    Off,
    /// The cadence hasn't come round yet.
    NotDue,
    /// The first run recorded where each notebook stands; nothing was sent.
    Baseline,
    /// The cadence was up and nothing new happened; only the clock moved.
    Empty,
    Sent {
        notebooks: usize,
        items: usize,
    },
}

/// Starts the hourly digest loop on the current Tokio runtime.
pub fn spawn(
    library: PathBuf,
    settings_path: PathBuf,
    secrets: Secrets,
    notifications: Notifications,
) {
    tokio::spawn(run_loop(library, settings_path, secrets, notifications));
}

/// The digest loop itself, for a host that owns its own runtime (the desktop
/// app) and so can't call [`spawn`].
pub async fn run_loop(
    library: PathBuf,
    settings_path: PathBuf,
    secrets: Secrets,
    notifications: Notifications,
) {
    let mut ticker = tokio::time::interval(TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        match run_once(&library, &settings_path, &secrets, unix_now()).await {
            Ok(Outcome::Sent { notebooks, items }) => {
                println!("MaddyLab digest: sent {items} new item(s) from {notebooks} notebook(s).");
                notifications.publish(
                    "Your digest is ready",
                    format!("{items} new item(s) from {notebooks} notebook(s), sent by email."),
                );
            }
            Ok(_) => {}
            Err(e) => eprintln!("MaddyLab digest: {e}"),
        }
    }
}

/// One turn of the loop, with the clock passed in so a test needn't wait a day.
pub(crate) async fn run_once(
    library: &Path,
    settings_path: &Path,
    secrets: &Secrets,
    now: u64,
) -> Result<Outcome> {
    let settings = Settings::load_with(secrets, settings_path)?;
    let (Some(digest), Some(mail)) = (settings.digest.as_ref(), settings.email.as_ref()) else {
        return Ok(Outcome::Off);
    };
    let path = state_path(settings_path);
    let mut state = DigestState::load(&path);
    if !state.due(digest.cadence, now) {
        return Ok(Outcome::NotDue);
    }
    // The first run only records where each notebook stands, so turning a
    // digest on doesn't email every chat and note ever written.
    let baseline = state.last_run == 0;

    let mut scanned = Vec::new();
    let entries = match std::fs::read_dir(library) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // An empty library still moves the clock, so a later notebook
            // doesn't inherit a schedule from days ago.
            state.last_run = now;
            state.save(&path)?;
            return Ok(if baseline {
                Outcome::Baseline
            } else {
                Outcome::Empty
            });
        }
        Err(e) => return Err(e.into()),
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let Ok(nb) = Notebook::open(&dir) else {
            continue;
        };
        let slug = entry.file_name().to_string_lossy().into_owned();
        if baseline {
            state.notebooks.insert(slug, nb.change_watermark()?);
            continue;
        }
        let Some(watermark) = state.notebooks.get(&slug).copied() else {
            // A notebook made since the last digest starts now, so its whole
            // history isn't one surprise email.
            state.notebooks.insert(slug, nb.change_watermark()?);
            continue;
        };
        let changes = nb.changes_since(watermark, CHANGES_MAX)?;
        // One past the last change seen; a change made while the mail is in
        // flight is picked up next time rather than skipped.
        let next = changes.last().map(|change| change.ts.saturating_add(1));
        scanned.push((slug, nb, changes, next));
    }
    if baseline {
        state.last_run = now;
        state.save(&path)?;
        return Ok(Outcome::Baseline);
    }

    let mut sections = Vec::new();
    for (slug, nb, changes, next) in scanned {
        let section = Section::from_changes(&slug, &nb, changes);
        if section.is_empty() {
            // Sources and study sets don't go in a digest, but their changes
            // are behind us now.
            if let Some(next) = next {
                state.notebooks.insert(slug, next);
            }
        } else {
            sections.push(section);
        }
    }

    let items: usize = sections.iter().map(Section::len).sum();
    if sections.is_empty() {
        state.last_run = now;
        state.save(&path)?;
        return Ok(Outcome::Empty);
    }

    let subject = subject(&sections);
    let text = render(&sections);
    let html = maddylab_core::export::preformatted_html(&text);
    let (text, html) = fit(text, html, email::BODY_MAX, DIGEST_TOO_LONG);
    let recipients = email::recipients(&digest.to, email::RECIPIENTS_MAX)?;
    for to in &recipients {
        email::send(mail, to, &subject, &text, &html).await?;
    }

    // Only after every message went out: a crash before this save repeats one
    // digest, which is better than losing the only copy of it.
    let notebooks = sections.len();
    for section in sections {
        if let Some(next) = section.next {
            state.notebooks.insert(section.slug, next);
        }
    }
    state.last_run = now;
    state.save(&path)?;
    Ok(Outcome::Sent { notebooks, items })
}

/// One notebook's new material, in the order it was written.
struct Section {
    slug: String,
    title: String,
    chats: Vec<(String, String)>,
    notes: Vec<(String, String)>,
    /// Where to resume this notebook's log after the digest goes out.
    next: Option<u64>,
}

impl Section {
    fn from_changes(slug: &str, nb: &Notebook, changes: Vec<Change>) -> Self {
        let mut section = Self {
            slug: slug.to_string(),
            title: nb.title.clone(),
            chats: Vec::new(),
            notes: Vec::new(),
            next: changes.last().map(|change| change.ts.saturating_add(1)),
        };
        let mut seen = HashSet::new();
        for change in changes {
            if change.deleted || !seen.insert((change.kind, change.id.clone())) {
                continue;
            }
            match change.kind {
                ChangeKind::Chat => {
                    let question = read_chat(nb, &change.id)
                        .ok()
                        .and_then(|turns| turns.first().map(|turn| turn.question.clone()))
                        .filter(|question| !question.trim().is_empty());
                    if let Some(question) = question {
                        section.chats.push((change.id, question));
                    }
                }
                ChangeKind::Note => {
                    if let Ok((title, _)) = nb.read_note(&change.id) {
                        section.notes.push((change.id, title));
                    }
                }
                ChangeKind::Source | ChangeKind::Studio => {}
            }
        }
        section
    }

    fn is_empty(&self) -> bool {
        self.chats.is_empty() && self.notes.is_empty()
    }

    fn len(&self) -> usize {
        self.chats.len() + self.notes.len()
    }
}

fn subject(sections: &[Section]) -> String {
    let titles: Vec<String> = sections
        .iter()
        .map(|section| one_line(&section.title, 60))
        .collect();
    let subject = match titles.as_slice() {
        [one] => format!("MaddyLab digest: {one}"),
        _ if titles.len() <= 3 => format!("MaddyLab digest: {}", titles.join(", ")),
        _ => format!("MaddyLab digest: {} notebooks", titles.len()),
    };
    one_line(&subject, 120)
}

fn render(sections: &[Section]) -> String {
    let mut text = String::from("MaddyLab digest\n");
    for section in sections {
        text.push_str(&format!(
            "\n{}\n  Notebook: /n/{}\n",
            one_line(&section.title, 120),
            section.slug
        ));
        if !section.chats.is_empty() {
            text.push_str("  New chats\n");
            for (id, question) in &section.chats {
                text.push_str(&format!(
                    "  - {}\n    /n/{}?c={id}\n",
                    one_line(question, 160),
                    section.slug
                ));
            }
        }
        if !section.notes.is_empty() {
            text.push_str("  New notes\n");
            for (id, title) in &section.notes {
                text.push_str(&format!(
                    "  - {}\n    /n/{}?note={id}\n",
                    one_line(title, 160),
                    section.slug
                ));
            }
        }
    }
    text
}

/// Collapses whitespace so a title can't break a header or a line, and cuts a
/// very long one.
fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let mut short: String = flat.chars().take(max).collect();
    short.push('…');
    short
}

fn state_path(settings_path: &Path) -> PathBuf {
    settings_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(STATE_FILE)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("maddylab-digest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join(STATE_FILE)
    }

    #[test]
    fn state_round_trips_and_a_missing_file_is_empty() {
        let path = temp_path("state");
        assert_eq!(DigestState::load(&path), DigestState::default());

        let state = DigestState {
            last_run: 1_700_000_000,
            notebooks: BTreeMap::from([("history".into(), 42)]),
        };
        state.save(&path).unwrap();
        assert_eq!(DigestState::load(&path), state);
    }

    #[test]
    fn a_digest_is_due_one_cadence_after_the_last_send() {
        let mut state = DigestState::default();
        assert!(state.due(Cadence::Daily, 1));
        state.last_run = 1_000;
        assert!(!state.due(Cadence::Daily, 1_000 + 86_399));
        assert!(state.due(Cadence::Daily, 1_000 + 86_400));
        assert!(!state.due(Cadence::Weekly, 1_000 + 604_799));
        assert!(state.due(Cadence::Weekly, 1_000 + 604_800));
    }

    #[test]
    fn the_digest_names_only_new_chats_and_notes_with_relative_links() {
        let sections = vec![Section {
            slug: "history".into(),
            title: "History".into(),
            chats: vec![("c1".into(), "When was the peace signed?".into())],
            notes: vec![("n1".into(), "Causes of the war".into())],
            next: Some(9),
        }];
        assert_eq!(subject(&sections), "MaddyLab digest: History");
        let text = render(&sections);
        assert!(text.contains("History"), "{text}");
        assert!(text.contains("When was the peace signed?"), "{text}");
        assert!(text.contains("/n/history?c=c1"), "{text}");
        assert!(text.contains("Causes of the war"), "{text}");
        assert!(text.contains("/n/history?note=n1"), "{text}");
    }

    #[test]
    fn a_long_title_is_collapsed_and_cut_on_a_character_boundary() {
        let line = one_line("  Causes\n of\tthe war  ", 120);
        assert_eq!(line, "Causes of the war");
        let cut = one_line(&"é".repeat(10), 4);
        assert_eq!(cut.chars().count(), 5);
        assert!(cut.ends_with('…'));
    }
}
