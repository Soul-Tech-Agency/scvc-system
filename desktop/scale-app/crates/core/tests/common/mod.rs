#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use scale_core::answer::ApiAnswer;
use scale_core::api::{ScaleInfo, TicketApi, TransportError};
use scale_core::{
    ChangeMark, ChangePage, Code, Direction, Discount, OpenDetails, Participant, PartnerType,
    ScaleSource, ScaleTicket, SourceBatch, SourceCursor, SourceError, SourceRead, StartPoint,
    WindowPage,
};
use serde_json::Value;
use uuid::Uuid;

pub const SCALE_ID: &str = "7b0d3c8e-2f4a-4d1e-9a6b-1c2d3e4f5a6b";

pub fn scale_id() -> Uuid {
    Uuid::parse_str(SCALE_ID).unwrap()
}

pub fn brt(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<FixedOffset> {
    FixedOffset::west_opt(3 * 3600)
        .unwrap()
        .with_ymd_and_hms(y, m, d, h, min, 0)
        .unwrap()
}

pub fn start(y: i32, m: u32, d: u32) -> StartPoint {
    StartPoint::new(
        NaiveDate::from_ymd_opt(y, m, d).unwrap(),
        scale_core::DEFAULT_TIME_ZONE,
    )
}

pub fn ticket(id: u32, second: DateTime<FixedOffset>) -> ScaleTicket {
    ScaleTicket {
        external_id: id.to_string(),
        scale_code: format!("C{id}"),
        direction: Direction::Inbound,
        tare_weight_kg: 15_000,
        gross_weight_kg: 49_300,
        first_weighing_at: second - chrono::Duration::minutes(35),
        second_weighing_at: second,
        tractor_plate: Some("ABC1D23".into()),
        trailer_plates: vec![],
        product: Some(Code {
            external_id: "3".into(),
            name: Some("SOJA".into()),
        }),
        participants: vec![Participant {
            partner_type: PartnerType::Producer,
            external_id: "15".into(),
            name: Some("Magno Antunes".into()),
        }],
        discounts: vec![Discount {
            external_id: "1".into(),
            name: Some("Umidade".into()),
            measured_value: Some(Decimal::new(180, 1)),
            discount_percentage: Some(Decimal::new(25, 1)),
            weight_kg: Decimal::new(8575, 1),
        }],
        third_party: false,
    }
}

/// The ticket with a driver and a carrier.
pub fn with_transport(mut t: ScaleTicket) -> ScaleTicket {
    t.participants.extend(
        [
            (PartnerType::Driver, "13", "José"),
            (PartnerType::Carrier, "14", "Transportadora Exemplo"),
        ]
        .map(|(partner_type, external_id, name)| Participant {
            partner_type,
            external_id: external_id.into(),
            name: Some(name.into()),
        }),
    );
    t
}

pub fn finished(t: ScaleTicket) -> SourceRead {
    SourceRead::Finished {
        ticket: t,
        notes: vec![],
    }
}

pub fn open(id: u32) -> SourceRead {
    SourceRead::Open {
        external_id: id.to_string(),
        closing_since: None,
        details: Some(OpenDetails {
            scale_code: Some(format!("C{id}")),
            direction: Some(Direction::Inbound),
            product_name: Some("SOJA".into()),
            producer_name: Some("Magno Antunes".into()),
            tractor_plate: Some("ABC1D23".into()),
            gross_weight_kg: Some(49_300),
            first_weighing_at: Some(brt(2026, 10, 29, 8, 0)),
            ..OpenDetails::default()
        }),
    }
}

#[derive(Default)]
pub struct SourceState {
    pub tickets: BTreeMap<u32, SourceRead>,
    pub fail: Option<SourceError>,
    pub start_cursor_calls: Vec<DateTime<Utc>>,
    pub window_calls: Vec<(DateTime<Utc>, Option<String>)>,
    /// When each `read_window` began, failed ones too, on the clock a paused test controls.
    pub window_times: Vec<tokio::time::Instant>,
    /// How long each `read_window` takes.
    pub window_takes: std::time::Duration,
    pub since_calls: Vec<(String, Vec<String>)>,
    /// `Some`: the brand has a change log with these marks; the cursor is an index.
    pub changes: Option<Vec<ChangeMark>>,
    pub fail_changes: Option<SourceError>,
    pub change_calls: Vec<Option<String>>,
    /// Reported on every change page.
    pub future_rows: u32,
    /// `Some`: the brand has a permission of its own for the driver and the carrier.
    pub transport: Option<bool>,
}

#[derive(Clone, Default)]
pub struct FakeSource(pub Arc<Mutex<SourceState>>);

impl FakeSource {
    pub fn put(&self, id: u32, read: SourceRead) {
        self.0.lock().unwrap().tickets.insert(id, read);
    }

    pub fn state(&self) -> std::sync::MutexGuard<'_, SourceState> {
        self.0.lock().unwrap()
    }
}

fn second_of(read: &SourceRead) -> Option<DateTime<Utc>> {
    match read {
        SourceRead::Finished { ticket, .. } | SourceRead::Held { ticket, .. } => {
            Some(ticket.second_weighing_at.with_timezone(&Utc))
        }
        _ => None,
    }
}

#[async_trait]
impl ScaleSource for FakeSource {
    fn brand(&self) -> &'static str {
        "fake"
    }

    async fn check(&self) -> Result<(), SourceError> {
        match &self.state().fail {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    async fn start_cursor(&self, since: DateTime<Utc>) -> Result<SourceCursor, SourceError> {
        let mut s = self.state();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        s.start_cursor_calls.push(since);
        let first = s
            .tickets
            .iter()
            .find(|(_, r)| second_of(r).is_none_or(|t| t >= since))
            .map(|(id, _)| *id)
            .unwrap_or(u32::MAX);
        Ok(SourceCursor::new(first.saturating_sub(1).to_string()))
    }

    async fn read_since(
        &self,
        cursor: &SourceCursor,
        open: &[String],
        limit: u32,
    ) -> Result<SourceBatch, SourceError> {
        let mut s = self.state();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        s.since_calls
            .push((cursor.as_str().to_string(), open.to_vec()));
        let after: u32 = cursor.as_str().parse().unwrap();
        let mut items: Vec<SourceRead> = s
            .tickets
            .range(after.saturating_add(1)..)
            .take(limit as usize)
            .map(|(_, r)| r.clone())
            .collect();
        let last = items
            .last()
            .map(|r| r.external_id().parse::<u32>().unwrap())
            .unwrap_or(after);
        for id in open {
            let n: u32 = id.parse().unwrap();
            if n <= after
                && let Some(r) = s.tickets.get(&n)
            {
                items.push(r.clone());
            }
        }
        Ok(SourceBatch {
            items,
            next_cursor: SourceCursor::new(last.to_string()),
        })
    }

    async fn read_window(
        &self,
        since: DateTime<Utc>,
        limit: u32,
        after: Option<&str>,
    ) -> Result<WindowPage, SourceError> {
        let takes = {
            let mut s = self.state();
            s.window_times.push(tokio::time::Instant::now());
            s.window_takes
        };
        if !takes.is_zero() {
            tokio::time::sleep(takes).await;
        }
        let mut s = self.state();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        s.window_calls.push((since, after.map(String::from)));
        let mut rows: Vec<(DateTime<Utc>, u32, SourceRead)> = s
            .tickets
            .iter()
            .filter_map(|(id, r)| {
                second_of(r)
                    .filter(|t| *t >= since)
                    .map(|t| (t, *id, r.clone()))
            })
            .collect();
        rows.sort_by_key(|(t, id, _)| (*t, *id));
        let start = match after {
            Some(token) => {
                let (t, id) = token.split_once('|').unwrap();
                let key = (
                    DateTime::parse_from_rfc3339(t).unwrap().with_timezone(&Utc),
                    id.parse::<u32>().unwrap(),
                );
                rows.iter()
                    .position(|(t, id, _)| (*t, *id) > key)
                    .unwrap_or(rows.len())
            }
            None => 0,
        };
        let page: Vec<_> = rows[start..].iter().take(limit as usize).cloned().collect();
        let more = start + page.len() < rows.len();
        let next_after = more.then(|| {
            let (t, id, _) = page.last().unwrap();
            format!("{}|{id}", t.to_rfc3339())
        });
        Ok(WindowPage {
            items: page.into_iter().map(|(_, _, r)| r).collect(),
            next_after,
        })
    }

    async fn count_window(&self, since: DateTime<Utc>) -> Result<Option<u64>, SourceError> {
        let s = self.state();
        Ok(Some(
            s.tickets
                .values()
                .filter(|r| second_of(r).is_some_and(|t| t >= since))
                .count() as u64,
        ))
    }

    async fn transport_allowed(&self) -> Result<Option<bool>, SourceError> {
        Ok(self.state().transport)
    }

    async fn read_one(&self, external_id: &str) -> Result<Option<SourceRead>, SourceError> {
        let s = self.state();
        if let Some(e) = &s.fail {
            return Err(e.clone());
        }
        Ok(s.tickets.get(&external_id.parse().unwrap()).cloned())
    }

    async fn read_changes(
        &self,
        cursor: Option<&SourceCursor>,
        _since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Option<ChangePage>, SourceError> {
        let mut s = self.state();
        s.change_calls.push(cursor.map(|c| c.as_str().to_string()));
        if let Some(e) = &s.fail_changes {
            return Err(e.clone());
        }
        let Some(marks) = &s.changes else {
            return Ok(None);
        };
        // An opaque cursor: "c{index}", never a bare number the core could read.
        let from: usize = cursor.map_or(0, |c| {
            c.as_str().strip_prefix('c').unwrap().parse().unwrap()
        });
        let to = (from + limit as usize).min(marks.len());
        Ok(Some(ChangePage {
            marks: marks[from..to].to_vec(),
            next: SourceCursor::new(format!("c{to}")),
            more: to < marks.len(),
            future_rows: s.future_rows,
        }))
    }
}

#[derive(Default)]
pub struct ApiState {
    pub script: VecDeque<Result<ApiAnswer, TransportError>>,
    pub received: Vec<Value>,
    pub presence_script: VecDeque<Result<ApiAnswer, TransportError>>,
    pub presence: Vec<(String, Value)>,
    pub open_lists: Vec<Value>,
    /// The status of every open list's answer; 204 when absent.
    pub open_list_status: Option<u16>,
    /// The open lists never get an answer.
    pub open_list_hangs: bool,
}

#[derive(Clone, Default)]
pub struct FakeApi(pub Arc<Mutex<ApiState>>);

impl FakeApi {
    pub fn answer(&self, a: Result<ApiAnswer, TransportError>) {
        self.0.lock().unwrap().script.push_back(a);
    }

    pub fn status(&self, status: u16, code: Option<&str>) {
        let mut a = ApiAnswer::status(status);
        a.code = code.map(String::from);
        a.message = code.map(|c| format!("mensagem {c}"));
        if status < 300 {
            a.ticket_id = Some(Uuid::new_v4().to_string());
        }
        self.answer(Ok(a));
    }

    pub fn presence_answer(&self, a: Result<ApiAnswer, TransportError>) {
        self.0.lock().unwrap().presence_script.push_back(a);
    }

    pub fn presence_status(&self, status: u16, code: Option<&str>, field: Option<&str>) {
        let mut a = ApiAnswer::status(status);
        a.code = code.map(String::from);
        a.field = field.map(String::from);
        a.message = code.map(|c| format!("mensagem {c}"));
        self.presence_answer(Ok(a));
    }

    pub fn presence(&self) -> Vec<(String, Value)> {
        self.0.lock().unwrap().presence.clone()
    }

    pub fn open_lists(&self) -> Vec<Value> {
        self.0.lock().unwrap().open_lists.clone()
    }

    pub fn received(&self) -> Vec<Value> {
        self.0.lock().unwrap().received.clone()
    }

    pub fn event_ids(&self) -> Vec<String> {
        self.received()
            .iter()
            .map(|b| b["event_id"].as_str().unwrap().to_string())
            .collect()
    }
}

#[async_trait]
impl TicketApi for FakeApi {
    async fn post_ticket(&self, body: &Value) -> Result<ApiAnswer, TransportError> {
        let mut s = self.0.lock().unwrap();
        s.received.push(body.clone());
        s.script.pop_front().unwrap_or_else(|| {
            let mut a = ApiAnswer::status(201);
            a.ticket_id = Some(Uuid::new_v4().to_string());
            Ok(a)
        })
    }

    async fn get_scale(&self, _scale_id: Uuid) -> Result<ScaleInfo, TransportError> {
        Ok(ScaleInfo {
            answer: ApiAnswer::status(200),
            name: Some("Balança".into()),
        })
    }

    async fn put_presence(
        &self,
        _scale_id: Uuid,
        external_id: &str,
        body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        let mut s = self.0.lock().unwrap();
        s.presence.push((external_id.to_string(), body.clone()));
        s.presence_script
            .pop_front()
            .unwrap_or_else(|| Ok(ApiAnswer::status(204)))
    }

    async fn put_open_tickets(
        &self,
        _scale_id: Uuid,
        body: &Value,
    ) -> Result<ApiAnswer, TransportError> {
        let (hangs, status) = {
            let mut s = self.0.lock().unwrap();
            s.open_lists.push(body.clone());
            (s.open_list_hangs, s.open_list_status)
        };
        if hangs {
            std::future::pending::<()>().await;
        }
        Ok(ApiAnswer::status(status.unwrap_or(204)))
    }
}
