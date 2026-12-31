use chrono::SecondsFormat;
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::source::TicketProblem;
use crate::ticket::{Direction, PartnerType, ScaleTicket};

pub const MAX_EVENT_ID_LEN: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint(String);

impl Fingerprint {
    pub fn from_hex(hex: impl Into<String>) -> Self {
        Fingerprint(hex.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn short(&self) -> &str {
        &self.0[..16.min(self.0.len())]
    }
}

pub fn validate(ticket: &ScaleTicket) -> Result<(), TicketProblem> {
    if ticket.tare_weight_kg < 0
        || ticket.gross_weight_kg <= 0
        || ticket.gross_weight_kg < ticket.tare_weight_kg
    {
        return Err(TicketProblem::WeightOutOfRange);
    }
    if ticket.second_weighing_at < ticket.first_weighing_at {
        return Err(TicketProblem::SecondBeforeFirst);
    }
    if ticket.direction == Direction::Outbound && !ticket.discounts.is_empty() {
        return Err(TicketProblem::DiscountOnOutbound);
    }
    let mut total = Decimal::ZERO;
    for d in &ticket.discounts {
        let percentage_out = d
            .discount_percentage
            .is_some_and(|p| p < Decimal::ZERO || p > Decimal::ONE_HUNDRED);
        if d.weight_kg < Decimal::ZERO || percentage_out {
            return Err(TicketProblem::DiscountOutOfRange {
                discount_id: d.external_id.clone(),
            });
        }
        if d.weight_kg.normalize().scale() > 3 {
            return Err(TicketProblem::DiscountTooPrecise {
                discount_id: d.external_id.clone(),
            });
        }
        total += d.weight_kg;
    }
    let net = Decimal::from(ticket.gross_weight_kg) - Decimal::from(ticket.tare_weight_kg);
    if total > net {
        return Err(TicketProblem::DiscountsExceedNet);
    }
    Ok(())
}

fn decimal(value: Decimal) -> Value {
    Value::String(value.normalize().to_string())
}

fn non_blank(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

pub fn content(ticket: &ScaleTicket) -> Value {
    let mut body = Map::new();
    body.insert("external_id".into(), json!(ticket.external_id));
    body.insert("scale_code".into(), json!(ticket.scale_code));
    body.insert("direction".into(), json!(ticket.direction.as_str()));
    body.insert("tare_weight_kg".into(), json!(ticket.tare_weight_kg));
    body.insert("gross_weight_kg".into(), json!(ticket.gross_weight_kg));
    body.insert(
        "first_weighing_at".into(),
        json!(
            ticket
                .first_weighing_at
                .to_rfc3339_opts(SecondsFormat::Secs, false)
        ),
    );
    body.insert(
        "second_weighing_at".into(),
        json!(
            ticket
                .second_weighing_at
                .to_rfc3339_opts(SecondsFormat::Secs, false)
        ),
    );
    if let Some(plate) = non_blank(&ticket.tractor_plate) {
        body.insert("tractor_plate".into(), json!(plate));
    }
    let trailers: Vec<&str> = ticket
        .trailer_plates
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if !trailers.is_empty() {
        body.insert("trailer_plates".into(), json!(trailers));
    }
    if let Some(product) = ticket
        .product
        .as_ref()
        .filter(|p| !p.external_id.trim().is_empty())
    {
        let mut p = Map::new();
        p.insert("external_id".into(), json!(product.external_id));
        if let Some(name) = non_blank(&product.name) {
            p.insert("name".into(), json!(name));
        }
        body.insert("product".into(), Value::Object(p));
    }
    if ticket
        .participants
        .iter()
        .any(|pt| !pt.external_id.trim().is_empty())
    {
        let items: Vec<Value> = ticket
            .participants
            .iter()
            .filter(|pt| !pt.external_id.trim().is_empty())
            .map(|pt| {
                let mut m = Map::new();
                m.insert("partner_type".into(), json!(pt.partner_type.as_str()));
                m.insert("external_id".into(), json!(pt.external_id));
                if let Some(name) = non_blank(&pt.name) {
                    m.insert("name".into(), json!(name));
                }
                Value::Object(m)
            })
            .collect();
        body.insert("participants".into(), Value::Array(items));
    }
    if !ticket.discounts.is_empty() {
        let items: Vec<Value> = ticket
            .discounts
            .iter()
            .map(|d| {
                let mut m = Map::new();
                m.insert("external_id".into(), json!(d.external_id));
                if let Some(name) = non_blank(&d.name) {
                    m.insert("name".into(), json!(name));
                }
                if let Some(v) = d.measured_value {
                    m.insert("measured_value".into(), decimal(v));
                }
                if let Some(v) = d.discount_percentage {
                    m.insert("discount_percentage".into(), decimal(v));
                }
                m.insert("weight_kg".into(), decimal(d.weight_kg));
                Value::Object(m)
            })
            .collect();
        body.insert("discounts".into(), Value::Array(items));
    }
    if ticket.third_party {
        body.insert("third_party".into(), json!(true));
    }
    Value::Object(body)
}

pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String((*k).clone()).to_string());
                out.push(':');
                write_canonical(&map[*k], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(v, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

pub fn fingerprint(ticket: &ScaleTicket) -> Fingerprint {
    let digest = Sha256::digest(canonical_json(&content(ticket)).as_bytes());
    Fingerprint(hex::encode(digest))
}

/// The same ticket as a version that didn't read the driver and the carrier sent it.
pub fn fingerprint_without_transport(ticket: &ScaleTicket) -> Fingerprint {
    let mut ticket = ticket.clone();
    ticket
        .participants
        .retain(|p| !matches!(p.partner_type, PartnerType::Driver | PartnerType::Carrier));
    fingerprint(&ticket)
}

pub fn event_id(brand: &str, external_id: &str, version: u32, fp: &Fingerprint) -> String {
    let id = format!("{brand}:{external_id}:{version}:{}", fp.short());
    if id.chars().count() <= MAX_EVENT_ID_LEN && !id.chars().any(char::is_control) {
        return id;
    }
    let hashed = hex::encode(Sha256::digest(external_id.as_bytes()));
    format!("{brand}:h{}:{version}:{}", &hashed[..32], fp.short())
}

pub fn request_body(content: &Value, scale_id: Uuid, event_id: &str) -> Value {
    let mut body = content.as_object().cloned().unwrap_or_default();
    body.insert("scale_id".into(), json!(scale_id.to_string()));
    body.insert("event_id".into(), json!(event_id));
    Value::Object(body)
}
