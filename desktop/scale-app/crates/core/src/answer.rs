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

/// Codes of `PUT /scales/{scale_id}/tickets/{external_id}/presence` (ADR 0008, Errors).
pub const PRESENCE_CODES: &[&str] = &[
    "not_found",
    "route_not_found",
    "scale_ticket_not_found",
    "ticket_conflict",
    "invalid",
    "clock_skew",
    "too_many_requests",
    "scale_removal_limit",
    "unauthenticated",
    "forbidden",
];

/// Wait for a report the server can't take yet: `clock_skew`, `scale_removal_limit`,
/// and a server without the route (ADR 0008, what the app does with the answers).
pub const PRESENCE_RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceOutcome {
    /// 204: the report is applied (or changed nothing).
    Done,
    /// 404 `scale_ticket_not_found`, 409 `ticket_conflict`: the app's record of the
    /// ticket is closed and it is no longer watched (AC-55, AC-57).
    Closed,
    /// 422 `invalid`, 400, any other 4xx: a defect, never retried by itself.
    Failed,
    /// Kept pending and retried after this wait, with the same body.
    Retry(Duration),
    /// 409 `conflict` (a concurrent write): retried after the item's own backoff.
    RetryBackoff,
    /// 422 `clock_skew`: kept pending and retried after an hour with a new `observed_at`.
    ClockSkew,
    /// 429 `too_many_requests`: every report waits this long (the limit is per key and route).
    RouteLimited(Duration),
    /// 404 `not_found` or `route_not_found`, 404 without a body, 405: the server may not
    /// have the route (an unknown route answers 404 `route_not_found`), so every report waits
    /// `PRESENCE_RETRY` and the import keeps running (ADR 0008, amended 2026-10-30).
    NoRoute,
    PauseQueue(PauseCause),
    Offline,
    ServerError,
}

pub fn classify_presence(answer: &ApiAnswer) -> PresenceOutcome {
    let code = answer.code.as_deref();
    match (answer.status, code) {
        (200..=299, _) => PresenceOutcome::Done,
        (404, Some("scale_ticket_not_found")) | (409, Some("ticket_conflict")) => {
            PresenceOutcome::Closed
        }
        (401, _) => PresenceOutcome::PauseQueue(PauseCause::KeyRejected),
        (403, _) => PresenceOutcome::PauseQueue(PauseCause::KeyForbidden),
        (404, None | Some("not_found" | "route_not_found")) | (405, _) => PresenceOutcome::NoRoute,
        (404, Some(_)) => PresenceOutcome::ServerError,
        (422, Some("clock_skew")) => PresenceOutcome::ClockSkew,
        (429, Some("scale_removal_limit")) => PresenceOutcome::Retry(PRESENCE_RETRY),
        (429, _) => PresenceOutcome::RouteLimited(
            answer
                .retry_after
                .unwrap_or(Duration::from_secs(60))
                .clamp(Duration::from_secs(1), PRESENCE_RETRY),
        ),
        (409, _) => PresenceOutcome::RetryBackoff,
        (408, _) => PresenceOutcome::Offline,
        (s, _) if s >= 500 => PresenceOutcome::Offline,
        _ => PresenceOutcome::Failed,
    }
}
