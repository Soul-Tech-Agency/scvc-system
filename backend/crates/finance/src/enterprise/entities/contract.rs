use std::cmp::Ordering;

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::offset::barter_quantity;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::money::{GRAMS_PER_SACK, round_div};
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::text::NOTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaymentTerms {
    modality: PaymentModality,
    term_days: Option<i32>,
    due_on: Option<NaiveDate>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl PaymentTerms {
    pub fn new(
        modality: PaymentModality,
        term_days: Option<i32>,
        due_on: Option<NaiveDate>,
        pricing: Pricing,
    ) -> Result<Self, DomainError> {
        if term_days.is_some_and(|days| days < 0) {
            return Err(invalid(
                "payment_term_days",
                "Os dias de prazo não podem ser negativos.",
            ));
        }
        match modality {
            PaymentModality::Term => {
                if term_days.is_some() == due_on.is_some() {
                    return Err(invalid(
                        "payment_term_days",
                        "Informe os dias de prazo ou a data de vencimento, um dos dois.",
                    ));
                }
                Ok(Self {
                    modality,
                    term_days,
                    due_on,
                })
            }
            PaymentModality::OnFixation => {
                if !pricing.is_to_be_fixed() {
                    return Err(invalid(
                        "payment_modality",
                        "O pagamento por fixação só vale para contratos a fixar.",
                    ));
                }
                if due_on.is_some() {
                    return Err(invalid(
                        "payment_due_on",
                        "A data de vencimento só vale para pagamento a prazo.",
                    ));
                }
                Ok(Self {
                    modality,
                    term_days: Some(term_days.unwrap_or(0)),
                    due_on: None,
                })
            }
            PaymentModality::OnDelivery => {
                if term_days.is_some() {
                    return Err(invalid(
                        "payment_term_days",
                        "O pagamento sobre rodas não tem dias de prazo.",
                    ));
                }
                if due_on.is_some() {
                    return Err(invalid(
                        "payment_due_on",
                        "A data de vencimento só vale para pagamento a prazo.",
                    ));
                }
                Ok(Self {
                    modality,
                    term_days: None,
                    due_on: None,
                })
            }
        }
    }

    pub fn modality(&self) -> PaymentModality {
        self.modality
    }

    pub fn term_days(&self) -> Option<i32> {
        self.term_days
    }

    pub fn due_on(&self) -> Option<NaiveDate> {
        self.due_on
    }

    pub fn due_date(&self, date: NaiveDate) -> NaiveDate {
        let after_days = || {
            let days = u64::try_from(self.term_days.unwrap_or(0)).unwrap_or(0);
            date.checked_add_days(Days::new(days)).unwrap_or(date)
        };
        match self.modality {
            PaymentModality::Term => match self.due_on {
                Some(due_on) => due_on.max(date),
                None => after_days(),
            },
            PaymentModality::OnFixation => after_days(),
            PaymentModality::OnDelivery => date,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contract {
    id: Uuid,
    company_id: Uuid,
    kind: ContractKind,
    number: Option<ContractNumber>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    /// Grams. `None` is a contract by value (#149).
    quantity: Option<i64>,
    /// Cents, only without a quantity.
    agreed_value: Option<i64>,
    pricing: Pricing,
    premium: Option<i64>,
    payment: PaymentTerms,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    shortfall: Option<ContractShortfall>,
    barter_purchase_ids: Vec<Uuid>,
    additional_buyer_ids: Vec<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct ContractTerms<'a> {
    pub kind: ContractKind,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: Option<i64>,
    pub agreed_value: Option<i64>,
    pub pricing: Pricing,
    pub premium: Option<i64>,
    pub payment_modality: PaymentModality,
    pub payment_term_days: Option<i32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<&'a str>,
}

pub struct ContractRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: ContractKind,
    pub number: Option<String>,
    pub partner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: Option<i64>,
    pub agreed_value: Option<i64>,
    pub pricing: Pricing,
    pub premium: Option<i64>,
    pub payment_modality: PaymentModality,
    pub payment_term_days: Option<i32>,
    pub payment_due_on: Option<NaiveDate>,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub closed_at: Option<DateTime<Utc>>,
    pub shortfall: Option<ContractShortfall>,
    pub barter_purchase_ids: Vec<Uuid>,
    pub additional_buyer_ids: Vec<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
    }
    Ok(())
}

pub fn quantity_or_value() -> DomainError {
    invalid(
        "agreed_value",
        "O contrato tem uma quantidade ou um valor, maior que zero.",
    )
}

/// Exactly one of the two, above 0.
fn check_agreed(quantity: Option<i64>, agreed_value: Option<i64>) -> Result<(), DomainError> {
    match (quantity, agreed_value) {
        (Some(quantity), None) => check_quantity(quantity),
        (None, Some(value)) if value > 0 => Ok(()),
        _ => Err(quantity_or_value()),
    }
}

fn check_shortfall(
    kind: ContractKind,
    closed_at: Option<DateTime<Utc>>,
    shortfall: Option<ContractShortfall>,
) -> Result<(), DomainError> {
    let Some(shortfall) = shortfall else {
        return Ok(());
    };
    let company_owes_a_purchase =
        kind == ContractKind::Purchase && shortfall.owed_by == ShortfallDebtor::Company;
    if closed_at.is_none() || company_owes_a_purchase || !shortfall.is_consistent() {
        return Err(invalid("shortfall", "A diferença do contrato é inválida."));
    }
    Ok(())
}

fn check_board_price(
    kind: ContractKind,
    pricing: Pricing,
    agreed_value: Option<i64>,
) -> Result<(), DomainError> {
    if pricing == Pricing::BoardPrice && (kind != ContractKind::Sale || agreed_value.is_none()) {
        return Err(invalid("pricing", "Forma de preço inválida."));
    }
    Ok(())
}

/// A sale contract by value takes no fixações, so it is never `ToBeFixed`.
fn check_mode(
    kind: ContractKind,
    pricing: Pricing,
    agreed_value: Option<i64>,
) -> Result<(), DomainError> {
    check_board_price(kind, pricing, agreed_value)?;
    if kind == ContractKind::Sale && agreed_value.is_some() && pricing.is_to_be_fixed() {
        return Err(invalid(
            "pricing",
            "Um contrato de venda por valor usa a lousa do dia ou um preço fixo.",
        ));
    }
    Ok(())
}

fn check_premium(
    kind: ContractKind,
    pricing: Pricing,
    premium: Option<i64>,
) -> Result<Option<i64>, DomainError> {
    let takes_premium = match kind {
        ContractKind::Purchase => pricing.is_to_be_fixed(),
        ContractKind::Sale => pricing == Pricing::BoardPrice,
    };
    if takes_premium {
        let premium = premium.unwrap_or(0);
        if premium < 0 {
            return Err(invalid("premium", "O adicional não pode ser negativo."));
        }
        return Ok(Some(premium));
    }
    if premium.is_some() {
        return Err(invalid(
            "premium",
            "Só um contrato de compra a fixar ou de venda na lousa do dia tem adicional.",
        ));
    }
    Ok(None)
}

const MAX_BARTER_PURCHASES: usize = 50;

fn check_barter(
    kind: ContractKind,
    pricing: Pricing,
    agreed_value: Option<i64>,
    barter_purchase_ids: &[Uuid],
) -> Result<(), DomainError> {
    if barter_purchase_ids.is_empty() {
        return Ok(());
    }
    if barter_purchase_ids.len() > MAX_BARTER_PURCHASES {
        return Err(invalid(
            "barter",
            "A troca aceita no máximo 50 compras de insumo.",
        ));
    }
    if kind != ContractKind::Sale {
        return Err(invalid("barter", "A troca só vale para contrato de venda."));
    }
    if agreed_value.is_some() {
        return Err(barter_by_value());
    }
    if pricing.price_per_sack().is_none() {
        return Err(invalid(
            "pricing",
            "A troca precisa de preço fixo no contrato.",
        ));
    }
    Ok(())
}

pub const MAX_ADDITIONAL_BUYERS: usize = 9;

const BUYERS_FIELD: &str = "additional_buyer_ids";

fn barter_several_buyers() -> DomainError {
    DomainError::Rule {
        code: "barter_several_buyers",
        message: "A troca ainda não aceita mais de um comprador.".to_string(),
    }
}

fn barter_by_value() -> DomainError {
    invalid("barter", "A troca precisa de contrato por quantidade.")
}

/// Several buyers need a price typed in the contract.
fn buyers_without_price(field: &'static str, pricing: Pricing) -> DomainError {
    let message = if pricing == Pricing::BoardPrice {
        "Contrato na lousa do dia ainda não aceita mais de um comprador."
    } else {
        "Contrato a fixar ainda não aceita mais de um comprador."
    };
    invalid(field, message)
}

fn check_buyers(
    kind: ContractKind,
    pricing: Pricing,
    partner_id: Uuid,
    ids: &[Uuid],
) -> Result<(), DomainError> {
    if ids.is_empty() {
        return Ok(());
    }
    if kind != ContractKind::Sale {
        return Err(invalid(
            BUYERS_FIELD,
            "Só o contrato de venda aceita mais de um comprador.",
        ));
    }
    if pricing.price_per_sack().is_none() {
        return Err(buyers_without_price(BUYERS_FIELD, pricing));
    }
    if ids.len() > MAX_ADDITIONAL_BUYERS {
        return Err(invalid(
            BUYERS_FIELD,
            "O contrato aceita no máximo 9 compradores além do principal.",
        ));
    }
    if ids.contains(&partner_id) {
        return Err(invalid(
            BUYERS_FIELD,
            "O comprador principal já está no contrato.",
        ));
    }
    let mut sorted = ids.to_vec();
    sorted.sort();
    sorted.dedup();
    if sorted.len() != ids.len() {
        return Err(invalid(
            BUYERS_FIELD,
            "Um comprador aparece mais de uma vez.",
        ));
    }
    Ok(())
}

fn check_delivery(from: NaiveDate, until: NaiveDate) -> Result<(), DomainError> {
    if until < from {
        return Err(invalid(
            "delivery_until",
            "O fim da entrega não pode ser antes do início.",
        ));
    }
    Ok(())
}

impl Contract {
    pub fn new(company_id: Uuid, terms: ContractTerms<'_>) -> Result<Self, DomainError> {
        check_agreed(terms.quantity, terms.agreed_value)?;
        check_mode(terms.kind, terms.pricing, terms.agreed_value)?;
        let premium = check_premium(terms.kind, terms.pricing, terms.premium)?;
        let payment = PaymentTerms::new(
            terms.payment_modality,
            terms.payment_term_days,
            terms.payment_due_on,
            terms.pricing,
        )?;
        check_delivery(terms.delivery_from, terms.delivery_until)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            kind: terms.kind,
            number: None,
            partner_id: terms.partner_id,
            product_id: terms.product_id,
            harvest_id: terms.harvest_id,
            quantity: terms.quantity,
            agreed_value: terms.agreed_value,
            pricing: terms.pricing,
            premium,
            payment,
            delivery_from: terms.delivery_from,
            delivery_until: terms.delivery_until,
            notes: NOTES.optional(terms.notes)?,
            closed_at: None,
            shortfall: None,
            barter_purchase_ids: Vec::new(),
            additional_buyer_ids: Vec::new(),
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ContractRecord) -> Result<Self, DomainError> {
        check_agreed(record.quantity, record.agreed_value)?;
        check_board_price(record.kind, record.pricing, record.agreed_value)?;
        check_shortfall(record.kind, record.closed_at, record.shortfall)?;
        let premium = check_premium(record.kind, record.pricing, record.premium)?;
        let payment = PaymentTerms::new(
            record.payment_modality,
            record.payment_term_days,
            record.payment_due_on,
            record.pricing,
        )?;
        check_delivery(record.delivery_from, record.delivery_until)?;
        check_barter(
            record.kind,
            record.pricing,
            record.agreed_value,
            &record.barter_purchase_ids,
        )?;
        check_buyers(
            record.kind,
            record.pricing,
            record.partner_id,
            &record.additional_buyer_ids,
        )?;
        if !record.barter_purchase_ids.is_empty() && !record.additional_buyer_ids.is_empty() {
            return Err(barter_several_buyers());
        }
        let mut additional_buyer_ids = record.additional_buyer_ids;
        additional_buyer_ids.sort();
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            kind: record.kind,
            number: record
                .number
                .as_deref()
                .map(ContractNumber::new)
                .transpose()?,
            partner_id: record.partner_id,
            product_id: record.product_id,
            harvest_id: record.harvest_id,
            quantity: record.quantity,
            agreed_value: record.agreed_value,
            pricing: record.pricing,
            premium,
            payment,
            delivery_from: record.delivery_from,
            delivery_until: record.delivery_until,
            notes: NOTES.stored(record.notes.as_deref())?,
            closed_at: record.closed_at,
            shortfall: record.shortfall,
            barter_purchase_ids: record.barter_purchase_ids,
            additional_buyer_ids,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn kind(&self) -> ContractKind {
        self.kind
    }

    pub fn number(&self) -> Option<&ContractNumber> {
        self.number.as_ref()
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn harvest_id(&self) -> Uuid {
        self.harvest_id
    }

    pub fn quantity(&self) -> Option<i64> {
        self.quantity
    }

    /// What was agreed, in cents, on a contract by value.
    pub fn agreed_value(&self) -> Option<i64> {
        self.agreed_value
    }

    /// What is left to deliver, in grams.
    pub fn missing(&self, delivered: i64) -> Option<i64> {
        self.quantity.map(|quantity| (quantity - delivered).max(0))
    }

    /// What is left to deliver of a contract by value, in cents.
    pub fn missing_value(&self, delivered_value: i64) -> Option<i64> {
        self.agreed_value
            .map(|agreed_value| (agreed_value - delivered_value).max(0))
    }

    /// The grams a charge at the closing counts (#148): what is missing or, by value, what the
    /// value left buys at the fixed price. `None` when nothing is missing, and by value at the
    /// lousa of the day.
    pub fn chargeable(&self, delivered: i64, delivered_value: i64) -> Option<i64> {
        let Some(value) = self.missing_value(delivered_value) else {
            return self.missing(delivered).filter(|grams| *grams > 0);
        };
        let price = self.pricing.price_per_sack().filter(|_| value > 0)?;
        let grams = round_div(i128::from(value) * GRAMS_PER_SACK, i128::from(price));
        i64::try_from(grams.max(1)).ok()
    }

    /// What was delivered against what was agreed: grams or, by value, cents.
    pub fn progress(&self, delivered: i64, delivered_value: i64) -> Ordering {
        match (self.quantity, self.agreed_value) {
            (_, Some(agreed_value)) => delivered_value.cmp(&agreed_value),
            (Some(quantity), None) => delivered.cmp(&quantity),
            (None, None) => Ordering::Less,
        }
    }

    #[cfg(test)]
    pub fn by_value(mut self, agreed_value: i64) -> Self {
        self.quantity = None;
        self.agreed_value = Some(agreed_value);
        self
    }

    #[cfg(test)]
    pub fn at_board_price(mut self, premium: i64) -> Self {
        self.pricing = Pricing::BoardPrice;
        self.premium = Some(premium);
        self
    }

    pub fn pricing(&self) -> Pricing {
        self.pricing
    }

    pub fn premium(&self) -> Option<i64> {
        self.premium
    }

    pub fn payment(&self) -> PaymentTerms {
        self.payment
    }

    pub fn delivery_from(&self) -> NaiveDate {
        self.delivery_from
    }

    pub fn delivery_until(&self) -> NaiveDate {
        self.delivery_until
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn closed_at(&self) -> Option<DateTime<Utc>> {
        self.closed_at
    }

    /// What was charged when it was closed short.
    pub fn shortfall(&self) -> Option<ContractShortfall> {
        self.shortfall
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn registered_year(&self) -> i32 {
        date_of(self.created_at).year()
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.closed_at.is_none() && self.deleted_at.is_none()
    }

    pub fn check_open(&self) -> Result<(), DomainError> {
        if self.is_open() {
            return Ok(());
        }
        Err(DomainError::Rule {
            code: "contract_closed",
            message: "O contrato está encerrado e não recebe novas entregas, fixações ou ligações."
                .to_string(),
        })
    }

    pub fn due_date(&self, date: NaiveDate) -> NaiveDate {
        self.payment.due_date(date)
    }

    pub fn set_number(&mut self, number: ContractNumber) {
        self.number = Some(number);
    }

    pub fn set_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        self.notes = NOTES.optional(notes)?;
        Ok(())
    }

    pub fn set_delivery(&mut self, from: NaiveDate, until: NaiveDate) -> Result<(), DomainError> {
        check_delivery(from, until)?;
        self.delivery_from = from;
        self.delivery_until = until;
        Ok(())
    }

    pub fn set_quantity(&mut self, quantity: i64) -> Result<(), DomainError> {
        check_quantity(quantity)?;
        self.quantity = Some(quantity);
        self.agreed_value = None;
        Ok(())
    }

    /// Makes it a contract by value, without a quantity.
    pub fn set_agreed_value(&mut self, agreed_value: i64) -> Result<(), DomainError> {
        check_agreed(None, Some(agreed_value))?;
        if !self.barter_purchase_ids.is_empty() {
            return Err(barter_by_value());
        }
        self.quantity = None;
        self.agreed_value = Some(agreed_value);
        Ok(())
    }

    pub fn set_terms(
        &mut self,
        pricing: Pricing,
        premium: Option<i64>,
        modality: PaymentModality,
        term_days: Option<i32>,
        due_on: Option<NaiveDate>,
    ) -> Result<(), DomainError> {
        check_mode(self.kind, pricing, self.agreed_value)?;
        let premium = check_premium(self.kind, pricing, premium)?;
        let payment = PaymentTerms::new(modality, term_days, due_on, pricing)?;
        check_barter(
            self.kind,
            pricing,
            self.agreed_value,
            &self.barter_purchase_ids,
        )?;
        if pricing.price_per_sack().is_none() && !self.additional_buyer_ids.is_empty() {
            return Err(buyers_without_price("pricing", pricing));
        }
        self.pricing = pricing;
        self.premium = premium;
        self.payment = payment;
        Ok(())
    }

    pub fn barter_purchase_ids(&self) -> &[Uuid] {
        &self.barter_purchase_ids
    }

    pub fn set_barter(&mut self, mut ids: Vec<Uuid>) -> Result<(), DomainError> {
        ids.sort();
        ids.dedup();
        check_barter(self.kind, self.pricing, self.agreed_value, &ids)?;
        if !ids.is_empty() && !self.additional_buyer_ids.is_empty() {
            return Err(barter_several_buyers());
        }
        self.barter_purchase_ids = ids;
        Ok(())
    }

    pub fn additional_buyer_ids(&self) -> &[Uuid] {
        &self.additional_buyer_ids
    }

    pub fn buyer_ids(&self) -> Vec<Uuid> {
        std::iter::once(self.partner_id)
            .chain(self.additional_buyer_ids.iter().copied())
            .collect()
    }

    pub fn is_buyer(&self, partner_id: Uuid) -> bool {
        self.partner_id == partner_id || self.additional_buyer_ids.contains(&partner_id)
    }

    pub fn set_additional_buyers(&mut self, ids: Vec<Uuid>) -> Result<(), DomainError> {
        check_buyers(self.kind, self.pricing, self.partner_id, &ids)?;
        if !ids.is_empty() && !self.barter_purchase_ids.is_empty() {
            return Err(barter_several_buyers());
        }
        let mut ids = ids;
        ids.sort();
        self.additional_buyer_ids = ids;
        Ok(())
    }

    pub fn barter_quantity(&self, value: i64) -> Result<i64, DomainError> {
        barter_quantity(value, self.pricing.price_per_sack().unwrap_or(0))
    }

    pub fn check_barter_quantity(&self, value: i64) -> Result<(), DomainError> {
        let barter = self.barter_quantity(value)?;
        if self.quantity.is_none_or(|quantity| barter > quantity) {
            return Err(invalid(
                "barter",
                "A troca passa da quantidade do contrato.",
            ));
        }
        Ok(())
    }

    pub fn set_harvest(&mut self, harvest_id: Uuid) {
        self.harvest_id = harvest_id;
    }

    pub fn close(&mut self) {
        if self.closed_at.is_none() {
            self.closed_at = Some(Utc::now());
        }
    }

    /// Closes it with what was charged for the difference (#148).
    pub fn close_short(&mut self, shortfall: ContractShortfall) -> Result<(), DomainError> {
        self.check_open()?;
        let closed_at = Some(Utc::now());
        check_shortfall(self.kind, closed_at, Some(shortfall))?;
        self.closed_at = closed_at;
        self.shortfall = Some(shortfall);
        Ok(())
    }

    /// Opens it again, without what the closing recorded.
    pub fn reopen(&mut self) {
        self.closed_at = None;
        self.shortfall = None;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    /// Open or closed, as it was removed.
    pub fn bring_back(&mut self) {
        self.deleted_at = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn terms(
        kind: ContractKind,
        pricing: Pricing,
        modality: PaymentModality,
        days: Option<i32>,
        due_on: Option<&str>,
    ) -> ContractTerms<'static> {
        ContractTerms {
            kind,
            partner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            quantity: Some(30_000_000),
            agreed_value: None,
            pricing,
            premium: None,
            payment_modality: modality,
            payment_term_days: days,
            payment_due_on: due_on.map(date),
            delivery_from: date("2026-02-01"),
            delivery_until: date("2026-04-30"),
            notes: None,
        }
    }

    fn field_of(result: Result<Contract, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_removed_contract_comes_back_open_or_closed_as_it_was() {
        for closed in [false, true] {
            let mut contract = Contract::new(
                Uuid::now_v7(),
                terms(
                    ContractKind::Sale,
                    Pricing::Fixed(6_500),
                    PaymentModality::OnDelivery,
                    None,
                    None,
                ),
            )
            .unwrap();
            if closed {
                contract.close();
            }
            let before = contract.clone();
            contract.remove();
            assert!(contract.is_removed());

            contract.bring_back();

            assert_eq!(contract, before);
        }
    }

    #[test]
    fn payment_on_fixation_needs_pricing_to_be_fixed() {
        assert_eq!(
            field_of(Contract::new(
                Uuid::now_v7(),
                terms(
                    ContractKind::Purchase,
                    Pricing::Fixed(6_000),
                    PaymentModality::OnFixation,
                    None,
                    None
                )
            )),
            "payment_modality"
        );
        let contract = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
            ),
        )
        .unwrap();
        assert_eq!(contract.payment().term_days(), Some(0));
    }

    #[test]
    fn a_term_contract_has_exactly_one_of_days_and_a_due_date() {
        for (days, due_on) in [(None, None), (Some(30), Some("2026-04-30"))] {
            assert_eq!(
                field_of(Contract::new(
                    Uuid::now_v7(),
                    terms(
                        ContractKind::Sale,
                        Pricing::Fixed(6_500),
                        PaymentModality::Term,
                        days,
                        due_on
                    )
                )),
                "payment_term_days"
            );
        }
    }

    #[test]
    fn on_delivery_takes_no_days_and_no_due_date() {
        assert_eq!(
            field_of(Contract::new(
                Uuid::now_v7(),
                terms(
                    ContractKind::Sale,
                    Pricing::Fixed(6_500),
                    PaymentModality::OnDelivery,
                    Some(1),
                    None
                )
            )),
            "payment_term_days"
        );
        assert_eq!(
            field_of(Contract::new(
                Uuid::now_v7(),
                terms(
                    ContractKind::Sale,
                    Pricing::Fixed(6_500),
                    PaymentModality::OnDelivery,
                    None,
                    Some("2026-04-30")
                )
            )),
            "payment_due_on"
        );
    }

    #[test]
    fn due_dates_follow_the_payment_modality() {
        let delivered_on = date("2026-03-10");
        let on_delivery = PaymentTerms::new(
            PaymentModality::OnDelivery,
            None,
            None,
            Pricing::Fixed(6_000),
        )
        .unwrap();
        let thirty_days =
            PaymentTerms::new(PaymentModality::Term, Some(30), None, Pricing::Fixed(6_000))
                .unwrap();
        let fixed_date = PaymentTerms::new(
            PaymentModality::Term,
            None,
            Some(date("2026-04-30")),
            Pricing::Fixed(6_000),
        )
        .unwrap();

        assert_eq!(on_delivery.due_date(delivered_on), date("2026-03-10"));
        assert_eq!(thirty_days.due_date(delivered_on), date("2026-04-09"));
        assert_eq!(fixed_date.due_date(delivered_on), date("2026-04-30"));
        assert_eq!(fixed_date.due_date(date("2026-05-02")), date("2026-05-02"));
    }

    #[test]
    fn only_a_purchase_contract_to_be_fixed_has_a_premium() {
        let mut purchase = terms(
            ContractKind::Purchase,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        purchase.premium = None;
        assert_eq!(
            Contract::new(Uuid::now_v7(), purchase).unwrap().premium(),
            Some(0)
        );
        let mut negative = terms(
            ContractKind::Purchase,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        negative.premium = Some(-1);
        assert_eq!(field_of(Contract::new(Uuid::now_v7(), negative)), "premium");
        let mut sale = terms(
            ContractKind::Sale,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        sale.premium = Some(100);
        assert_eq!(field_of(Contract::new(Uuid::now_v7(), sale)), "premium");
    }

    #[test]
    fn the_delivery_period_and_the_quantity_are_checked() {
        let mut backwards = terms(
            ContractKind::Sale,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        backwards.delivery_until = date("2026-01-01");
        assert_eq!(
            field_of(Contract::new(Uuid::now_v7(), backwards)),
            "delivery_until"
        );
        let mut empty = terms(
            ContractKind::Sale,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        empty.quantity = Some(0);
        assert_eq!(field_of(Contract::new(Uuid::now_v7(), empty)), "quantity");
    }

    fn registered_at(moment: &str, number: Option<&str>) -> Result<Contract, DomainError> {
        Contract::restore(ContractRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            kind: ContractKind::Sale,
            number: number.map(str::to_string),
            partner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            quantity: Some(30_000_000),
            agreed_value: None,
            pricing: Pricing::Fixed(6_500),
            premium: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-02-01"),
            delivery_until: date("2026-04-30"),
            notes: None,
            closed_at: None,
            shortfall: None,
            barter_purchase_ids: Vec::new(),
            additional_buyer_ids: Vec::new(),
            version: 0,
            created_at: moment.parse().unwrap(),
            deleted_at: None,
        })
    }

    fn record(
        kind: ContractKind,
        quantity: Option<i64>,
        agreed_value: Option<i64>,
        pricing: Pricing,
        premium: Option<i64>,
    ) -> ContractRecord {
        ContractRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            kind,
            number: None,
            partner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            quantity,
            agreed_value,
            pricing,
            premium,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-02-01"),
            delivery_until: date("2026-04-30"),
            notes: None,
            closed_at: None,
            shortfall: None,
            barter_purchase_ids: Vec::new(),
            additional_buyer_ids: Vec::new(),
            version: 0,
            created_at: "2026-03-10T12:00:00Z".parse().unwrap(),
            deleted_at: None,
        }
    }

    #[test]
    fn a_contract_by_value_is_read_and_says_nothing_of_what_is_missing() {
        let read = |quantity, agreed_value| {
            Contract::restore(record(
                ContractKind::Sale,
                quantity,
                agreed_value,
                Pricing::Fixed(6_500),
                None,
            ))
        };

        let by_value = read(None, Some(10_000_000)).unwrap();
        let by_quantity = read(Some(30_000_000), None).unwrap();

        assert_eq!((by_value.quantity(), by_value.missing(1)), (None, None));
        assert_eq!(by_value.agreed_value(), Some(10_000_000));
        assert!(by_value.check_barter_quantity(1).is_err());
        assert_eq!(by_quantity.agreed_value(), None);
        assert_eq!(by_quantity.missing(10_000_000), Some(20_000_000));
        assert_eq!(by_quantity.missing(40_000_000), Some(0));
        assert_eq!(by_quantity.missing_value(1), None);
        assert_eq!(by_quantity.progress(30_000_000, 0), Ordering::Equal);
        assert_eq!(field_of(read(Some(0), None)), "quantity");
        for (quantity, agreed_value) in [
            (None, None),
            (None, Some(0)),
            (Some(30_000_000), Some(10_000_000)),
        ] {
            assert_eq!(field_of(read(quantity, agreed_value)), "agreed_value");
        }
    }

    #[test]
    fn the_chargeable_grams_are_the_missing_ones_or_what_the_value_left_buys() {
        let read = |quantity, agreed_value, pricing, premium| {
            Contract::restore(record(
                ContractKind::Purchase,
                quantity,
                agreed_value,
                pricing,
                premium,
            ))
            .unwrap()
        };
        let by_quantity = read(Some(60_000_000), None, Pricing::Fixed(11_000), None);
        let by_value = read(None, Some(10_000_000), Pricing::Fixed(11_800), None);
        let dear = read(None, Some(10_000_000), Pricing::Fixed(1_000_000_000), None);
        let at_the_lousa = read(None, Some(10_000_000), Pricing::ToBeFixed, Some(0));

        assert_eq!(by_quantity.chargeable(42_000_000, 0), Some(18_000_000));
        assert_eq!(by_quantity.chargeable(60_000_000, 0), None);
        assert_eq!(by_value.chargeable(0, 3_600_000), Some(32_542_373));
        assert_eq!(by_value.chargeable(0, 10_000_000), None);
        assert_eq!(dear.chargeable(0, 9_999_999), Some(1));
        assert_eq!(at_the_lousa.chargeable(0, 0), None);
    }

    #[test]
    fn a_contract_closes_short_once_and_only_with_a_whole_charge() {
        let open = || {
            Contract::restore(record(
                ContractKind::Purchase,
                Some(60_000_000),
                None,
                Pricing::Fixed(11_000),
                None,
            ))
            .unwrap()
        };
        let charge = ContractShortfall {
            owed_by: ShortfallDebtor::Partner,
            quantity: 18_000_000,
            contract_price: Some(11_000),
            board_price: None,
            suggested_amount: None,
            amount: 400_000,
        };
        let mut contract = open();
        contract.close_short(charge).unwrap();
        assert!(contract.closed_at().is_some());
        assert_eq!(contract.shortfall(), Some(charge));
        assert!(contract.close_short(charge).is_err());

        for refused in [
            ContractShortfall {
                amount: 0,
                ..charge
            },
            ContractShortfall {
                owed_by: ShortfallDebtor::Company,
                ..charge
            },
        ] {
            let mut contract = open();
            let result = contract.close_short(refused).map(|()| open());
            assert_eq!(field_of(result), "shortfall");
            assert!(contract.is_open());
        }
    }

    #[test]
    fn the_charge_of_a_closed_contract_is_read_and_a_purchase_is_never_owed_by_the_company() {
        let read = |kind, closed: bool, shortfall| {
            let mut stored = record(kind, Some(60_000_000), None, Pricing::Fixed(11_000), None);
            stored.closed_at = closed.then(Utc::now);
            stored.shortfall = Some(shortfall);
            Contract::restore(stored)
        };
        let charge = ContractShortfall {
            owed_by: ShortfallDebtor::Partner,
            quantity: 18_000_000,
            contract_price: Some(11_000),
            board_price: Some(12_500),
            suggested_amount: Some(450_000),
            amount: 400_000,
        };
        let typed = ContractShortfall {
            owed_by: ShortfallDebtor::Company,
            board_price: None,
            suggested_amount: None,
            ..charge
        };

        let purchase = read(ContractKind::Purchase, true, charge).unwrap();
        let sale = read(ContractKind::Sale, true, typed).unwrap();

        assert_eq!(purchase.shortfall(), Some(charge));
        assert_eq!(sale.shortfall(), Some(typed));
        for (kind, closed, shortfall) in [
            (ContractKind::Purchase, false, charge),
            (ContractKind::Purchase, true, typed),
            (
                ContractKind::Sale,
                true,
                ContractShortfall {
                    amount: 0,
                    ..charge
                },
            ),
            (
                ContractKind::Sale,
                true,
                ContractShortfall {
                    board_price: None,
                    ..charge
                },
            ),
        ] {
            assert_eq!(field_of(read(kind, closed, shortfall)), "shortfall");
        }
    }

    #[test]
    fn only_a_sale_contract_by_value_is_read_at_the_board_price_with_its_premium() {
        let read = |kind, quantity, agreed_value, premium| {
            Contract::restore(record(
                kind,
                quantity,
                agreed_value,
                Pricing::BoardPrice,
                premium,
            ))
        };
        let value = Some(10_000_000);

        let sale = read(ContractKind::Sale, None, value, Some(150)).unwrap();

        assert_eq!(sale.pricing(), Pricing::BoardPrice);
        assert_eq!(sale.premium(), Some(150));
        assert_eq!(
            field_of(read(ContractKind::Sale, None, value, Some(-1))),
            "premium"
        );
        assert_eq!(
            field_of(read(ContractKind::Purchase, None, value, None)),
            "pricing"
        );
        assert_eq!(
            field_of(read(ContractKind::Sale, Some(30_000_000), None, Some(0))),
            "pricing"
        );
    }

    #[test]
    fn no_contract_is_created_or_changed_to_the_board_price() {
        let at = |pricing| {
            Contract::new(
                Uuid::now_v7(),
                terms(
                    ContractKind::Sale,
                    pricing,
                    PaymentModality::OnDelivery,
                    None,
                    None,
                ),
            )
        };
        let mut fixed = at(Pricing::Fixed(6_500)).unwrap();

        assert_eq!(field_of(at(Pricing::BoardPrice)), "pricing");
        assert!(
            fixed
                .set_terms(
                    Pricing::BoardPrice,
                    None,
                    PaymentModality::OnDelivery,
                    None,
                    None
                )
                .is_err()
        );
        assert_eq!(fixed.pricing(), Pricing::Fixed(6_500));
    }

    #[test]
    fn the_registration_year_is_the_year_in_brasilia() {
        let after_midnight = registered_at("2027-01-01T03:30:00Z", None).unwrap();
        let before_midnight = registered_at("2027-01-01T02:30:00Z", None).unwrap();

        assert_eq!(after_midnight.registered_year(), 2027);
        assert_eq!(before_midnight.registered_year(), 2026);
    }

    #[test]
    fn a_new_contract_has_no_number_until_one_is_set() {
        let mut contract = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        assert_eq!(contract.number(), None);

        contract.set_number(ContractNumber::new("CT-7781").unwrap());

        assert_eq!(
            contract.number().map(ContractNumber::as_str),
            Some("CT-7781")
        );
    }

    #[test]
    fn a_stored_contract_keeps_its_number_or_none() {
        let numbered = registered_at("2026-03-10T12:00:00Z", Some("004/2026")).unwrap();
        let legacy = registered_at("2026-03-10T12:00:00Z", None).unwrap();

        assert_eq!(
            numbered.number().map(ContractNumber::as_str),
            Some("004/2026")
        );
        assert_eq!(legacy.number(), None);
        assert!(registered_at("2026-03-10T12:00:00Z", Some("")).is_err());
    }

    #[test]
    fn a_closed_contract_takes_nothing_new() {
        let mut contract = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        assert!(contract.check_open().is_ok());
        contract.close();

        assert!(matches!(
            contract.check_open(),
            Err(DomainError::Rule {
                code: "contract_closed",
                ..
            })
        ));
    }

    #[test]
    fn only_a_fixed_sale_contract_takes_a_barter_part() {
        let ids = vec![Uuid::now_v7()];
        let mut sale = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        sale.set_barter(vec![ids[0], ids[0]]).unwrap();
        assert_eq!(sale.barter_purchase_ids(), ids.as_slice());
        assert_eq!(
            sale.set_terms(
                Pricing::ToBeFixed,
                None,
                PaymentModality::OnDelivery,
                None,
                None
            )
            .map_err(|error| match error {
                DomainError::Invalid { field, .. } => field,
                _ => "other",
            }),
            Err("pricing")
        );

        let mut to_be_fixed = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::ToBeFixed,
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        assert!(matches!(
            to_be_fixed.set_barter(ids.clone()),
            Err(DomainError::Invalid { field: "pricing", message }) if message == "A troca precisa de preço fixo no contrato."
        ));
        assert!(to_be_fixed.set_barter(Vec::new()).is_ok());

        let mut purchase = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Purchase,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        assert!(matches!(
            purchase.set_barter(ids),
            Err(DomainError::Invalid {
                field: "barter",
                ..
            })
        ));
    }

    #[test]
    fn a_barter_takes_at_most_50_input_purchases() {
        let mut sale = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        let ids: Vec<Uuid> = (0..51).map(|_| Uuid::now_v7()).collect();

        assert!(matches!(
            sale.set_barter(ids.clone()),
            Err(DomainError::Invalid { field: "barter", message }) if message == "A troca aceita no máximo 50 compras de insumo."
        ));
        assert!(sale.barter_purchase_ids().is_empty());
        assert!(sale.set_barter(ids[..50].to_vec()).is_ok());
        assert_eq!(sale.barter_purchase_ids().len(), 50);
    }

    #[test]
    fn a_barter_worth_more_sacks_than_the_contract_is_refused() {
        let mut contract = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        contract.set_quantity(90_000_000).unwrap();

        assert!(contract.check_barter_quantity(18_000_000).is_ok());
        assert!(matches!(
            contract.check_barter_quantity(18_012_000),
            Err(DomainError::Invalid { field: "barter", message }) if message == "A troca passa da quantidade do contrato."
        ));
    }

    fn sale(pricing: Pricing) -> Contract {
        Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Sale,
                pricing,
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap()
    }

    fn message_of(result: Result<(), DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            Err(DomainError::Rule { code, message }) => (code, message),
            other => panic!("expected an error, got {other:?}"),
        }
    }

    #[test]
    fn a_fixed_sale_contract_takes_up_to_nine_additional_buyers() {
        let mut contract = sale(Pricing::Fixed(12_000));
        let ids: Vec<Uuid> = (0..10).map(|_| Uuid::now_v7()).collect();

        assert_eq!(
            message_of(contract.set_additional_buyers(ids.clone())),
            (
                "additional_buyer_ids",
                "O contrato aceita no máximo 9 compradores além do principal.".to_string()
            )
        );
        assert!(contract.additional_buyer_ids().is_empty());
        let mut nine = ids[..9].to_vec();
        nine.reverse();
        contract.set_additional_buyers(nine).unwrap();
        let mut sorted = ids[..9].to_vec();
        sorted.sort();
        assert_eq!(contract.additional_buyer_ids(), sorted.as_slice());
        assert!(contract.is_buyer(contract.partner_id()));
        assert!(contract.is_buyer(ids[3]));
        assert!(!contract.is_buyer(ids[9]));
        assert_eq!(contract.buyer_ids()[0], contract.partner_id());
        assert_eq!(contract.buyer_ids().len(), 10);
        contract.set_additional_buyers(Vec::new()).unwrap();
        assert!(contract.additional_buyer_ids().is_empty());
    }

    #[test]
    fn additional_buyers_refuse_the_principal_a_repeated_id_a_purchase_and_to_be_fixed() {
        let mut contract = sale(Pricing::Fixed(12_000));
        let other = Uuid::now_v7();
        assert_eq!(
            message_of(contract.set_additional_buyers(vec![contract.partner_id()])),
            (
                "additional_buyer_ids",
                "O comprador principal já está no contrato.".to_string()
            )
        );
        assert_eq!(
            message_of(contract.set_additional_buyers(vec![other, other])),
            (
                "additional_buyer_ids",
                "Um comprador aparece mais de uma vez.".to_string()
            )
        );
        let mut purchase = Contract::new(
            Uuid::now_v7(),
            terms(
                ContractKind::Purchase,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
        )
        .unwrap();
        assert_eq!(
            message_of(purchase.set_additional_buyers(vec![other])),
            (
                "additional_buyer_ids",
                "Só o contrato de venda aceita mais de um comprador.".to_string()
            )
        );
        assert!(purchase.set_additional_buyers(Vec::new()).is_ok());
        let mut to_be_fixed = sale(Pricing::ToBeFixed);
        assert_eq!(
            message_of(to_be_fixed.set_additional_buyers(vec![other])),
            (
                "additional_buyer_ids",
                "Contrato a fixar ainda não aceita mais de um comprador.".to_string()
            )
        );
    }

    #[test]
    fn a_contract_with_buyers_cannot_become_to_be_fixed() {
        let mut contract = sale(Pricing::Fixed(12_000));
        contract
            .set_additional_buyers(vec![Uuid::now_v7()])
            .unwrap();

        assert_eq!(
            message_of(contract.set_terms(
                Pricing::ToBeFixed,
                None,
                PaymentModality::OnDelivery,
                None,
                None
            )),
            (
                "pricing",
                "Contrato a fixar ainda não aceita mais de um comprador.".to_string()
            )
        );
        assert_eq!(contract.pricing(), Pricing::Fixed(12_000));
    }

    #[test]
    fn barter_and_additional_buyers_refuse_each_other_in_either_order() {
        let mut with_buyers = sale(Pricing::Fixed(12_000));
        with_buyers
            .set_additional_buyers(vec![Uuid::now_v7()])
            .unwrap();
        assert_eq!(
            message_of(with_buyers.set_barter(vec![Uuid::now_v7()])),
            (
                "barter_several_buyers",
                "A troca ainda não aceita mais de um comprador.".to_string()
            )
        );
        assert!(with_buyers.barter_purchase_ids().is_empty());

        let mut with_barter = sale(Pricing::Fixed(12_000));
        with_barter.set_barter(vec![Uuid::now_v7()]).unwrap();
        assert_eq!(
            message_of(with_barter.set_additional_buyers(vec![Uuid::now_v7()])),
            (
                "barter_several_buyers",
                "A troca ainda não aceita mais de um comprador.".to_string()
            )
        );
        assert!(with_barter.additional_buyer_ids().is_empty());
    }
}
