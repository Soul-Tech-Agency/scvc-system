use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use rust_decimal::{Decimal, RoundingStrategy};
use scale_core::{
    Code, Direction, Discount, Participant, PartnerType, ReadNote, ScaleTicket, SkipReason,
    SourceRead, TicketProblem,
};

use crate::schema;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawTicket {
    pub id: i32,
    pub code: Option<String>,
    pub ticket_type: i32,
    pub gross: i32,
    pub tare: i32,
    pub net: i32,
    pub plate: Option<String>,
    pub producer_id: Option<i32>,
    pub customer_id: Option<i32>,
    pub gross_at: Option<NaiveDateTime>,
    pub tare_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawProduct {
    pub product_id: i32,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDiscount {
    pub kind: i32,
    pub percentage: Decimal,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Related {
    pub product: Option<RawProduct>,
    pub people: HashMap<i32, Option<String>>,
    pub discounts: Vec<RawDiscount>,
}

#[derive(Debug, Clone)]
pub struct MapOptions {
    pub zone: Tz,
    pub skip_product_ids: Vec<String>,
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

pub fn is_finished(ticket: &RawTicket) -> bool {
    ticket.gross > 0 && ticket.tare > 0 && ticket.net > 0 && clean(&ticket.code).is_some()
}

fn localize(zone: Tz, value: NaiveDateTime) -> Option<DateTime<FixedOffset>> {
    zone.from_local_datetime(&value)
        .earliest()
        .map(|d| d.fixed_offset())
}

fn participant(
    kind: PartnerType,
    id: Option<i32>,
    people: &HashMap<i32, Option<String>>,
) -> Option<Participant> {
    let id = id?;
    Some(Participant {
        partner_type: kind,
        external_id: id.to_string(),
        name: people.get(&id).and_then(clean),
    })
}

fn discount_name(kind: i32) -> Option<&'static str> {
    match kind {
        schema::DISCOUNT_MOISTURE => Some("Umidade"),
        schema::DISCOUNT_IMPURITY => Some("Impureza"),
        _ => None,
    }
}

fn map_discounts(net: i32, raw: &[RawDiscount]) -> (Vec<Discount>, Vec<ReadNote>) {
    let mut highest: HashMap<i32, Decimal> = HashMap::new();
    let mut ignored = BTreeSet::new();
    for row in raw {
        if discount_name(row.kind).is_none() {
            ignored.insert(row.kind);
            continue;
        }
        let entry = highest.entry(row.kind).or_insert(row.percentage);
        if row.percentage > *entry {
            *entry = row.percentage;
        }
    }
    let mut kinds: Vec<i32> = highest.keys().copied().collect();
    kinds.sort_unstable();
    let mut discounts = Vec::new();
    let mut notes = Vec::new();
    for kind in kinds {
        let percentage = highest[&kind];
        let computed = (Decimal::from(net) * percentage / Decimal::from(100)).normalize();
        if computed.is_zero() {
            continue;
        }
        let sent = computed
            .round_dp_with_strategy(3, RoundingStrategy::MidpointAwayFromZero)
            .normalize();
        if sent != computed {
            notes.push(ReadNote::DiscountRounded {
                discount_id: kind.to_string(),
                computed_kg: computed,
                sent_kg: sent,
            });
        }
        discounts.push(Discount {
            external_id: kind.to_string(),
            name: discount_name(kind).map(str::to_owned),
            measured_value: None,
            discount_percentage: Some(percentage.normalize()),
            weight_kg: sent,
        });
    }
    for kind in ignored {
        notes.push(ReadNote::DiscountNotSent {
            discount_id: kind.to_string(),
        });
    }
    (discounts, notes)
}

pub fn map_ticket(ticket: &RawTicket, related: &Related, options: &MapOptions) -> SourceRead {
    let external_id = ticket.id.to_string();
    let Some(scale_code) = clean(&ticket.code) else {
        return SourceRead::Open { external_id };
    };
    if ticket.gross <= 0 || ticket.tare <= 0 || ticket.net <= 0 {
        return SourceRead::Open { external_id };
    }
    let invalid = |problem| SourceRead::Invalid {
        external_id: external_id.clone(),
        scale_code: Some(scale_code.clone()),
        problem,
    };

    if let Some(product) = &related.product {
        let id = product.product_id.to_string();
        if options.skip_product_ids.contains(&id) {
            return SourceRead::Skipped {
                external_id,
                scale_code: Some(scale_code),
                reason: SkipReason::ExcludedProduct { product_id: id },
            };
        }
    }

    let direction = match ticket.ticket_type {
        schema::TYPE_INBOUND => Direction::Inbound,
        schema::TYPE_OUTBOUND => Direction::Outbound,
        other => {
            return invalid(TicketProblem::UnknownDirection {
                value: other.to_string(),
            });
        }
    };

    if i64::from(ticket.net) != i64::from(ticket.gross) - i64::from(ticket.tare) {
        return invalid(TicketProblem::NetMismatch {
            net_kg: ticket.net.into(),
            gross_kg: ticket.gross.into(),
            tare_kg: ticket.tare.into(),
        });
    }

    let (first_raw, second_raw) = match direction {
        Direction::Inbound => (ticket.gross_at, ticket.tare_at),
        Direction::Outbound => (ticket.tare_at, ticket.gross_at),
    };
    let (Some(first_raw), Some(second_raw)) = (first_raw, second_raw) else {
        return invalid(TicketProblem::Other {
            message: "horário da pesagem ausente".to_owned(),
        });
    };
    let (Some(first), Some(second)) = (
        localize(options.zone, first_raw),
        localize(options.zone, second_raw),
    ) else {
        return invalid(TicketProblem::Other {
            message: "horário da pesagem inexistente no fuso configurado".to_owned(),
        });
    };

    let mut participants = Vec::new();
    participants.extend(participant(
        PartnerType::Producer,
        ticket.producer_id,
        &related.people,
    ));
    participants.extend(participant(
        PartnerType::Customer,
        ticket.customer_id,
        &related.people,
    ));

    let (discounts, notes) = match direction {
        Direction::Inbound => map_discounts(ticket.net, &related.discounts),
        Direction::Outbound => (Vec::new(), Vec::new()),
    };

    SourceRead::Finished {
        ticket: ScaleTicket {
            external_id,
            scale_code,
            direction,
            tare_weight_kg: ticket.tare,
            gross_weight_kg: ticket.gross,
            first_weighing_at: first,
            second_weighing_at: second,
            tractor_plate: clean(&ticket.plate),
            trailer_plates: Vec::new(),
            product: related.product.as_ref().map(|p| Code {
                external_id: p.product_id.to_string(),
                name: clean(&p.name),
            }),
            participants,
            discounts,
            third_party: false,
        },
        notes,
    }
}
