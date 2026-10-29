use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const DOCUMENTED_STATUSES: &[u16] = &[200, 201, 400, 401, 403, 404, 409, 422, 429, 500, 503];
pub const KNOWN_CODES: &[&str] = &[
    "bad_request",
    "company_required",
    "unauthenticated",
    "forbidden",
    "not_found",
    "ticket_conflict",
    "ticket_in_stock",
    "event_id_reused",
    "conflict",
    "invalid",
    "internal",
    "timeout",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiAnswer {
    pub status: u16,
    pub code: Option<String>,
    pub field: Option<String>,
    pub message: Option<String>,
    pub ticket_id: Option<String>,
    pub retry_after: Option<Duration>,
    pub server_date: Option<DateTime<Utc>>,
}

impl ApiAnswer {
    pub fn status(status: u16) -> Self {
        ApiAnswer {
            status,
            code: None,
            field: None,
            message: None,
            ticket_id: None,
            retry_after: None,
            server_date: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseCause {
    KeyRejected,
    KeyForbidden,
    ScaleNotFound,
    RateLimited,
    Offline,
    ServerError,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Blocked,
    Failed,
    RetryItem,
    PauseQueue(PauseCause),
    Offline,
    ServerError,
}

pub fn classify(answer: &ApiAnswer) -> Outcome {
    let code = answer.code.as_deref().unwrap_or_default();
    match answer.status {
        200 | 201 => Outcome::Done,
        401 => Outcome::PauseQueue(PauseCause::KeyRejected),
        403 => Outcome::PauseQueue(PauseCause::KeyForbidden),
        404 if code == "not_found" => Outcome::PauseQueue(PauseCause::ScaleNotFound),
        404 => Outcome::ServerError,
        429 => Outcome::PauseQueue(PauseCause::RateLimited),
        409 => match code {
            "ticket_in_stock" => Outcome::Blocked,
            "ticket_conflict" | "event_id_reused" => Outcome::Failed,
            _ => Outcome::RetryItem,
        },
        400 | 422 => Outcome::Failed,
        408 => Outcome::Offline,
        s if s >= 500 => Outcome::Offline,
        _ => Outcome::Failed,
    }
}

pub fn pause_duration(cause: PauseCause, retry_after: Option<Duration>) -> Duration {
    match cause {
        PauseCause::KeyRejected | PauseCause::KeyForbidden | PauseCause::ScaleNotFound => {
            Duration::from_secs(15 * 60)
        }
        PauseCause::RateLimited => retry_after
            .unwrap_or(Duration::from_secs(60))
            .clamp(Duration::from_secs(1), Duration::from_secs(60 * 60)),
        PauseCause::Offline | PauseCause::ServerError | PauseCause::Manual => {
            Duration::from_secs(0)
        }
    }
}

pub const BLOCKED_RETRY: Duration = Duration::from_secs(60 * 60);
pub const BACKOFF_MIN: Duration = Duration::from_secs(5);
pub const BACKOFF_MAX: Duration = Duration::from_secs(10 * 60);

pub fn backoff(step: u32, jitter: f64) -> Duration {
    let base = BACKOFF_MIN.as_secs_f64() * 2f64.powi(step.min(16) as i32);
    let capped = base.min(BACKOFF_MAX.as_secs_f64());
    let factor = 0.5 + jitter.clamp(0.0, 1.0) * 0.5;
    Duration::from_secs_f64((capped * factor).max(BACKOFF_MIN.as_secs_f64()))
}
