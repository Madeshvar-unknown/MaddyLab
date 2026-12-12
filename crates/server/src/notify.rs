//! Notifications for work that finishes while the reader is looking at
//! something else. A small in-memory feed holds the last few, so a page that
//! polls can show them; the host can also take each one as it happens (the
//! desktop app asks the system for attention, a browser shows a notification).
//!
//! This is deliberately local: no VAPID keys, no push service, and nothing
//! leaves the machine.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};

use crate::AppState;

/// How many notifications a reader who comes back can still see.
const KEEP: usize = 32;

/// One thing that finished, as the page shows it.
#[derive(Clone, Debug, Serialize)]
pub struct Notification {
    pub id: u64,
    pub title: String,
    pub body: String,
    /// Unix seconds.
    pub at: u64,
}

/// The feed a client reads, with the id of this server process. Ids start
/// again at one after a restart, so a client keeps the id it saw beside this
/// and starts over when the process changes.
#[derive(Debug, Serialize)]
pub struct Feed {
    pub boot: u64,
    /// The newest id in the process, even when the filter excluded it. A
    /// client that sees a new `boot` starts just past this.
    pub latest: u64,
    pub notifications: Vec<Notification>,
}

/// Called once for each new notification, after it is in the feed.
pub type Sink = Arc<dyn Fn(&Notification) + Send + Sync>;

struct Inner {
    boot: u64,
    next: u64,
    feed: VecDeque<Notification>,
    sink: Option<Sink>,
}

/// The notifications of one server process.
#[derive(Clone)]
pub struct Notifications(Arc<Mutex<Inner>>);

impl Default for Notifications {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Inner {
            boot: boot_id(),
            next: 0,
            feed: VecDeque::new(),
            sink: None,
        })))
    }
}

impl Notifications {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds a notification and hands it to the sink, if one is set. The id is
    /// returned so a caller can point a client just past it.
    pub fn publish(&self, title: impl Into<String>, body: impl Into<String>) -> u64 {
        let (note, sink) = {
            let mut inner = self.lock();
            inner.next += 1;
            let note = Notification {
                id: inner.next,
                title: title.into(),
                body: body.into(),
                at: unix_now(),
            };
            inner.feed.push_back(note.clone());
            while inner.feed.len() > KEEP {
                inner.feed.pop_front();
            }
            (note, inner.sink.clone())
        };
        if let Some(sink) = sink {
            sink(&note);
        }
        note.id
    }

    /// What a host wants to do with each new notification, such as asking the
    /// window for attention.
    pub fn set_sink(&self, sink: Sink) {
        self.lock().sink = Some(sink);
    }

    /// Everything published after `after`; `after` 0 reads the whole feed.
    pub fn after(&self, after: u64) -> Feed {
        let inner = self.lock();
        Feed {
            boot: inner.boot,
            latest: inner.next,
            notifications: inner
                .feed
                .iter()
                .filter(|note| note.id > after)
                .cloned()
                .collect(),
        }
    }
}

/// A value that differs after a restart without asking the OS for a random
/// number: the wall clock in nanoseconds.
fn boot_id() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Deserialize)]
pub(crate) struct After {
    #[serde(default)]
    pub(crate) after: u64,
}

/// `GET /api/v1/notifications?after=<id>`.
pub(crate) async fn list(State(state): State<AppState>, Query(query): Query<After>) -> Json<Feed> {
    Json(state.notifications.after(query.after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_rise_and_after_reads_only_newer_ones() {
        let notifications = Notifications::default();
        let first = notifications.publish("A job", "Finished.");
        let second = notifications.publish("A digest", "Sent.");
        assert_eq!(second, first + 1);

        let feed = notifications.after(0);
        assert_eq!(feed.notifications.len(), 2);
        assert_eq!(feed.notifications[0].title, "A job");
        assert!(feed.notifications[0].at > 0);
        assert!(feed.boot > 0);

        let newer = notifications.after(first);
        assert_eq!(newer.notifications.len(), 1);
        assert_eq!(newer.notifications[0].id, second);
        assert!(notifications.after(second).notifications.is_empty());
    }

    #[test]
    fn the_feed_keeps_only_the_latest_ones() {
        let notifications = Notifications::default();
        for n in 0..KEEP + 5 {
            notifications.publish(format!("Job {n}"), "Finished.");
        }
        let feed = notifications.after(0);
        assert_eq!(feed.notifications.len(), KEEP);
        assert_eq!(feed.notifications[0].title, "Job 5");
    }

    #[test]
    fn the_sink_sees_each_notification() {
        let notifications = Notifications::default();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        notifications.set_sink(Arc::new(move |note| {
            sink.lock().unwrap().push(note.title.clone());
        }));
        notifications.publish("A job", "Finished.");
        assert_eq!(*seen.lock().unwrap(), vec!["A job"]);
    }
}
