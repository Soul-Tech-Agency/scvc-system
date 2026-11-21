pub(crate) mod account;
pub(crate) mod board_price;
pub(crate) mod category;
pub(crate) mod freight;
pub(crate) mod input_purchase;
pub(crate) mod purchase;
pub(crate) mod sale;
pub(crate) mod settings;
pub(crate) mod settlement;
pub(crate) mod title;
pub(crate) mod transaction;
pub(crate) mod withdrawal;

pub(crate) use account::{Account, AccountDraft, BankDetails};
pub(crate) use board_price::BoardPrice;
pub(crate) use category::Category;
pub(crate) use freight::{Freight, FreightDraft, FreightPayment};
pub(crate) use input_purchase::{InputPurchase, InputPurchaseDraft, InputPurchaseItem};
pub(crate) use purchase::{Purchase, PurchaseDraft, PurchaseItem, SpotPrice};
pub(crate) use sale::{Sale, SaleDraft, SaleItem};
pub(crate) use settings::Settings;
pub(crate) use settlement::Settlement;
pub(crate) use title::{Installment, Title, TitleDraft};
pub(crate) use transaction::{Transaction, TransactionDraft};
pub(crate) use withdrawal::{Withdrawal, WithdrawalCharge, WithdrawalDraft};

use shared_kernel::DomainError;

use crate::enterprise::value_objects::money::MAX_AMOUNT;

pub(crate) fn required_text(field: &'static str, value: &str) -> Result<String, DomainError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(DomainError::invalid(field, "Campo obrigatório."));
    }
    if value.chars().count() > 500 {
        return Err(DomainError::invalid(field, "Texto longo demais."));
    }
    Ok(value.to_string())
}

pub(crate) fn optional_text(
    field: &'static str,
    value: Option<&str>,
) -> Result<Option<String>, DomainError> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(text) => required_text(field, text).map(Some),
    }
}

pub(crate) fn positive(field: &'static str, value: i64) -> Result<i64, DomainError> {
    if value <= 0 {
        return Err(DomainError::invalid(
            field,
            "O valor precisa ser maior que zero.",
        ));
    }
    within(field, value)
}

pub(crate) fn non_negative(field: &'static str, value: i64) -> Result<i64, DomainError> {
    if value < 0 {
        return Err(DomainError::invalid(
            field,
            "O valor não pode ser negativo.",
        ));
    }
    within(field, value)
}

pub(crate) fn within(field: &'static str, value: i64) -> Result<i64, DomainError> {
    if value.unsigned_abs() > MAX_AMOUNT as u64 {
        return Err(DomainError::invalid(field, "Valor grande demais."));
    }
    Ok(value)
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::NaiveDate;

    use super::*;

    pub(crate) fn date(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn text_and_number_helpers_validate() {
        assert_eq!(
            required_text("name", "  Caixa ").ok().as_deref(),
            Some("Caixa")
        );
        assert!(required_text("name", "   ").is_err());
        assert_eq!(optional_text("notes", Some("  ")).ok(), Some(None));
        assert!(positive("amount", 0).is_err());
        assert!(non_negative("amount", -1).is_err());
        assert!(within("amount", MAX_AMOUNT + 1).is_err());
        assert!(within("amount", -MAX_AMOUNT).is_ok());
    }
}
