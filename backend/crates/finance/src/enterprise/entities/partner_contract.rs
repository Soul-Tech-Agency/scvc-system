use chrono::{DateTime, Datelike, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::text::NOTES;

pub const LABEL: &str = "Contrato de sócio";

pub const SELF_SALE: &str = "O comprador não pode ser o próprio vendedor.";
pub const CLOSED: &str = "O contrato está encerrado.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub at: DateTime<Utc>,
    pub by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContract {
    id: Uuid,
    company_id: Uuid,
    number: ContractNumber,
    seller_id: Uuid,
    buyer_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed: Option<Stamp>,
    removed: Option<Stamp>,
    version: i64,
    created: Stamp,
}

pub struct PartnerContractTerms<'a> {
    pub seller_id: Uuid,
    pub buyer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<&'a str>,
}

pub struct PartnerContractRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub number: String,
    pub seller_id: Uuid,
    pub buyer_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub delivery_from: NaiveDate,
    pub delivery_until: NaiveDate,
    pub notes: Option<String>,
    pub closed: Option<Stamp>,
    pub removed: Option<Stamp>,
    pub version: i64,
    pub created: Stamp,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
    }
    Ok(())
}

fn check_price(price_per_sack: i64) -> Result<(), DomainError> {
    if price_per_sack < 0 {
        return Err(invalid(
            "price_per_sack",
            "O preço por saca não pode ser negativo.",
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

fn check_parties(seller_id: Uuid, buyer_id: Uuid) -> Result<(), DomainError> {
    if seller_id == buyer_id {
        return Err(invalid("buyer_id", SELF_SALE));
    }
    Ok(())
}

pub fn closed_rule() -> DomainError {
    DomainError::Rule {
        code: "partner_contract_closed",
        message: CLOSED.to_string(),
    }
}

impl PartnerContract {
    pub fn new(
        company_id: Uuid,
        created_by: Uuid,
        number: ContractNumber,
        terms: PartnerContractTerms<'_>,
    ) -> Result<Self, DomainError> {
        check_parties(terms.seller_id, terms.buyer_id)?;
        check_quantity(terms.quantity)?;
        check_price(terms.price_per_sack)?;
        check_delivery(terms.delivery_from, terms.delivery_until)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            number,
            seller_id: terms.seller_id,
            buyer_id: terms.buyer_id,
            product_id: terms.product_id,
            harvest_id: terms.harvest_id,
            quantity: terms.quantity,
            price_per_sack: terms.price_per_sack,
            delivery_from: terms.delivery_from,
            delivery_until: terms.delivery_until,
            notes: NOTES.optional(terms.notes)?,
            closed: None,
            removed: None,
            version: 0,
            created: Stamp {
                at: Utc::now(),
                by: created_by,
            },
        })
    }

    pub fn restore(record: PartnerContractRecord) -> Result<Self, DomainError> {
        check_parties(record.seller_id, record.buyer_id)?;
        check_quantity(record.quantity)?;
        check_price(record.price_per_sack)?;
        check_delivery(record.delivery_from, record.delivery_until)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            number: ContractNumber::new(&record.number)?,
            seller_id: record.seller_id,
            buyer_id: record.buyer_id,
            product_id: record.product_id,
            harvest_id: record.harvest_id,
            quantity: record.quantity,
            price_per_sack: record.price_per_sack,
            delivery_from: record.delivery_from,
            delivery_until: record.delivery_until,
            notes: NOTES.stored(record.notes.as_deref())?,
            closed: record.closed,
            removed: record.removed,
            version: record.version,
            created: record.created,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn number(&self) -> &ContractNumber {
        &self.number
    }

    pub fn seller_id(&self) -> Uuid {
        self.seller_id
    }

    pub fn buyer_id(&self) -> Uuid {
        self.buyer_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn harvest_id(&self) -> Uuid {
        self.harvest_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn price_per_sack(&self) -> i64 {
        self.price_per_sack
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

    pub fn closed(&self) -> Option<Stamp> {
        self.closed
    }

    pub fn removed(&self) -> Option<Stamp> {
        self.removed
    }

    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    pub fn is_removed(&self) -> bool {
        self.removed.is_some()
    }

    pub fn status(&self) -> &'static str {
        if self.is_open() { "open" } else { "closed" }
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created(&self) -> Stamp {
        self.created
    }

    pub fn registered_year(&self) -> i32 {
        date_of(self.created.at).year()
    }

    pub fn subject_ids(&self) -> Vec<Uuid> {
        vec![self.seller_id, self.buyer_id]
    }

    pub fn set_number(&mut self, number: ContractNumber) {
        self.number = number;
    }

    fn check_open(&self) -> Result<(), DomainError> {
        if self.is_open() {
            Ok(())
        } else {
            Err(closed_rule())
        }
    }

    pub fn set_buyer(&mut self, buyer_id: Uuid) -> Result<(), DomainError> {
        if buyer_id == self.buyer_id {
            return Ok(());
        }
        self.check_open()?;
        check_parties(self.seller_id, buyer_id)?;
        self.buyer_id = buyer_id;
        Ok(())
    }

    pub fn set_quantity(&mut self, quantity: i64) -> Result<(), DomainError> {
        if quantity == self.quantity {
            return Ok(());
        }
        self.check_open()?;
        check_quantity(quantity)?;
        self.quantity = quantity;
        Ok(())
    }

    pub fn set_price(&mut self, price_per_sack: i64) -> Result<(), DomainError> {
        if price_per_sack == self.price_per_sack {
            return Ok(());
        }
        self.check_open()?;
        check_price(price_per_sack)?;
        self.price_per_sack = price_per_sack;
        Ok(())
    }

    pub fn set_delivery(&mut self, from: NaiveDate, until: NaiveDate) -> Result<(), DomainError> {
        if (from, until) == (self.delivery_from, self.delivery_until) {
            return Ok(());
        }
        self.check_open()?;
        check_delivery(from, until)?;
        self.delivery_from = from;
        self.delivery_until = until;
        Ok(())
    }

    pub fn set_notes(&mut self, notes: Option<&str>) -> Result<(), DomainError> {
        let notes = NOTES.optional(notes)?;
        if notes == self.notes {
            return Ok(());
        }
        self.check_open()?;
        self.notes = notes;
        Ok(())
    }

    pub fn close(&mut self, by: Uuid) {
        if self.closed.is_none() {
            self.closed = Some(Stamp { at: Utc::now(), by });
        }
    }

    pub fn reopen(&mut self) {
        self.closed = None;
    }

    pub fn remove(&mut self, by: Uuid) {
        if self.removed.is_none() {
            self.removed = Some(Stamp { at: Utc::now(), by });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn number() -> ContractNumber {
        ContractNumber::new("001/2026").unwrap()
    }

    fn terms<'a>(seller_id: Uuid, buyer_id: Uuid) -> PartnerContractTerms<'a> {
        PartnerContractTerms {
            seller_id,
            buyer_id,
            product_id: Uuid::now_v7(),
            harvest_id: Uuid::now_v7(),
            quantity: 60_000_000,
            price_per_sack: 13_000,
            delivery_from: date("2026-03-01"),
            delivery_until: date("2026-05-31"),
            notes: Some("  Retirada na balança  "),
        }
    }

    fn contract() -> PartnerContract {
        PartnerContract::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            number(),
            terms(Uuid::now_v7(), Uuid::now_v7()),
        )
        .unwrap()
    }

    fn field_of(result: Result<impl std::fmt::Debug, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_new_contract_is_open_with_trimmed_notes_and_version_zero() {
        let contract = contract();

        assert!(contract.is_open());
        assert!(!contract.is_removed());
        assert_eq!(contract.status(), "open");
        assert_eq!(contract.notes(), Some("Retirada na balança"));
        assert_eq!(contract.version(), 0);
    }

    #[test]
    fn the_buyer_cannot_be_the_seller() {
        let seller = Uuid::now_v7();

        assert_eq!(
            field_of(PartnerContract::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                number(),
                terms(seller, seller)
            )),
            ("buyer_id", SELF_SALE.to_string())
        );
        let mut contract = contract();
        let seller = contract.seller_id();
        assert_eq!(field_of(contract.set_buyer(seller)).0, "buyer_id");
    }

    #[test]
    fn quantity_above_zero_price_zero_or_more_and_a_period_in_order() {
        let mut zero = terms(Uuid::now_v7(), Uuid::now_v7());
        zero.quantity = 0;
        let mut negative = terms(Uuid::now_v7(), Uuid::now_v7());
        negative.price_per_sack = -1;
        let mut free = terms(Uuid::now_v7(), Uuid::now_v7());
        free.price_per_sack = 0;
        let mut reversed = terms(Uuid::now_v7(), Uuid::now_v7());
        reversed.delivery_until = date("2026-02-28");
        let company = Uuid::now_v7();
        let by = Uuid::now_v7();

        assert_eq!(
            field_of(PartnerContract::new(company, by, number(), zero)).0,
            "quantity"
        );
        assert_eq!(
            field_of(PartnerContract::new(company, by, number(), negative)).0,
            "price_per_sack"
        );
        assert!(PartnerContract::new(company, by, number(), free).is_ok());
        assert_eq!(
            field_of(PartnerContract::new(company, by, number(), reversed)).0,
            "delivery_until"
        );
    }

    #[test]
    fn a_closed_contract_refuses_term_changes_but_takes_a_new_number_and_reopens() {
        let mut contract = contract();
        let by = Uuid::now_v7();
        contract.close(by);
        let closed_at = contract.closed().unwrap().at;
        contract.close(Uuid::now_v7());

        assert_eq!(contract.closed().unwrap().by, by);
        assert_eq!(contract.closed().unwrap().at, closed_at);
        assert_eq!(contract.status(), "closed");
        for refused in [
            contract.clone().set_quantity(1),
            contract.clone().set_price(1),
            contract.clone().set_buyer(Uuid::now_v7()),
            contract.clone().set_notes(Some("outra")),
            contract
                .clone()
                .set_delivery(date("2026-01-01"), date("2026-01-02")),
        ] {
            assert!(matches!(
                refused,
                Err(DomainError::Rule {
                    code: "partner_contract_closed",
                    ..
                })
            ));
        }
        let unchanged = contract.quantity();
        assert!(contract.set_quantity(unchanged).is_ok());
        contract.set_number(ContractNumber::new("CT-9").unwrap());
        assert_eq!(contract.number().as_str(), "CT-9");
        contract.reopen();
        assert!(contract.is_open());
        assert!(contract.set_quantity(1).is_ok());
    }

    #[test]
    fn removal_is_stamped_once() {
        let mut contract = contract();
        let by = Uuid::now_v7();
        contract.remove(by);
        contract.remove(Uuid::now_v7());

        assert_eq!(contract.removed().unwrap().by, by);
    }

    #[test]
    fn restore_rejects_a_stored_row_that_breaks_an_invariant() {
        let contract = contract();
        let record = |seller_id: Uuid| PartnerContractRecord {
            id: contract.id(),
            company_id: contract.company_id(),
            number: "001/2026".to_string(),
            seller_id,
            buyer_id: contract.buyer_id(),
            product_id: contract.product_id(),
            harvest_id: contract.harvest_id(),
            quantity: contract.quantity(),
            price_per_sack: contract.price_per_sack(),
            delivery_from: contract.delivery_from(),
            delivery_until: contract.delivery_until(),
            notes: None,
            closed: None,
            removed: None,
            version: 3,
            created: contract.created(),
        };

        let restored = PartnerContract::restore(record(contract.seller_id())).unwrap();
        assert_eq!(restored.version(), 3);
        assert_eq!(restored.number().as_str(), "001/2026");
        assert!(PartnerContract::restore(record(contract.buyer_id())).is_err());
    }

    #[test]
    fn restores_long_notes_it_would_not_write() {
        let saved = contract();
        let long = "é".repeat(10_000);

        let mut restored = PartnerContract::restore(PartnerContractRecord {
            id: saved.id,
            company_id: saved.company_id,
            number: "001/2026".to_string(),
            seller_id: saved.seller_id,
            buyer_id: saved.buyer_id,
            product_id: saved.product_id,
            harvest_id: saved.harvest_id,
            quantity: saved.quantity,
            price_per_sack: saved.price_per_sack,
            delivery_from: saved.delivery_from,
            delivery_until: saved.delivery_until,
            notes: Some(long.clone()),
            closed: saved.closed,
            removed: saved.removed,
            version: saved.version,
            created: saved.created,
        })
        .unwrap();

        assert_eq!(restored.notes(), Some(long.as_str()));
        assert!(restored.set_notes(Some(&"a".repeat(10_001))).is_err());
    }
}
