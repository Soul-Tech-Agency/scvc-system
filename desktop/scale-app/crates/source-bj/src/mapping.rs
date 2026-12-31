use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use rust_decimal::{Decimal, RoundingStrategy};
use scale_core::{
    Code, Direction, Discount, OpenDetails, Participant, PartnerType, ReadNote, ScaleTicket,
    SkipReason, SourceRead, TicketProblem,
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
    /// `None` too when the column isn't read or can't be: the ticket goes without it.
    pub driver_id: Option<i64>,
    pub carrier_id: Option<i64>,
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
    /// Tickets weighed from this moment on have the scale's final weight to the gram. An older one
    /// keeps the rounding it was sent with, or every one of them would change by a gram.
    pub exact_weight_since: DateTime<Utc>,
}

pub const UNREADABLE_ROW: &str = "linha do banco da balança em formato inesperado";
pub const NUMBER_OVERFLOW: &str = "valor numérico fora do limite";
pub const SEVERAL_PRODUCTS: &str = "tem mais de um produto";
/// A difference below this never holds a ticket: it goes with the scale's own final weight.
pub const ONE_GRAM_KG: Decimal = Decimal::from_parts(1, 0, 0, false, 3);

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

/// The API refuses the whole ticket over a control character in a name. Only the driver's and the
/// carrier's are cleaned: another name for the producer or the customer would send old tickets again.
fn clean_transport(value: &Option<String>) -> Option<String> {
    clean(&value.as_ref().map(|v| v.replace(char::is_control, " ")))
}

/// Same test as the SQL `finished_predicate`: a skipped type (3, 4) counts whatever its weights and code.
pub fn is_finished(ticket: &RawTicket) -> bool {
    skipped_type(ticket).is_some()
        || ticket.gross > 0
            && ticket.tare > 0
            && ticket.net > 0
            && trim_code(&ticket.code).is_some()
            && !waits_for_final_total(ticket)
}

fn skipped_type(ticket: &RawTicket) -> Option<i32> {
    ticket
        .ticket_type
        .filter(|t| schema::SKIPPED_TYPES.contains(t))
}

/// An inbound ticket without `PesoFinalTotal` is not closed yet (BJ may fill it at the end): it waits.
fn waits_for_final_total(ticket: &RawTicket) -> bool {
    ticket.ticket_type == Some(schema::TYPE_INBOUND) && ticket.final_total.is_none()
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
    let name = match kind {
        PartnerType::Driver | PartnerType::Carrier => clean_transport,
        _ => clean,
    };
    Some(Participant {
        partner_type: kind,
        external_id: id.to_string(),
        name: people.get(&id).and_then(name),
    })
}

const PERCENTAGE_PLACES: u32 = 3;
/// `Porcentagem` and `PesoFinalTotal` are floats (825.599999999999): past the milligram is noise.
const COMPUTED_PLACES: u32 = 6;

fn overflow() -> TicketProblem {
    TicketProblem::Other {
        message: NUMBER_OVERFLOW.to_owned(),
    }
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

fn to_gram(kg: Decimal) -> Decimal {
    kg.round_dp_with_strategy(3, RoundingStrategy::MidpointAwayFromZero)
}

fn map_discounts(
    net: i32,
    raw: &[RawDiscount],
    exact: bool,
    scale_final: Option<Decimal>,
) -> Result<(Vec<Discount>, Vec<ReadNote>, Decimal), TicketProblem> {
    let mut highest: HashMap<i32, (Decimal, Decimal)> = HashMap::new();
    let mut ignored: BTreeMap<i32, Decimal> = BTreeMap::new();
    for row in raw {
        // `Porcentagem` is a float: 13.000000000000002 must reach the backend as 13 (3 places at most).
        let percentage = row
            .percentage
            .round_dp_with_strategy(PERCENTAGE_PLACES, RoundingStrategy::MidpointAwayFromZero);
        if discount_name(row.kind).is_none() {
            let largest = ignored.entry(row.kind).or_default();
            *largest = percentage.max(*largest);
            continue;
        }
        if percentage < Decimal::ZERO || percentage > Decimal::from(100) {
            return Err(TicketProblem::DiscountOutOfRange {
                discount_id: row.kind.to_string(),
            });
        }
        // The scale discounts by the whole percentage; 3 places could be off by more than a gram.
        let applied = if exact && !percentage.is_zero() {
            row.percentage
        } else {
            percentage
        };
        let entry = highest.entry(row.kind).or_insert((percentage, applied));
        if applied > entry.1 {
            *entry = (percentage, applied);
        }
    }
    let mut kinds: Vec<i32> = highest.keys().copied().collect();
    kinds.sort_unstable();
    let mut lines = Vec::new();
    let mut total_kg = Decimal::ZERO;
    for kind in kinds {
        let (percentage, applied) = highest[&kind];
        let computed = Decimal::from(net)
            .checked_mul(applied)
            .and_then(|v| v.checked_div(Decimal::from(100)))
            .ok_or_else(overflow)?
            .round_dp(COMPUTED_PLACES)
            .normalize();
        total_kg = total_kg.checked_add(computed).ok_or_else(overflow)?;
        if !computed.is_zero() {
            lines.push((kind, percentage, computed, to_gram(computed)));
        }
    }
    if exact {
        // The final weight is the scale's when it agrees below a gram, rounded once; the largest
        // discount takes the gram left over.
        let net = Decimal::from(net);
        let expected = net.checked_sub(total_kg).ok_or_else(overflow)?;
        let agreed = scale_final.filter(|actual| {
            actual
                .checked_sub(expected)
                .is_some_and(|difference| difference.abs() < ONE_GRAM_KG)
        });
        let final_kg = to_gram(agreed.unwrap_or(expected)).clamp(Decimal::ZERO, net);
        let rounded: Decimal = lines.iter().map(|line| line.3).sum();
        let left_over = net - final_kg - rounded;
        if let Some(largest) = lines.iter_mut().rev().max_by_key(|line| line.2) {
            largest.3 = (largest.3 + left_over).max(Decimal::ZERO);
        }
    }
    let mut discounts = Vec::new();
    let mut notes = Vec::new();
    for (kind, percentage, computed, sent) in lines {
        let sent = sent.normalize();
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
    for (kind, percentage) in ignored {
        notes.push(ReadNote::DiscountNotSent {
            discount_id: kind.to_string(),
            percentage,
        });
    }
    Ok((discounts, notes, total_kg))
}

/// Inbound only (AC-18a). `PesoFinalTotal` must be the net minus the discount kg as computed (not
/// rounded, not the kg sent); a negative value holds the ticket (`-0.0` is 0). A difference below a
/// gram never holds it; a ticket weighed before `exact_weight_since` has a wider tolerance.
/// The caller has already made sure the value exists.
fn check_final_total(
    actual: Decimal,
    net: i32,
    discounts_kg: Decimal,
    exact: bool,
) -> Result<(), TicketProblem> {
    if to_gram(actual) < Decimal::ZERO {
        return Err(TicketProblem::FinalWeightNegative { scale_kg: actual });
    }
    let expected = Decimal::from(net)
        .checked_sub(discounts_kg)
        .ok_or_else(overflow)?;
    let difference = actual.checked_sub(expected).ok_or_else(overflow)?.abs();
    let agrees = if exact {
        difference < ONE_GRAM_KG
    } else {
        difference <= Decimal::from(schema::OLD_FINAL_TOTAL_TOLERANCE_KG)
    };
    if !agrees {
        return Err(TicketProblem::FinalWeightMismatch {
            system_kg: expected.round_dp(3).normalize(),
            scale_kg: actual.normalize(),
        });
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

fn known_direction(ticket: &RawTicket) -> Option<Direction> {
    match ticket.ticket_type {
        Some(schema::TYPE_INBOUND) => Some(Direction::Inbound),
        Some(schema::TYPE_OUTBOUND) => Some(Direction::Outbound),
        _ => None,
    }
}

/// `None` for an excluded product: the system never knows of it.
fn open_details(
    ticket: &RawTicket,
    related: &Related,
    options: &MapOptions,
) -> Option<OpenDetails> {
    let product_name = match choose_product(&related.products, &options.skip_product_ids) {
        ProductChoice::Skipped(_) => return None,
        ProductChoice::One { product, .. } => product.name,
        ProductChoice::None | ProductChoice::Several => None,
    };
    let person = |id: Option<i64>| id.and_then(|id| related.people.get(&id)).and_then(clean);
    let weighed = |weight: i32| (weight > 0).then_some(weight);
    Some(OpenDetails {
        scale_code: trim_code(&ticket.code),
        direction: known_direction(ticket),
        product_name,
        producer_name: person(ticket.producer_id),
        customer_name: person(ticket.customer_id),
        tractor_plate: clean(&ticket.plate),
        gross_weight_kg: weighed(ticket.gross),
        tare_weight_kg: weighed(ticket.tare),
        first_weighing_at: [
            (ticket.gross, ticket.gross_at),
            (ticket.tare, ticket.tare_at),
        ]
        .into_iter()
        .filter(|(weight, _)| *weight > 0)
        .filter_map(|(_, at)| at)
        .min()
        .and_then(|at| localize(options.zone, at)),
    })
}

pub fn map_ticket(ticket: &RawTicket, related: &Related, options: &MapOptions) -> SourceRead {
    let external_id = ticket.id.to_string();
    // AC-16a: the type comes first; a type 3 or 4 ticket is skipped whatever else is wrong with it.
    if let Some(kind) = skipped_type(ticket) {
        return SourceRead::Skipped {
            external_id,
            scale_code: trim_code(&ticket.code),
            reason: SkipReason::UnsupportedTicketType {
                ticket_type: kind.to_string(),
            },
        };
    }
    let Some(scale_code) = trim_code(&ticket.code) else {
        return SourceRead::Open {
            external_id,
            closing_since: None,
            details: open_details(ticket, related, options),
        };
    };
    if ticket.gross <= 0 || ticket.tare <= 0 || ticket.net <= 0 {
        return SourceRead::Open {
            external_id,
            closing_since: None,
            details: open_details(ticket, related, options),
        };
    }
    if waits_for_final_total(ticket) {
        // Inbound: the tare is the second weighing; the ticket only waits for BJ to close it.
        return SourceRead::Open {
            external_id,
            closing_since: ticket.tare_at.and_then(|at| localize(options.zone, at)),
            details: open_details(ticket, related, options),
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

    let Some(direction) = known_direction(ticket) else {
        return invalid(TicketProblem::UnknownDirection {
            value: ticket
                .ticket_type
                .map_or_else(|| "vazio".to_owned(), |v| v.to_string()),
        });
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

    let participants = [
        (PartnerType::Producer, ticket.producer_id),
        (PartnerType::Customer, ticket.customer_id),
        (PartnerType::Driver, ticket.driver_id),
        (PartnerType::Carrier, ticket.carrier_id),
    ]
    .into_iter()
    .filter_map(|(kind, id)| participant(kind, id, &related.people))
    .collect();

    let mut hold = None;
    let discounts = match direction {
        Direction::Inbound => {
            let exact = second.with_timezone(&Utc) >= options.exact_weight_since;
            let (discounts, discount_notes, discounts_kg) =
                match map_discounts(ticket.net, &related.discounts, exact, ticket.final_total) {
                    Ok(mapped) => mapped,
                    Err(problem) => return invalid(problem),
                };
            notes.extend(discount_notes);
            // `waits_for_final_total` already returned `Open` for a missing value.
            if let Some(actual) = ticket.final_total {
                match check_final_total(actual, ticket.net, discounts_kg, exact) {
                    Ok(()) => {}
                    Err(problem @ TicketProblem::Other { .. }) => return invalid(problem),
                    Err(problem) => hold = Some(problem),
                }
            }
            discounts
        }
        // AC-18a: PesoFinalTotal is not compared on outbound tickets.
        Direction::Outbound => Vec::new(),
    };

    let mapped = ScaleTicket {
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
    };
    match hold {
        Some(problem) => SourceRead::Held {
            ticket: mapped,
            notes,
            problem,
        },
        None => SourceRead::Finished {
            ticket: mapped,
            notes,
        },
    }
}
