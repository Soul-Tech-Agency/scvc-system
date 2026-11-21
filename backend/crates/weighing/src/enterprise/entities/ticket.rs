use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{PartnerType, TicketStockKind};
use uuid::Uuid;

use super::{micros, required};
use crate::enterprise::value_objects::{
    Direction, MAX_MEASURED_VALUE, MAX_PERCENTAGE, Plate, StockStatus, checked_decimal, rules,
};

const MAX_CODE: usize = 64;
const MAX_NAME: usize = 200;
const MAX_PLATE: usize = 10;
const MAX_TRAILER_PLATES: usize = 5;
const MAX_PARTICIPANTS: usize = 5;
const MAX_DISCOUNTS: usize = 30;

macro_rules! indexed {
    ($prefix:literal, $suffix:literal, [$($i:literal),+]) => {
        [$(concat!($prefix, ".", $i, $suffix)),+]
    };
}

const TRAILER_PLATES: [&str; MAX_TRAILER_PLATES] = indexed!("trailer_plates", "", [0, 1, 2, 3, 4]);
const PARTICIPANT_CODES: [&str; MAX_PARTICIPANTS] =
    indexed!("participants", ".external_id", [0, 1, 2, 3, 4]);
const PARTICIPANT_NAMES: [&str; MAX_PARTICIPANTS] =
    indexed!("participants", ".name", [0, 1, 2, 3, 4]);
const DISCOUNT_CODES: [&str; MAX_DISCOUNTS] = indexed!(
    "discounts",
    ".external_id",
    [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29
    ]
);
const DISCOUNT_NAMES: [&str; MAX_DISCOUNTS] = indexed!(
    "discounts",
    ".name",
    [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
        25, 26, 27, 28, 29
    ]
);

fn limited(field: &'static str, value: &str, max: usize) -> Result<String, DomainError> {
    let value = required(field, value)?;
    if value.chars().count() > max {
        return Err(DomainError::invalid(
            field,
            format!("Use no máximo {max} caracteres."),
        ));
    }
    Ok(value)
}

fn at_most(field: &'static str, len: usize, max: usize) -> Result<(), DomainError> {
    if len > max {
        return Err(DomainError::invalid(
            field,
            format!("Envie no máximo {max} itens."),
        ));
    }
    Ok(())
}

fn limited_plate(value: &str, field: &'static str) -> Result<Plate, DomainError> {
    let plate = Plate::new(value, field)?;
    if plate.as_str().chars().count() > MAX_PLATE {
        return Err(DomainError::invalid(
            field,
            format!("Use no máximo {MAX_PLATE} caracteres."),
        ));
    }
    Ok(plate)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductCode {
    pub(crate) external_id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParticipantCode {
    pub(crate) partner_type: PartnerType,
    pub(crate) external_id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscountCode {
    pub(crate) external_id: String,
    pub(crate) name: String,
    pub(crate) measured_value: Option<Decimal>,
    pub(crate) discount_percentage: Option<Decimal>,
    pub(crate) weight_kg: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TicketProduct {
    pub(crate) alias_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Participant {
    pub(crate) partner_type: PartnerType,
    pub(crate) alias_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Discount {
    pub(crate) alias_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) name: String,
    pub(crate) measured_value: Option<Decimal>,
    pub(crate) discount_percentage: Option<Decimal>,
    pub(crate) weight_kg: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TicketStock {
    pub(crate) status: StockStatus,
    pub(crate) movement_id: Option<Uuid>,
    pub(crate) rejection: Option<String>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) alerted_at: Option<DateTime<Utc>>,
}

impl TicketStock {
    fn awaiting() -> Self {
        Self {
            status: StockStatus::AwaitingLinks,
            movement_id: None,
            rejection: None,
            harvest_id: None,
            alerted_at: None,
        }
    }
}

pub(crate) struct TicketFields {
    pub(crate) company_id: Uuid,
    pub(crate) scale_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) scale_code: String,
    pub(crate) direction: Direction,
    pub(crate) tare_weight_kg: i32,
    pub(crate) gross_weight_kg: i32,
    pub(crate) first_weighing_at: DateTime<Utc>,
    pub(crate) second_weighing_at: DateTime<Utc>,
    pub(crate) tractor_plate: Option<String>,
    pub(crate) trailer_plates: Vec<String>,
    pub(crate) product: Option<ProductCode>,
    pub(crate) participants: Vec<ParticipantCode>,
    pub(crate) discounts: Vec<DiscountCode>,
    pub(crate) third_party: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Header {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: Direction,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<Plate>,
    trailer_plates: Vec<Plate>,
    third_party: bool,
    created_at: DateTime<Utc>,
}

impl Header {
    fn check(&self) -> Result<(), DomainError> {
        if self.tare_weight_kg <= 0 {
            return Err(DomainError::invalid(
                "tare_weight_kg",
                "A tara deve ser maior que zero.",
            ));
        }
        if self.gross_weight_kg < self.tare_weight_kg {
            return Err(DomainError::invalid(
                "gross_weight_kg",
                "O peso bruto não pode ser menor que a tara.",
            ));
        }
        if self.second_weighing_at < self.first_weighing_at {
            return Err(DomainError::invalid(
                "second_weighing_at",
                "A 2ª pesagem não pode ser antes da 1ª.",
            ));
        }
        Ok(())
    }

    fn net_weight_kg(&self) -> i32 {
        self.gross_weight_kg - self.tare_weight_kg
    }
}

fn check_participant_types<'a>(
    types: impl Iterator<Item = &'a PartnerType>,
) -> Result<(), DomainError> {
    let mut seen = HashSet::new();
    if types.into_iter().all(|t| seen.insert(*t)) {
        Ok(())
    } else {
        Err(DomainError::invalid(
            "participants",
            "Só pode haver um participante de cada tipo.",
        ))
    }
}

fn check_discounts<'a>(
    net_weight_kg: i32,
    discounts: impl Iterator<Item = (&'a str, i32)>,
) -> Result<(), DomainError> {
    let mut seen = HashSet::new();
    let mut total: i64 = 0;
    for (external_id, weight_kg) in discounts {
        if !seen.insert(external_id) {
            return Err(DomainError::invalid(
                "discounts",
                "Só pode haver um desconto de cada tipo.",
            ));
        }
        if weight_kg < 0 {
            return Err(DomainError::invalid(
                "weight_kg",
                "O peso do desconto não pode ser negativo.",
            ));
        }
        total += i64::from(weight_kg);
    }
    if total > i64::from(net_weight_kg) {
        return Err(DomainError::invalid(
            "discounts",
            "Os descontos não podem passar do peso líquido.",
        ));
    }
    Ok(())
}

fn optional_decimal(
    value: Option<Decimal>,
    field: &'static str,
    max: Decimal,
) -> Result<Option<Decimal>, DomainError> {
    value.map(|v| checked_decimal(v, field, max)).transpose()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TicketDraft {
    header: Header,
    product: Option<ProductCode>,
    participants: Vec<ParticipantCode>,
    discounts: Vec<DiscountCode>,
    sent_fingerprint: String,
}

impl TicketDraft {
    pub(crate) fn new(fields: TicketFields) -> Result<Self, DomainError> {
        at_most(
            "trailer_plates",
            fields.trailer_plates.len(),
            MAX_TRAILER_PLATES,
        )?;
        at_most("participants", fields.participants.len(), MAX_PARTICIPANTS)?;
        at_most("discounts", fields.discounts.len(), MAX_DISCOUNTS)?;
        let header = Header {
            id: Uuid::now_v7(),
            company_id: fields.company_id,
            scale_id: fields.scale_id,
            external_id: limited("external_id", &fields.external_id, MAX_CODE)?,
            scale_code: limited("scale_code", &fields.scale_code, MAX_CODE)?,
            direction: fields.direction,
            tare_weight_kg: fields.tare_weight_kg,
            gross_weight_kg: fields.gross_weight_kg,
            first_weighing_at: micros(fields.first_weighing_at),
            second_weighing_at: micros(fields.second_weighing_at),
            tractor_plate: fields
                .tractor_plate
                .as_deref()
                .map(|p| limited_plate(p, "tractor_plate"))
                .transpose()?,
            trailer_plates: fields
                .trailer_plates
                .iter()
                .zip(TRAILER_PLATES)
                .map(|(p, field)| limited_plate(p, field))
                .collect::<Result<_, _>>()?,
            third_party: fields.third_party,
            created_at: micros(Utc::now()),
        };
        header.check()?;
        let product = fields
            .product
            .map(|p| {
                Ok::<_, DomainError>(ProductCode {
                    external_id: limited("product.external_id", &p.external_id, MAX_CODE)?,
                    name: limited("product.name", &p.name, MAX_NAME)?,
                })
            })
            .transpose()?;
        let participants = fields
            .participants
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                Ok(ParticipantCode {
                    partner_type: p.partner_type,
                    external_id: limited(PARTICIPANT_CODES[i], &p.external_id, MAX_CODE)?,
                    name: limited(PARTICIPANT_NAMES[i], &p.name, MAX_NAME)?,
                })
            })
            .collect::<Result<Vec<_>, DomainError>>()?;
        check_participant_types(participants.iter().map(|p| &p.partner_type))?;
        let discounts = fields
            .discounts
            .into_iter()
            .enumerate()
            .map(|(i, d)| {
                Ok(DiscountCode {
                    external_id: limited(DISCOUNT_CODES[i], &d.external_id, MAX_CODE)?,
                    name: limited(DISCOUNT_NAMES[i], &d.name, MAX_NAME)?,
                    measured_value: optional_decimal(
                        d.measured_value,
                        "measured_value",
                        MAX_MEASURED_VALUE,
                    )?,
                    discount_percentage: optional_decimal(
                        d.discount_percentage,
                        "discount_percentage",
                        MAX_PERCENTAGE,
                    )?,
                    weight_kg: d.weight_kg,
                })
            })
            .collect::<Result<Vec<_>, DomainError>>()?;
        check_discounts(
            header.net_weight_kg(),
            discounts
                .iter()
                .map(|d| (d.external_id.as_str(), d.weight_kg)),
        )?;
        Ok(Self {
            header,
            product,
            participants,
            discounts,
            sent_fingerprint: String::new(),
        })
    }

    pub(crate) fn with_fingerprint(mut self, fingerprint: String) -> Self {
        self.sent_fingerprint = fingerprint;
        self
    }

    pub(crate) fn resolve(
        &self,
        product_alias_id: Option<Uuid>,
        participant_alias_ids: &HashMap<PartnerType, Uuid>,
        discount_alias_ids: &HashMap<String, Uuid>,
    ) -> Result<Ticket, DomainError> {
        let missing = |field| DomainError::invalid(field, "Código da balança não resolvido.");
        let product = match (&self.product, product_alias_id) {
            (Some(code), Some(alias_id)) => Some(TicketProduct {
                alias_id,
                external_id: code.external_id.clone(),
                name: code.name.clone(),
            }),
            (None, _) => None,
            (Some(_), None) => return Err(missing("product")),
        };
        let participants = self
            .participants
            .iter()
            .map(|code| {
                Ok(Participant {
                    partner_type: code.partner_type,
                    alias_id: *participant_alias_ids
                        .get(&code.partner_type)
                        .ok_or_else(|| missing("participants"))?,
                    external_id: code.external_id.clone(),
                    name: code.name.clone(),
                })
            })
            .collect::<Result<_, DomainError>>()?;
        let discounts = self
            .discounts
            .iter()
            .map(|code| {
                Ok(Discount {
                    alias_id: *discount_alias_ids
                        .get(&code.external_id)
                        .ok_or_else(|| missing("discounts"))?,
                    external_id: code.external_id.clone(),
                    name: code.name.clone(),
                    measured_value: code.measured_value,
                    discount_percentage: code.discount_percentage,
                    weight_kg: code.weight_kg,
                })
            })
            .collect::<Result<_, DomainError>>()?;
        Ok(Ticket {
            header: self.header.clone(),
            product,
            participants,
            discounts,
            sent_fingerprint: self.sent_fingerprint.clone(),
            stock: TicketStock::awaiting(),
            deleted_at: None,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.header.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.header.company_id
    }

    pub(crate) fn scale_id(&self) -> Uuid {
        self.header.scale_id
    }

    pub(crate) fn external_id(&self) -> &str {
        &self.header.external_id
    }

    pub(crate) fn scale_code(&self) -> &str {
        &self.header.scale_code
    }

    pub(crate) fn direction(&self) -> Direction {
        self.header.direction
    }

    pub(crate) fn tare_weight_kg(&self) -> i32 {
        self.header.tare_weight_kg
    }

    pub(crate) fn gross_weight_kg(&self) -> i32 {
        self.header.gross_weight_kg
    }

    pub(crate) fn first_weighing_at(&self) -> DateTime<Utc> {
        self.header.first_weighing_at
    }

    pub(crate) fn second_weighing_at(&self) -> DateTime<Utc> {
        self.header.second_weighing_at
    }

    pub(crate) fn tractor_plate(&self) -> Option<&Plate> {
        self.header.tractor_plate.as_ref()
    }

    pub(crate) fn trailer_plates(&self) -> &[Plate] {
        &self.header.trailer_plates
    }

    pub(crate) fn third_party(&self) -> bool {
        self.header.third_party
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.header.created_at
    }

    pub(crate) fn product(&self) -> Option<&ProductCode> {
        self.product.as_ref()
    }

    pub(crate) fn participants(&self) -> &[ParticipantCode] {
        &self.participants
    }

    pub(crate) fn discounts(&self) -> &[DiscountCode] {
        &self.discounts
    }

    pub(crate) fn discount_weight_kg(&self) -> i32 {
        self.discounts.iter().map(|d| d.weight_kg).sum()
    }

    pub(crate) fn sent_fingerprint(&self) -> &str {
        &self.sent_fingerprint
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParticipantLink {
    pub(crate) partner_type: PartnerType,
    pub(crate) partner_id: Option<Uuid>,
    pub(crate) own_stock: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StockLinks {
    pub(crate) product_id: Option<Uuid>,
    pub(crate) participants: Vec<ParticipantLink>,
}

impl StockLinks {
    fn participant(&self, partner_type: PartnerType) -> Option<&ParticipantLink> {
        self.participants
            .iter()
            .find(|p| p.partner_type == partner_type)
    }

    pub(crate) fn partner_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self
            .participants
            .iter()
            .filter_map(|p| p.partner_id)
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StockRequest {
    pub(crate) kind: TicketStockKind,
    pub(crate) product_id: Uuid,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) counterparty_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) quantity_grams: i64,
    pub(crate) occurred_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StockDecision {
    Skipped,
    AwaitingLinks,
    Requested(StockRequest),
}

impl StockDecision {
    fn status(&self) -> StockStatus {
        match self {
            Self::Skipped => StockStatus::Skipped,
            Self::AwaitingLinks => StockStatus::AwaitingLinks,
            Self::Requested(_) => StockStatus::Requested,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StockResult {
    Posted(Uuid),
    Rejected(String),
    Reversed(Uuid),
    ReversalRejected(String),
}

pub(crate) struct TicketParts {
    pub(crate) id: Uuid,
    pub(crate) company_id: Uuid,
    pub(crate) scale_id: Uuid,
    pub(crate) external_id: String,
    pub(crate) scale_code: String,
    pub(crate) direction: Direction,
    pub(crate) tare_weight_kg: i32,
    pub(crate) gross_weight_kg: i32,
    pub(crate) first_weighing_at: DateTime<Utc>,
    pub(crate) second_weighing_at: DateTime<Utc>,
    pub(crate) tractor_plate: Option<Plate>,
    pub(crate) trailer_plates: Vec<Plate>,
    pub(crate) product: Option<TicketProduct>,
    pub(crate) participants: Vec<Participant>,
    pub(crate) discounts: Vec<Discount>,
    pub(crate) third_party: bool,
    pub(crate) sent_fingerprint: String,
    pub(crate) stock: TicketStock,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ticket {
    header: Header,
    product: Option<TicketProduct>,
    participants: Vec<Participant>,
    discounts: Vec<Discount>,
    sent_fingerprint: String,
    stock: TicketStock,
    deleted_at: Option<DateTime<Utc>>,
}

impl Ticket {
    pub(crate) fn restore(parts: TicketParts) -> Result<Self, DomainError> {
        let header = Header {
            id: parts.id,
            company_id: parts.company_id,
            scale_id: parts.scale_id,
            external_id: parts.external_id,
            scale_code: parts.scale_code,
            direction: parts.direction,
            tare_weight_kg: parts.tare_weight_kg,
            gross_weight_kg: parts.gross_weight_kg,
            first_weighing_at: parts.first_weighing_at,
            second_weighing_at: parts.second_weighing_at,
            tractor_plate: parts.tractor_plate,
            trailer_plates: parts.trailer_plates,
            third_party: parts.third_party,
            created_at: parts.created_at,
        };
        header.check()?;
        check_participant_types(parts.participants.iter().map(|p| &p.partner_type))?;
        check_discounts(
            header.net_weight_kg(),
            parts
                .discounts
                .iter()
                .map(|d| (d.external_id.as_str(), d.weight_kg)),
        )?;
        Ok(Self {
            header,
            product: parts.product,
            participants: parts.participants,
            discounts: parts.discounts,
            sent_fingerprint: parts.sent_fingerprint,
            stock: parts.stock,
            deleted_at: parts.deleted_at,
        })
    }

    pub(crate) fn decide(&self, links: &StockLinks) -> StockDecision {
        if self.header.third_party || self.product.is_none() || self.net_weight_kg() == 0 {
            return StockDecision::Skipped;
        }
        let Some(product_id) = links.product_id else {
            return StockDecision::AwaitingLinks;
        };
        let owner_id = match links.participant(PartnerType::Producer) {
            Some(link) if link.own_stock => None,
            Some(ParticipantLink {
                partner_id: Some(partner_id),
                ..
            }) => Some(*partner_id),
            _ => return StockDecision::AwaitingLinks,
        };
        let counterparty_id = match self.header.direction {
            Direction::Outbound => links
                .participant(PartnerType::Customer)
                .and_then(|link| link.partner_id),
            Direction::Inbound => None,
        };
        StockDecision::Requested(StockRequest {
            kind: self.header.direction.stock_kind(),
            product_id,
            owner_id,
            counterparty_id,
            harvest_id: self.stock.harvest_id,
            quantity_grams: i64::from(self.net_weight_kg()) * 1000,
            occurred_at: self.header.second_weighing_at,
        })
    }

    pub(crate) fn enter_stock(&mut self, links: &StockLinks) -> StockDecision {
        let decision = self.decide(links);
        self.stock.status = decision.status();
        self.stock.rejection = None;
        decision
    }

    pub(crate) fn request_stock(&mut self, links: &StockLinks) -> Option<StockRequest> {
        if self.stock.status != StockStatus::AwaitingLinks || self.deleted_at.is_some() {
            return None;
        }
        match self.decide(links) {
            StockDecision::Requested(request) => {
                self.stock.status = StockStatus::Requested;
                Some(request)
            }
            StockDecision::Skipped | StockDecision::AwaitingLinks => None,
        }
    }

    pub(crate) fn repost(
        &mut self,
        harvest_id: Option<Uuid>,
        links: &StockLinks,
    ) -> Result<StockDecision, DomainError> {
        if !matches!(
            self.stock.status,
            StockStatus::Rejected | StockStatus::Reverted
        ) {
            return Err(rules::ticket_not_repostable());
        }
        self.stock.harvest_id = harvest_id;
        Ok(self.enter_stock(links))
    }

    pub(crate) fn revert(&mut self) -> Result<Uuid, DomainError> {
        match (self.stock.status, self.stock.movement_id) {
            (StockStatus::Posted, Some(movement_id)) => {
                self.stock.status = StockStatus::ReversalRequested;
                self.stock.rejection = None;
                Ok(movement_id)
            }
            _ => Err(rules::ticket_not_posted()),
        }
    }

    pub(crate) fn apply(&mut self, result: StockResult) -> Option<StockStatus> {
        let expected = self.stock.status;
        match (expected, result) {
            (StockStatus::Requested, StockResult::Posted(movement_id)) => {
                self.stock.status = StockStatus::Posted;
                self.stock.movement_id = Some(movement_id);
            }
            (StockStatus::Requested, StockResult::Rejected(code)) => {
                self.stock.status = StockStatus::Rejected;
                self.stock.rejection = Some(code);
            }
            (StockStatus::ReversalRequested, StockResult::Reversed(_)) => {
                self.stock.status = StockStatus::Reverted;
                self.stock.movement_id = None;
            }
            (StockStatus::ReversalRequested, StockResult::ReversalRejected(code)) => {
                self.stock.status = StockStatus::Posted;
                self.stock.rejection = Some(code);
            }
            _ => return None,
        }
        Some(expected)
    }

    #[cfg(test)]
    pub(crate) fn mark_alerted(&mut self, at: DateTime<Utc>) {
        self.stock.alerted_at = Some(at);
    }

    pub(crate) fn ensure_removable(&self) -> Result<(), DomainError> {
        if self.stock.status.in_stock() {
            return Err(rules::ticket_in_stock());
        }
        Ok(())
    }

    pub(crate) fn remove(&mut self) -> Result<(), DomainError> {
        self.ensure_removable()?;
        self.deleted_at = Some(micros(Utc::now()));
        Ok(())
    }

    pub(crate) fn id(&self) -> Uuid {
        self.header.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.header.company_id
    }

    pub(crate) fn scale_id(&self) -> Uuid {
        self.header.scale_id
    }

    pub(crate) fn external_id(&self) -> &str {
        &self.header.external_id
    }

    pub(crate) fn scale_code(&self) -> &str {
        &self.header.scale_code
    }

    pub(crate) fn direction(&self) -> Direction {
        self.header.direction
    }

    pub(crate) fn tare_weight_kg(&self) -> i32 {
        self.header.tare_weight_kg
    }

    pub(crate) fn gross_weight_kg(&self) -> i32 {
        self.header.gross_weight_kg
    }

    pub(crate) fn net_weight_kg(&self) -> i32 {
        self.header.net_weight_kg()
    }

    pub(crate) fn discount_weight_kg(&self) -> i32 {
        self.discounts.iter().map(|d| d.weight_kg).sum()
    }

    pub(crate) fn final_weight_kg(&self) -> i32 {
        self.net_weight_kg() - self.discount_weight_kg()
    }

    pub(crate) fn first_weighing_at(&self) -> DateTime<Utc> {
        self.header.first_weighing_at
    }

    pub(crate) fn second_weighing_at(&self) -> DateTime<Utc> {
        self.header.second_weighing_at
    }

    pub(crate) fn tractor_plate(&self) -> Option<&Plate> {
        self.header.tractor_plate.as_ref()
    }

    pub(crate) fn trailer_plates(&self) -> &[Plate] {
        &self.header.trailer_plates
    }

    pub(crate) fn product(&self) -> Option<&TicketProduct> {
        self.product.as_ref()
    }

    pub(crate) fn participants(&self) -> &[Participant] {
        &self.participants
    }

    pub(crate) fn discounts(&self) -> &[Discount] {
        &self.discounts
    }

    pub(crate) fn third_party(&self) -> bool {
        self.header.third_party
    }

    pub(crate) fn sent_fingerprint(&self) -> &str {
        &self.sent_fingerprint
    }

    pub(crate) fn stock(&self) -> &TicketStock {
        &self.stock
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.header.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::str::FromStr;

    use chrono::TimeZone;

    use super::*;

    pub(crate) fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, 13, hour, minute, 0).unwrap()
    }

    pub(crate) fn decimal(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    pub(crate) fn fields(company_id: Uuid, scale_id: Uuid) -> TicketFields {
        TicketFields {
            company_id,
            scale_id,
            external_id: " 900 ".into(),
            scale_code: "A-1".into(),
            direction: Direction::Inbound,
            tare_weight_kg: 15000,
            gross_weight_kg: 48000,
            first_weighing_at: at(17, 20),
            second_weighing_at: at(18, 5),
            tractor_plate: Some("abc-1d23".into()),
            trailer_plates: vec!["XYZ9K87".into()],
            product: Some(ProductCode {
                external_id: "12".into(),
                name: "MILHO".into(),
            }),
            participants: vec![
                ParticipantCode {
                    partner_type: PartnerType::Producer,
                    external_id: "15".into(),
                    name: "MARCO".into(),
                },
                ParticipantCode {
                    partner_type: PartnerType::Customer,
                    external_id: "7".into(),
                    name: "CEREALISTA".into(),
                },
            ],
            discounts: vec![DiscountCode {
                external_id: "1".into(),
                name: "UMIDADE".into(),
                measured_value: Some(decimal("18.0")),
                discount_percentage: Some(decimal("4.5")),
                weight_kg: 1485,
            }],
            third_party: false,
        }
    }

    pub(crate) fn resolve(draft: &TicketDraft) -> Ticket {
        let participants = draft
            .participants()
            .iter()
            .map(|p| (p.partner_type, Uuid::now_v7()))
            .collect();
        let discounts = draft
            .discounts()
            .iter()
            .map(|d| (d.external_id.clone(), Uuid::now_v7()))
            .collect();
        draft
            .resolve(
                draft.product().map(|_| Uuid::now_v7()),
                &participants,
                &discounts,
            )
            .unwrap()
    }

    pub(crate) fn ticket(fields: TicketFields) -> Ticket {
        resolve(
            &TicketDraft::new(fields)
                .unwrap()
                .with_fingerprint("f".into()),
        )
    }

    pub(crate) fn links(product_id: Option<Uuid>, producer: Option<Uuid>) -> StockLinks {
        StockLinks {
            product_id,
            participants: vec![ParticipantLink {
                partner_type: PartnerType::Producer,
                partner_id: producer,
                own_stock: false,
            }],
        }
    }

    fn invalid(result: Result<TicketDraft, DomainError>) -> Option<&'static str> {
        match result {
            Err(DomainError::Invalid { field, .. }) => Some(field),
            _ => None,
        }
    }

    #[test]
    fn a_draft_trims_normalizes_and_computes_the_weights() {
        let draft = TicketDraft::new(fields(Uuid::now_v7(), Uuid::now_v7())).unwrap();
        let ticket = resolve(&draft);

        assert_eq!(draft.external_id(), "900");
        assert_eq!(draft.tractor_plate().unwrap().as_str(), "ABC1D23");
        assert_eq!(
            draft.discounts()[0].measured_value.unwrap().to_string(),
            "18.000"
        );
        assert_eq!(
            draft.discounts()[0]
                .discount_percentage
                .unwrap()
                .to_string(),
            "4.500"
        );
        assert_eq!(ticket.net_weight_kg(), 33000);
        assert_eq!(ticket.discount_weight_kg(), 1485);
        assert_eq!(ticket.final_weight_kg(), 31515);
        assert_eq!(ticket.stock().status, StockStatus::AwaitingLinks);
    }

    #[test]
    fn a_draft_rejects_broken_weights_and_times() {
        let company = Uuid::now_v7();
        type Change = Box<dyn Fn(&mut TicketFields)>;
        let cases: Vec<(Change, &str)> = vec![
            (Box::new(|f| f.tare_weight_kg = 0), "tare_weight_kg"),
            (Box::new(|f| f.gross_weight_kg = 14999), "gross_weight_kg"),
            (
                Box::new(|f| f.second_weighing_at = at(17, 19)),
                "second_weighing_at",
            ),
            (Box::new(|f| f.external_id = " ".into()), "external_id"),
            (Box::new(|f| f.scale_code = String::new()), "scale_code"),
            (
                Box::new(|f| f.tractor_plate = Some("-".into())),
                "tractor_plate",
            ),
            (
                Box::new(|f| f.trailer_plates = vec!["".into()]),
                "trailer_plates.0",
            ),
        ];
        for (change, field) in cases {
            let mut fields = fields(company, Uuid::now_v7());
            change(&mut fields);
            assert_eq!(invalid(TicketDraft::new(fields)), Some(field));
        }
    }

    #[test]
    fn a_draft_rejects_repeated_types_and_discounts_and_discounts_above_the_net_weight() {
        let company = Uuid::now_v7();
        let mut repeated_type = fields(company, Uuid::now_v7());
        repeated_type.participants[1].partner_type = PartnerType::Producer;
        let mut repeated_discount = fields(company, Uuid::now_v7());
        repeated_discount
            .discounts
            .push(repeated_discount.discounts[0].clone());
        let mut too_heavy = fields(company, Uuid::now_v7());
        too_heavy.discounts[0].weight_kg = 33001;
        let mut negative = fields(company, Uuid::now_v7());
        negative.discounts[0].weight_kg = -1;
        let mut exact = fields(company, Uuid::now_v7());
        exact.discounts[0].weight_kg = 33000;

        assert_eq!(
            invalid(TicketDraft::new(repeated_type)),
            Some("participants")
        );
        assert_eq!(
            invalid(TicketDraft::new(repeated_discount)),
            Some("discounts")
        );
        assert_eq!(invalid(TicketDraft::new(too_heavy)), Some("discounts"));
        assert_eq!(invalid(TicketDraft::new(negative)), Some("weight_kg"));
        assert!(TicketDraft::new(exact).is_ok());
    }

    #[test]
    fn a_draft_checks_the_decimals_against_their_columns() {
        let company = Uuid::now_v7();
        let mut places = fields(company, Uuid::now_v7());
        places.discounts[0].measured_value = Some(decimal("18.0001"));
        let mut percentage = fields(company, Uuid::now_v7());
        percentage.discounts[0].discount_percentage = Some(decimal("100.5"));
        let mut empty_name = fields(company, Uuid::now_v7());
        empty_name.product = Some(ProductCode {
            external_id: "12".into(),
            name: " ".into(),
        });

        assert_eq!(invalid(TicketDraft::new(places)), Some("measured_value"));
        assert_eq!(
            invalid(TicketDraft::new(percentage)),
            Some("discount_percentage")
        );
        assert_eq!(invalid(TicketDraft::new(empty_name)), Some("product.name"));
    }

    #[test]
    fn a_draft_limits_text_lengths_and_list_sizes() {
        let company = Uuid::now_v7();
        let long = |n: usize| "Ç".repeat(n);
        type Change = Box<dyn Fn(&mut TicketFields)>;
        let cases: Vec<(Change, &str)> = vec![
            (Box::new(move |f| f.external_id = long(65)), "external_id"),
            (Box::new(move |f| f.scale_code = long(65)), "scale_code"),
            (
                Box::new(move |f| f.product.as_mut().unwrap().external_id = long(65)),
                "product.external_id",
            ),
            (
                Box::new(move |f| f.product.as_mut().unwrap().name = long(201)),
                "product.name",
            ),
            (
                Box::new(move |f| f.participants[1].external_id = long(65)),
                "participants.1.external_id",
            ),
            (
                Box::new(move |f| f.participants[0].name = long(201)),
                "participants.0.name",
            ),
            (
                Box::new(move |f| f.discounts[0].external_id = long(65)),
                "discounts.0.external_id",
            ),
            (
                Box::new(move |f| f.discounts[0].name = long(201)),
                "discounts.0.name",
            ),
            (
                Box::new(|f| f.tractor_plate = Some("ABC-1D23-XYZ9".into())),
                "tractor_plate",
            ),
            (
                Box::new(|f| f.trailer_plates.push("AAAAA111111".into())),
                "trailer_plates.1",
            ),
            (
                Box::new(|f| f.trailer_plates = vec!["XYZ9K87".into(); 6]),
                "trailer_plates",
            ),
            (
                Box::new(|f| {
                    f.participants = vec![f.participants[0].clone(); 6];
                }),
                "participants",
            ),
            (
                Box::new(|f| f.discounts = vec![f.discounts[0].clone(); 31]),
                "discounts",
            ),
        ];
        for (change, field) in cases {
            let mut fields = fields(company, Uuid::now_v7());
            change(&mut fields);
            assert_eq!(invalid(TicketDraft::new(fields)), Some(field));
        }
    }

    #[test]
    fn a_draft_accepts_every_limit_after_trimming() {
        let mut fields = fields(Uuid::now_v7(), Uuid::now_v7());
        fields.external_id = format!("  {}  ", "Ç".repeat(64));
        fields.scale_code = "x".repeat(64);
        fields.product.as_mut().unwrap().name = "N".repeat(200);
        fields.participants[0].name = "N".repeat(200);
        fields.discounts[0].external_id = "1".repeat(64);
        fields.tractor_plate = Some("ABC-12345-67".into());
        fields.trailer_plates = vec!["XYZ9K87".into(); 5];
        fields.discounts = (0..30)
            .map(|i| DiscountCode {
                external_id: i.to_string(),
                name: "D".repeat(200),
                measured_value: None,
                discount_percentage: None,
                weight_kg: 0,
            })
            .collect();

        let draft = TicketDraft::new(fields).unwrap();

        assert_eq!(draft.external_id().chars().count(), 64);
        assert_eq!(draft.tractor_plate().unwrap().as_str(), "ABC1234567");
        assert_eq!(draft.discounts().len(), 30);
    }

    #[test]
    fn decides_skipped_without_product_with_zero_net_weight_or_third_party() {
        let company = Uuid::now_v7();
        let mut no_product = fields(company, Uuid::now_v7());
        no_product.product = None;
        let mut zero = fields(company, Uuid::now_v7());
        zero.gross_weight_kg = zero.tare_weight_kg;
        zero.discounts.clear();
        let mut third_party = fields(company, Uuid::now_v7());
        third_party.third_party = true;
        let complete = links(Some(Uuid::now_v7()), Some(Uuid::now_v7()));

        for fields in [no_product, zero, third_party] {
            assert_eq!(ticket(fields).decide(&complete), StockDecision::Skipped);
        }
    }

    #[test]
    fn waits_for_the_product_and_the_producer_links() {
        let ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));

        assert_eq!(
            ticket.decide(&links(None, Some(Uuid::now_v7()))),
            StockDecision::AwaitingLinks
        );
        assert_eq!(
            ticket.decide(&links(Some(Uuid::now_v7()), None)),
            StockDecision::AwaitingLinks
        );
        assert_eq!(
            ticket.decide(&StockLinks {
                product_id: Some(Uuid::now_v7()),
                participants: vec![],
            }),
            StockDecision::AwaitingLinks
        );
    }

    #[test]
    fn an_inbound_ticket_requests_an_entry_for_the_producer() {
        let ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));
        let (product_id, producer) = (Uuid::now_v7(), Uuid::now_v7());
        let mut links = links(Some(product_id), Some(producer));
        links.participants.push(ParticipantLink {
            partner_type: PartnerType::Customer,
            partner_id: Some(Uuid::now_v7()),
            own_stock: false,
        });

        assert_eq!(
            ticket.decide(&links),
            StockDecision::Requested(StockRequest {
                kind: TicketStockKind::Entry,
                product_id,
                owner_id: Some(producer),
                counterparty_id: None,
                harvest_id: None,
                quantity_grams: 33_000_000,
                occurred_at: at(18, 5),
            })
        );
    }

    #[test]
    fn an_outbound_ticket_of_the_own_stock_requests_an_exit_to_the_customer() {
        let mut fields = fields(Uuid::now_v7(), Uuid::now_v7());
        fields.direction = Direction::Outbound;
        let ticket = ticket(fields);
        let customer = Uuid::now_v7();
        let links = StockLinks {
            product_id: Some(Uuid::now_v7()),
            participants: vec![
                ParticipantLink {
                    partner_type: PartnerType::Producer,
                    partner_id: None,
                    own_stock: true,
                },
                ParticipantLink {
                    partner_type: PartnerType::Customer,
                    partner_id: Some(customer),
                    own_stock: false,
                },
            ],
        };

        let StockDecision::Requested(request) = ticket.decide(&links) else {
            panic!("not requested");
        };
        assert_eq!(request.kind, TicketStockKind::Exit);
        assert_eq!(request.owner_id, None);
        assert_eq!(request.counterparty_id, Some(customer));
        assert_eq!(links.partner_ids(), vec![customer]);
    }

    #[test]
    fn the_job_requests_only_awaiting_tickets_whose_links_are_complete() {
        let mut ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));
        let complete = links(Some(Uuid::now_v7()), Some(Uuid::now_v7()));

        assert_eq!(ticket.request_stock(&links(None, None)), None);
        assert_eq!(ticket.stock().status, StockStatus::AwaitingLinks);
        assert!(ticket.request_stock(&complete).is_some());
        assert_eq!(ticket.stock().status, StockStatus::Requested);
        assert_eq!(ticket.request_stock(&complete), None);
    }

    #[test]
    fn inventory_answers_change_only_the_status_that_waits_for_them() {
        let mut ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));
        let movement = Uuid::now_v7();
        ticket.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));

        assert_eq!(ticket.apply(StockResult::Reversed(movement)), None);
        assert_eq!(
            ticket.apply(StockResult::Posted(movement)),
            Some(StockStatus::Requested)
        );
        assert_eq!(ticket.stock().movement_id, Some(movement));
        assert_eq!(ticket.apply(StockResult::Rejected("x".into())), None);

        assert_eq!(ticket.revert().unwrap(), movement);
        assert_eq!(ticket.stock().status, StockStatus::ReversalRequested);
        assert_eq!(
            ticket.apply(StockResult::ReversalRejected("insufficient_stock".into())),
            Some(StockStatus::ReversalRequested)
        );
        assert_eq!(ticket.stock().status, StockStatus::Posted);
        assert_eq!(
            ticket.stock().rejection.as_deref(),
            Some("insufficient_stock")
        );

        ticket.revert().unwrap();
        assert_eq!(ticket.stock().rejection, None);
        assert_eq!(
            ticket.apply(StockResult::Reversed(Uuid::now_v7())),
            Some(StockStatus::ReversalRequested)
        );
        assert_eq!(ticket.stock().status, StockStatus::Reverted);
        assert_eq!(ticket.stock().movement_id, None);
    }

    #[test]
    fn repost_takes_only_rejected_or_reverted_tickets_and_sets_the_harvest() {
        let mut ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));
        let complete = links(Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let harvest = Uuid::now_v7();

        assert!(matches!(
            ticket.repost(None, &complete),
            Err(DomainError::Rule {
                code: "ticket_not_repostable",
                ..
            })
        ));
        ticket.enter_stock(&complete);
        ticket.apply(StockResult::Rejected("harvest_not_found".into()));

        let StockDecision::Requested(request) = ticket.repost(Some(harvest), &complete).unwrap()
        else {
            panic!("not requested");
        };
        assert_eq!(request.harvest_id, Some(harvest));
        assert_eq!(ticket.stock().status, StockStatus::Requested);
        assert_eq!(ticket.stock().rejection, None);
        assert_eq!(ticket.stock().harvest_id, Some(harvest));
    }

    #[test]
    fn revert_takes_only_posted_tickets_and_remove_refuses_tickets_in_the_stock() {
        let mut ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));

        assert!(matches!(
            ticket.revert(),
            Err(DomainError::Rule {
                code: "ticket_not_posted",
                ..
            })
        ));
        ticket.enter_stock(&links(Some(Uuid::now_v7()), Some(Uuid::now_v7())));
        assert!(matches!(
            ticket.remove(),
            Err(DomainError::Rule {
                code: "ticket_in_stock",
                ..
            })
        ));
        ticket.apply(StockResult::Rejected("insufficient_stock".into()));
        ticket.remove().unwrap();
        assert!(ticket.deleted_at().is_some());
    }
}
