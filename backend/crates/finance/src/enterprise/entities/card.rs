use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::card_number::{
    CARD_NAME_REFUSED, LastDigits, check_no_card_number,
};
use crate::enterprise::value_objects::text::{CARD_BRAND, NAME};

/// A card of the company (ADR 0053 D2). A debit card holds no money: what it pays leaves its bank
/// account. A credit card's name is its own account's, and its bank account is the one that pays
/// the bills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Uuid,
    company_id: Uuid,
    kind: CardKind,
    name: String,
    brand: String,
    last_digits: LastDigits,
    bank_account_id: Uuid,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct CardRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub kind: CardKind,
    pub name: String,
    pub brand: String,
    pub last_digits: String,
    pub bank_account_id: Uuid,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

const BRAND_WITH_DIGITS: &str = "A bandeira não pode ter números.";

fn written_name(text: &str) -> Result<String, DomainError> {
    let name = NAME.required(text)?;
    check_no_card_number(NAME.field, &name, CARD_NAME_REFUSED)?;
    Ok(name)
}

fn written_brand(text: &str) -> Result<String, DomainError> {
    let brand = CARD_BRAND.required(text)?;
    if brand.chars().any(char::is_numeric) {
        return Err(DomainError::Invalid {
            field: CARD_BRAND.field,
            message: BRAND_WITH_DIGITS.to_string(),
        });
    }
    Ok(brand)
}

impl Card {
    pub fn new(
        kind: CardKind,
        company_id: Uuid,
        name: &str,
        brand: &str,
        last_digits: &str,
        bank_account_id: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            kind,
            name: written_name(name)?,
            brand: written_brand(brand)?,
            last_digits: LastDigits::new(last_digits)?,
            bank_account_id,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: CardRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            kind: record.kind,
            name: NAME.required(&record.name)?,
            brand: CARD_BRAND.required(&record.brand)?,
            last_digits: LastDigits::new(&record.last_digits)?,
            bank_account_id: record.bank_account_id,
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

    pub fn kind(&self) -> CardKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn brand(&self) -> &str {
        &self.brand
    }

    pub fn last_digits(&self) -> &str {
        self.last_digits.as_str()
    }

    pub fn bank_account_id(&self) -> Uuid {
        self.bank_account_id
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = written_name(name)?;
        Ok(())
    }

    pub fn change_brand(&mut self, brand: &str) -> Result<(), DomainError> {
        self.brand = written_brand(brand)?;
        Ok(())
    }

    pub fn change_last_digits(&mut self, last_digits: &str) -> Result<(), DomainError> {
        self.last_digits = LastDigits::new(last_digits)?;
        Ok(())
    }

    pub fn debit_from(&mut self, bank_account_id: Uuid) {
        self.bank_account_id = bank_account_id;
    }

    pub fn remove(&mut self) {
        self.deleted_at = Some(Utc::now());
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMBER: &str = "4111 1111 1111 1111";

    fn field_of(error: DomainError) -> &'static str {
        match error {
            DomainError::Invalid { field, .. } => field,
            other => panic!("expected an invalid field, got {other:?}"),
        }
    }

    #[test]
    fn a_full_number_is_refused_in_each_name_and_each_change() {
        let account = Uuid::now_v7();
        let new = |name: &str, brand: &str| {
            Card::new(
                CardKind::Debit,
                Uuid::now_v7(),
                name,
                brand,
                "0000",
                account,
            )
        };

        assert_eq!(field_of(new(NUMBER, "Bandeira").unwrap_err()), "name");
        assert_eq!(field_of(new("Cartão", NUMBER).unwrap_err()), "brand");
        let mut card = new(" Cartão Exemplo ", "Bandeira").unwrap();
        assert_eq!(card.name(), "Cartão Exemplo");
        assert_eq!(field_of(card.rename(NUMBER).unwrap_err()), "name");
        assert_eq!(field_of(card.change_brand(NUMBER).unwrap_err()), "brand");
        assert_eq!(
            field_of(card.change_last_digits(NUMBER).unwrap_err()),
            "last_digits"
        );
        assert_eq!(card.name(), "Cartão Exemplo");
    }
}
