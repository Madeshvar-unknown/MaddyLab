//! Allowances for the routes that spend money or make someone else's server
//! work: Drive, image search and download, email, and quick ask. Each class
//! has its own bucket, so hammering one leaves the others alone. A server
//! someone else can reach is stopped from turning the token into an unlimited
//! model and search budget.
//!
//! The allowance belongs to the server process, and a server has one token,
//! so this is one allowance per token. Requests behind a reverse proxy share
//! it, which is the point: the token is the identity the server has. It stays
//! on for a loopback server too, since a proxy can put the same server on the
//! network; the quotas are far above what one reader does by hand.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::ApiError;

/// The route classes that get their own allowance.
#[derive(Clone, Copy)]
pub enum Limit {
    /// Google Drive search and document export.
    Drive,
    /// Image search and image download.
    Images,
    /// Sending a chat by email.
    Email,
    /// A question answered in one body instead of a stream.
    QuickAsk,
}

impl Limit {
    const ALL: [Self; 4] = [Self::Drive, Self::Images, Self::Email, Self::QuickAsk];

    /// How many calls in a row, and how fast they come back.
    fn quota(self) -> Quota {
        match self {
            Self::Drive => Quota {
                burst: 30.0,
                per_second: 2.0,
            },
            Self::Images => Quota {
                burst: 20.0,
                per_second: 1.0,
            },
            Self::Email => Quota {
                burst: 5.0,
                per_second: 0.2,
            },
            Self::QuickAsk => Quota {
                burst: 5.0,
                per_second: 0.5,
            },
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Drive => 0,
            Self::Images => 1,
            Self::Email => 2,
            Self::QuickAsk => 3,
        }
    }
}

#[derive(Clone, Copy)]
struct Quota {
    /// Calls allowed after a long quiet spell.
    burst: f64,
    /// Calls added per second while the class is used.
    per_second: f64,
}

/// A token bucket: full after a quiet spell, emptier with each call.
struct Bucket {
    tokens: f64,
    at: Instant,
}

impl Bucket {
    fn full(quota: Quota, at: Instant) -> Self {
        Self {
            tokens: quota.burst,
            at,
        }
    }

    /// Takes one call, or says how long until one is available.
    fn take(&mut self, quota: Quota, now: Instant) -> Result<(), Duration> {
        let elapsed = now.saturating_duration_since(self.at).as_secs_f64();
        self.tokens = (self.tokens + elapsed * quota.per_second).min(quota.burst);
        self.at = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            return Ok(());
        }
        Err(Duration::from_secs_f64(
            (1.0 - self.tokens) / quota.per_second,
        ))
    }
}

/// The allowances of one server.
pub struct Limits {
    buckets: Mutex<[Bucket; Limit::ALL.len()]>,
}

impl Limits {
    pub fn new() -> Self {
        let at = Instant::now();
        Self {
            buckets: Mutex::new(Limit::ALL.map(|limit| Bucket::full(limit.quota(), at))),
        }
    }

    fn take(&self, limit: Limit) -> Result<(), Duration> {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        buckets[limit.index()].take(limit.quota(), Instant::now())
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::new()
    }
}

/// Wraps one route, remembering which allowance it draws on.
pub async fn throttle(
    State((limits, limit)): State<(Arc<Limits>, Limit)>,
    request: Request,
    next: Next,
) -> Response {
    match limits.take(limit) {
        Ok(()) => next.run(request).await,
        Err(wait) => {
            let seconds = wait.as_secs_f64().ceil().max(1.0) as u64;
            let mut response = ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                format!("Too many requests. Try again in {seconds} s."),
            )
            .into_response();
            if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, value);
            }
            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_allows_its_burst_then_asks_to_wait() {
        let quota = Quota {
            burst: 2.0,
            per_second: 1.0,
        };
        let now = Instant::now();
        let mut bucket = Bucket::full(quota, now);
        assert!(bucket.take(quota, now).is_ok());
        assert!(bucket.take(quota, now).is_ok());
        let wait = bucket.take(quota, now).unwrap_err();
        assert!(
            wait > Duration::ZERO && wait <= Duration::from_secs(1),
            "{wait:?}"
        );
    }

    #[test]
    fn a_waiting_bucket_refills_but_never_past_its_burst() {
        let quota = Quota {
            burst: 1.0,
            per_second: 1.0,
        };
        let start = Instant::now();
        let mut bucket = Bucket::full(quota, start);
        assert!(bucket.take(quota, start).is_ok());
        assert!(bucket.take(quota, start).is_err());

        let half = start + Duration::from_millis(500);
        let wait = bucket.take(quota, half).unwrap_err();
        assert!(
            wait >= Duration::from_millis(400) && wait <= Duration::from_millis(600),
            "{wait:?}"
        );

        let later = start + Duration::from_secs(60);
        assert!(bucket.take(quota, later).is_ok());
        assert!(bucket.take(quota, later).is_err(), "the bucket overflowed");
    }

    #[test]
    fn each_class_has_its_own_allowance() {
        let limits = Limits::new();
        for _ in 0..5 {
            assert!(limits.take(Limit::QuickAsk).is_ok());
        }
        assert!(limits.take(Limit::QuickAsk).is_err());
        assert!(limits.take(Limit::Drive).is_ok());
        assert!(limits.take(Limit::Images).is_ok());
        assert!(limits.take(Limit::Email).is_ok());
    }
}
