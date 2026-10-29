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
    pub id: i64,
    pub code: Option<String>,
    pub ticket_type: Option<i32>,
    pub gross: i32,
    pub tare: i32,
    pub net: i32,
    /// `PesoFinalTotal` (float): net after the grain discounts, may be negative on reversals.
    pub final_total: Option<Decimal>,
    pub plate: Option<String>,
    pub trailer_1: Option<String>,
    pub trailer_2: Option<String>,
    pub producer_id: Option<i64>,
    pub customer_id: Option<i64>,
    pub gross_at: Option<NaiveDateTime>,
    pub tare_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawProduct {
    pub product_id: i64,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawDiscount {
    pub kind: i32,
    pub percentage: Decimal,
    /// `DescontoGraoTickets.Indice`: read but not sent yet (maybe the measured value, SA-7c).
    pub index: Option<Decimal>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Related {
    pub products: Vec<RawProduct>,
    pub people: HashMap<i64, Option<String>>,
    pub discounts: Vec<RawDiscount>,
    pub undecodable: bool,
}

#[derive(Debug, Clone)]
pub struct MapOptions {
    pub zone: Tz,
    pub skip_product_ids: Vec<String>,
}

pub const UNREADABLE_ROW: &str = "linha do banco da balança em formato inesperado";
pub const SEVERAL_PRODUCTS: &str = "tem mais de um produto";

fn trim_code(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(|v| v.trim_matches(' '))
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

fn clean(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

pub fn is_finished(ticket: &RawTicket) -> bool {
    ticket.gross > 0 && ticket.tare > 0 && ticket.net > 0 && trim_code(&ticket.code).is_some()
}

fn localize(zone: Tz, value: NaiveDateTime) -> Option<DateTime<FixedOffset>> {
    zone.from_local_datetime(&value)
        .earliest()
        .map(|d| d.fixed_offset())
}

fn participant(
    kind: PartnerType,
    id: Option<i64>,
    people: &HashMap<i64, Option<String>>,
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
        schema::DISCOUNT_BURNT => Some("Ardido"),
        schema::DISCOUNT_BROKEN => Some("Quebrado"),
        schema::DISCOUNT_DAMAGED => Some("Avariado"),
        _ => None,
    }
}

fn map_discounts(
    net: i32,
    raw: &[RawDiscount],
) -> Result<(Vec<Discount>, Vec<ReadNote>, Decimal), TicketProblem> {
    let mut highest: HashMap<i32, Decimal> = HashMap::new();
    let mut ignored = BTreeSet::new();
    for row in raw {
        if discount_name(row.kind).is_none() {
            ignored.insert(row.kind);
            continue;
        }
        if row.percentage < Decimal::ZERO || row.percentage > Decimal::from(100) {
            return Err(TicketProblem::DiscountOutOfRange {
                discount_id: row.kind.to_string(),
            });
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
    let mut total_kg = Decimal::ZERO;
    for kind in kinds {
        let percentage = highest[&kind];
        let computed = (Decimal::from(net) * percentage / Decimal::from(100)).normalize();
        total_kg += computed;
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
    Ok((discounts, notes, total_kg))
}

/// `PesoFinalTotal` must equal the net minus the discounts sent (the net itself on outbound), within
/// `FINAL_TOTAL_TOLERANCE_KG`; a negative value (reversal) or a missing one holds the ticket.
fn check_final_total(
    final_total: Option<Decimal>,
    net: i32,
    discounts_kg: Decimal,
) -> Result<(), String> {
    let Some(actual) = final_total else {
        return Err("peso final total ausente".to_owned());
    };
    if actual < Decimal::ZERO {
        return Err(format!(
            "peso final total negativo ({} kg)",
            actual.normalize()
        ));
    }
    let expected = Decimal::from(net) - discounts_kg;
    if (actual - expected).abs() > Decimal::from(schema::FINAL_TOTAL_TOLERANCE_KG) {
        return Err(format!(
            "peso final total ({} kg) difere do esperado ({} kg)",
            actual.normalize(),
            expected.round_dp(3).normalize()
        ));
    }
    Ok(())
}

pub enum Decoded {
    Ticket(Box<RawTicket>),
    Undecodable { id: i64 },
}

pub fn unreadable(id: i64) -> SourceRead {
    SourceRead::Invalid {
        external_id: id.to_string(),
        scale_code: None,
        problem: TicketProblem::Other {
            message: UNREADABLE_ROW.to_owned(),
        },
    }
}

enum ProductChoice {
    None,
    Skipped(String),
    Several,
    One { product: Code, ignored: Vec<String> },
}

fn choose_product(products: &[RawProduct], skip: &[String]) -> ProductChoice {
    let mut distinct: Vec<&RawProduct> = Vec::new();
    for product in products {
        if !distinct.iter().any(|p| p.product_id == product.product_id) {
            distinct.push(product);
        }
    }
    if distinct.is_empty() {
        return ProductChoice::None;
    }
    let (skipped, kept): (Vec<&RawProduct>, Vec<&RawProduct>) = distinct
        .into_iter()
        .partition(|p| skip.contains(&p.product_id.to_string()));
    match (skipped.first(), kept.len()) {
        (Some(first), 0) => ProductChoice::Skipped(first.product_id.to_string()),
        (_, 1) => {
            let id = kept[0].product_id;
            let name = products
                .iter()
                .filter(|p| p.product_id == id)
                .find_map(|p| clean(&p.name));
            ProductChoice::One {
                product: Code {
                    external_id: id.to_string(),
                    name,
                },
                ignored: skipped.iter().map(|p| p.product_id.to_string()).collect(),
            }
        }
        _ => ProductChoice::Several,
    }
}

pub fn map_ticket(ticket: &RawTicket, related: &Related, options: &MapOptions) -> SourceRead {
    let external_id = ticket.id.to_string();
    let Some(scale_code) = trim_code(&ticket.code) else {
        return SourceRead::Open { external_id };
    };
    if ticket.gross <= 0 || ticket.tare <= 0 || ticket.net <= 0 {
        return SourceRead::Open { external_id };
    }
    if let Some(kind) = ticket
        .ticket_type
        .filter(|t| schema::SKIPPED_TYPES.contains(t))
    {
        return SourceRead::Skipped {
            external_id,
            scale_code: Some(scale_code),
            reason: SkipReason::UnsupportedTicketType {
                ticket_type: kind.to_string(),
            },
        };
    }
    let invalid = |problem| SourceRead::Invalid {
        external_id: external_id.clone(),
        scale_code: Some(scale_code.clone()),
        problem,
    };
    let other = |message: &str| {
        invalid(TicketProblem::Other {
            message: message.to_owned(),
        })
    };
    if related.undecodable {
        return other(UNREADABLE_ROW);
    }

    let (product, mut notes) = match choose_product(&related.products, &options.skip_product_ids) {
        ProductChoice::None => (None, Vec::new()),
        ProductChoice::Skipped(product_id) => {
            return SourceRead::Skipped {
                external_id,
                scale_code: Some(scale_code),
                reason: SkipReason::ExcludedProduct { product_id },
            };
        }
        ProductChoice::Several => return other(SEVERAL_PRODUCTS),
        ProductChoice::One { product, ignored } => (
            Some(product),
            ignored
                .into_iter()
                .map(|product_id| ReadNote::ProductIgnored { product_id })
                .collect(),
        ),
    };

    let direction = match ticket.ticket_type {
        Some(schema::TYPE_INBOUND) => Direction::Inbound,
        Some(schema::TYPE_OUTBOUND) => Direction::Outbound,
        other => {
            return invalid(TicketProblem::UnknownDirection {
                value: other.map_or_else(|| "vazio".to_owned(), |v| v.to_string()),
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
        return other("horário da pesagem ausente");
    };
    let (Some(first), Some(second)) = (
        localize(options.zone, first_raw),
        localize(options.zone, second_raw),
    ) else {
        return other("horário da pesagem inexistente no fuso configurado");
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

    let (discounts, discounts_kg) = match direction {
        Direction::Inbound => match map_discounts(ticket.net, &related.discounts) {
            Ok((discounts, discount_notes, total_kg)) => {
                notes.extend(discount_notes);
                (discounts, total_kg)
            }
            Err(problem) => return invalid(problem),
        },
        Direction::Outbound => (Vec::new(), Decimal::ZERO),
    };
    if let Err(message) = check_final_total(ticket.final_total, ticket.net, discounts_kg) {
        return other(&message);
    }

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
            trailer_plates: [&ticket.trailer_1, &ticket.trailer_2]
                .into_iter()
                .filter_map(clean)
                .collect(),
            product,
            participants,
            discounts,
            third_party: false,
        },
        notes,
    }
}
