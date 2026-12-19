//! Background jobs: what each queued piece of work is doing, and the failures
//! a reader should still see after the work has stopped.
//!
//! Work tied to a source or a notebook's embedding reports itself on that
//! source's meta line or under the source list. Work that has no such place
//! (fetching a Google Doc, sending a conversation by email) records a labelled
//! failure that the notebook view lists until it is forgotten.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{ApiResult, AppState};

/// How long a stopped job stays in the map. Active work never expires on its
/// own; a failure is kept this long so someone who looked away still sees it.
const KEEP_STOPPED: Duration = Duration::from_secs(10 * 60);

/// How far a recording, a transcription, OCR of a scan, or a notebook's embedding got.
#[cfg_attr(not(feature = "local-models"), allow(dead_code))]
#[derive(Clone, Serialize)]
#[serde(tag = "stage", rename_all = "lowercase")]
pub(crate) enum Progress {
    /// Behind another recording or transcription.
    Waiting,
    /// Fetching a speech model, which happens once.
    Downloading { done: u64, total: u64 },
    /// Lines read aloud so far.
    Speaking { done: usize, total: usize },
    /// Seconds transcribed so far, of the total when the file states it.
    Listening { done: f64, total: Option<f64> },
    /// Chunks embedded for search by meaning, of the notebook's total.
    Embedding { done: u64, total: u64 },
    /// Pages of a scanned PDF read by OCR so far.
    Reading { done: usize, total: usize },
    /// Stopped with this problem.
    Failed { problem: String },
}

/// A job that stopped, shown in the notebook view. `what` names the work in
/// words; `problem` is the same message the request would have returned, and
/// carries no token or local path.
#[derive(Clone, Serialize)]
pub(crate) struct Failure {
    pub(crate) what: String,
    pub(crate) problem: String,
}

struct Job {
    progress: Progress,
    /// Present for work that has no source or embedding line of its own.
    label: Option<String>,
    /// When the job last changed, for expiring stopped work.
    at: Instant,
}

impl Job {
    fn new(progress: Progress, label: Option<String>) -> Self {
        Self {
            progress,
            label,
            at: Instant::now(),
        }
    }
}

/// Every job, by "slug/..." key. Active work is kept until it finishes; a
/// failure is dropped `KEEP_STOPPED` after it stopped, so a long-lived server
/// doesn't accumulate old failures.
#[derive(Default)]
pub(crate) struct Jobs {
    map: Mutex<HashMap<String, Job>>,
}

impl Jobs {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Drops failures that have been stopped long enough to forget.
    fn prune(jobs: &mut HashMap<String, Job>) {
        let now = Instant::now();
        jobs.retain(|_, job| {
            !matches!(job.progress, Progress::Failed { .. })
                || now.saturating_duration_since(job.at) < KEEP_STOPPED
        });
    }

    /// Marks a job as queued; false when it is already under way.
    #[cfg_attr(not(feature = "local-models"), allow(dead_code))]
    pub(crate) fn claim(&self, key: &str) -> bool {
        let mut jobs = self.lock();
        Self::prune(&mut jobs);
        if jobs.contains_key(key) {
            return false;
        }
        jobs.insert(key.to_string(), Job::new(Progress::Waiting, None));
        true
    }

    /// Starts a job whose failure belongs in the notebook's list, replacing an
    /// older failure for the same key.
    pub(crate) fn begin(&self, key: &str, what: &str) {
        let mut jobs = self.lock();
        Self::prune(&mut jobs);
        jobs.insert(
            key.to_string(),
            Job::new(Progress::Waiting, Some(what.to_string())),
        );
    }

    pub(crate) fn get(&self, key: &str) -> Option<Progress> {
        let mut jobs = self.lock();
        Self::prune(&mut jobs);
        jobs.get(key).map(|job| job.progress.clone())
    }

    pub(crate) fn report(&self, key: &str, stage: Progress) {
        let mut jobs = self.lock();
        let now = Instant::now();
        match jobs.get_mut(key) {
            Some(job) => {
                job.progress = stage;
                job.at = now;
            }
            None => {
                jobs.insert(key.to_string(), Job::new(stage, None));
            }
        }
    }

    pub(crate) fn finish(&self, key: &str) {
        self.lock().remove(key);
    }

    /// The labelled failures for one notebook, alphabetically by what failed.
    pub(crate) fn failures(&self, slug: &str) -> Vec<Failure> {
        let mut jobs = self.lock();
        Self::prune(&mut jobs);
        let prefix = format!("{slug}/");
        let mut failures: Vec<Failure> = jobs
            .iter()
            .filter(|(key, _)| key.starts_with(&prefix))
            .filter_map(|(_, job)| match (&job.label, &job.progress) {
                (Some(what), Progress::Failed { problem }) => Some(Failure {
                    what: what.clone(),
                    problem: problem.clone(),
                }),
                _ => None,
            })
            .collect();
        failures.sort_by(|a, b| a.what.cmp(&b.what));
        failures
    }
}

impl AppState {
    /// Marks a job as queued; false when it is already under way.
    #[cfg_attr(not(feature = "local-models"), allow(dead_code))]
    pub(crate) fn claim_job(&self, key: &str) -> bool {
        self.jobs.claim(key)
    }

    pub(crate) fn job(&self, key: &str) -> Option<Progress> {
        self.jobs.get(key)
    }

    #[cfg_attr(not(feature = "local-models"), allow(dead_code))]
    pub(crate) fn report(&self, key: &str) -> impl Fn(Progress) + Send + Sync + 'static {
        let (jobs, key) = (self.jobs.clone(), key.to_string());
        move |stage| jobs.report(&key, stage)
    }

    #[cfg_attr(not(feature = "local-models"), allow(dead_code))]
    pub(crate) fn finish_job(&self, key: &str) {
        self.jobs.finish(key);
    }

    pub(crate) fn job_failures(&self, slug: &str) -> Vec<Failure> {
        self.jobs.failures(slug)
    }

    /// Runs work and records a failure in the notebook's list for a while, so
    /// a fetch or a send that fails after the reader leaves isn't a silent
    /// no-op. Success leaves nothing behind.
    pub(crate) async fn tracked<T>(
        &self,
        key: &str,
        what: &str,
        work: impl std::future::Future<Output = ApiResult<T>>,
    ) -> ApiResult<T> {
        self.jobs.begin(key, what);
        match work.await {
            Ok(value) => {
                self.jobs.finish(key);
                self.notifications.publish("Background work finished", what);
                Ok(value)
            }
            Err(e) => {
                self.jobs.report(
                    key,
                    Progress::Failed {
                        problem: e.1.clone(),
                    },
                );
                self.notifications
                    .publish("Background work failed", format!("{what}: {}", e.1));
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn age(jobs: &Jobs, key: &str) {
        let mut map = jobs.lock();
        let job = map.get_mut(key).expect("a job to age");
        job.at = Instant::now()
            .checked_sub(KEEP_STOPPED + Duration::from_secs(1))
            .expect("the machine has been up longer than the test window");
    }

    #[test]
    fn a_job_runs_from_waiting_to_finished() {
        let jobs = Jobs::default();
        assert!(jobs.claim("birds/sources/a"));
        assert!(!jobs.claim("birds/sources/a"));
        jobs.report("birds/sources/a", Progress::Reading { done: 1, total: 3 });
        assert!(matches!(
            jobs.get("birds/sources/a"),
            Some(Progress::Reading { done: 1, total: 3 })
        ));
        jobs.finish("birds/sources/a");
        assert!(jobs.get("birds/sources/a").is_none());
    }

    #[test]
    fn a_labelled_failure_is_listed_for_its_notebook_until_it_expires() {
        let jobs = Jobs::default();
        jobs.begin("birds/gdoc", "Adding the Google Doc");
        jobs.report(
            "birds/gdoc",
            Progress::Failed {
                problem: "That Google Doc wasn't found.".into(),
            },
        );
        let failures = jobs.failures("birds");
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].what, "Adding the Google Doc");
        assert_eq!(failures[0].problem, "That Google Doc wasn't found.");
        assert!(jobs.failures("other").is_empty());

        age(&jobs, "birds/gdoc");
        assert!(jobs.failures("birds").is_empty());
        assert!(jobs.get("birds/gdoc").is_none());
    }

    #[test]
    fn a_source_failure_is_not_repeated_in_the_notebook_list() {
        let jobs = Jobs::default();
        jobs.claim("birds/sources/a");
        jobs.report(
            "birds/sources/a",
            Progress::Failed {
                problem: "No text was found on the scanned pages.".into(),
            },
        );
        assert!(jobs.failures("birds").is_empty());
    }

    #[test]
    fn a_failed_job_can_be_claimed_again_after_it_expires() {
        let jobs = Jobs::default();
        jobs.begin("birds/email", "Sending the conversation by email");
        jobs.report(
            "birds/email",
            Progress::Failed {
                problem: "The mail server refused the message.".into(),
            },
        );
        assert_eq!(jobs.failures("birds").len(), 1);

        age(&jobs, "birds/email");
        assert!(jobs.claim("birds/email"));
    }
}
