use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};

use crate::answer::{ApiAnswer, PRESENCE_RETRY};
use crate::presence;
use crate::source::SourceRead;
use crate::store::waits;

/// The most tickets the server takes in one list.
pub const MAX_OPEN_LISTED: usize = 200;
/// An unchanged list is sent again after this, so the system knows it is current.
pub const OPEN_LIST_EVERY: Duration = Duration::from_secs(5 * 60);
/// The wait after a failure that may pass by itself.
pub const OPEN_LIST_RETRY: Duration = Duration::from_secs(60);
/// Below this much idle time the list waits for the next idle moment.
pub const OPEN_LIST_ROOM: Duration = Duration::from_secs(2);

/// The body of `PUT /scales/{scale_id}/open-tickets`: the open tickets of one read, in the
/// brand's order, the newest ones when there are too many.
pub fn body(items: &[SourceRead]) -> Value {
    let tickets: Vec<Value> = items.iter().filter_map(open_ticket).collect();
    let from = tickets.len().saturating_sub(MAX_OPEN_LISTED);
    json!({ "tickets": tickets[from..] })
}

fn open_ticket(read: &SourceRead) -> Option<Value> {
    let SourceRead::Open {
        external_id,
        closing_since,
        details: Some(details),
    } = read
    else {
        return None;
    };
    let situation = if closing_since.is_some() {
        "awaiting_final_weight"
    } else {
        "weighing"
    };
    let mut ticket = Map::new();
    ticket.insert("external_id".into(), json!(external_id));
    ticket.insert("situation".into(), json!(situation));
    for (name, value) in [
        ("scale_code", details.scale_code.as_deref()),
        ("direction", details.direction.map(|d| d.as_str())),
        ("product_name", details.product_name.as_deref()),
        ("producer_name", details.producer_name.as_deref()),
        ("customer_name", details.customer_name.as_deref()),
        ("tractor_plate", details.tractor_plate.as_deref()),
    ] {
        if let Some(value) = value.filter(|value| accepted(value)) {
            ticket.insert(name.into(), json!(value));
        }
    }
    for (name, value) in [
        ("gross_weight_kg", details.gross_weight_kg),
        ("tare_weight_kg", details.tare_weight_kg),
    ] {
        if let Some(value) = value {
            ticket.insert(name.into(), json!(value));
        }
    }
    if let Some(at) = &details.first_weighing_at {
        ticket.insert("first_weighing_at".into(), json!(presence::format_time(at)));
    }
    Some(Value::Object(ticket))
}

/// One text the server refuses would stop the whole list, so it is left out.
fn accepted(text: &str) -> bool {
    text.chars().count() <= 200 && !text.chars().any(char::is_control)
}

/// How long the list waits after an answer that did not take it. A server without the route, or
/// one that refuses the key, is asked again after an hour: the two are updated on different days.
fn wait_after(answer: Option<&ApiAnswer>) -> Duration {
    match answer.map(|answer| (answer.status, answer.retry_after)) {
        Some((429, retry_after)) => retry_after
            .unwrap_or(OPEN_LIST_RETRY)
            .clamp(OPEN_LIST_RETRY, PRESENCE_RETRY),
        Some((400 | 422, _)) => OPEN_LIST_EVERY,
        Some((408, _)) | None => OPEN_LIST_RETRY,
        Some((status, _)) if status >= 500 => OPEN_LIST_RETRY,
        Some(_) => PRESENCE_RETRY,
    }
}

/// The newest list only, in memory: never a queue. A new start sends it again.
#[derive(Default)]
pub struct OpenList {
    current: Option<Value>,
    sent: Option<(Value, DateTime<Utc>)>,
    held_until: Option<DateTime<Utc>>,
}

impl OpenList {
    /// `None` when the scale could not be read: an old list never goes as a current one.
    pub fn read(&mut self, list: Option<Value>) {
        self.current = list;
    }

    pub fn due(&self, now: DateTime<Utc>) -> Option<&Value> {
        let current = self.current.as_ref()?;
        if self.held_until.is_some_and(|until| waits(until, now)) {
            return None;
        }
        let fresh = self
            .sent
            .as_ref()
            .is_some_and(|(sent, at)| sent == current && waits(after(*at, OPEN_LIST_EVERY), now));
        (!fresh).then_some(current)
    }

    /// `None`: no answer at all.
    pub fn answered(&mut self, list: Value, answer: Option<&ApiAnswer>, now: DateTime<Utc>) {
        if answer.is_some_and(|answer| (200..300).contains(&answer.status)) {
            self.sent = Some((list, now));
            self.held_until = None;
        } else {
            self.held_until = Some(after(now, wait_after(answer)));
        }
    }
}

fn after(at: DateTime<Utc>, wait: Duration) -> DateTime<Utc> {
    at + chrono::Duration::from_std(wait).unwrap_or(chrono::Duration::MAX)
}
