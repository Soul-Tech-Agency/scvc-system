use rust_decimal::Decimal;

use crate::enterprise::format;
use crate::enterprise::value_objects::document_definition::FreeFieldType;
use crate::enterprise::value_objects::template_limits::TemplateLimits;
use crate::enterprise::value_objects::variable_key::VariableKey;

const WIDEST_DOCUMENT: &str = "00.000.000/0000-00";
pub const WIDEST_DOCUMENT_WITH_LETTERS: &str = "WW.WWW.WWW/WWWW-00";
const WIDEST_DATE: &str = "00/00/0000";

fn widest_money() -> String {
    format::money(TemplateLimits::CURRENT.document.money_max_cents)
}

fn widest_number(decimals: u32) -> String {
    let max = Decimal::from(TemplateLimits::CURRENT.document.number.max);
    format::decimal(max, decimals, true)
}

pub fn widest_of_variable(key: VariableKey) -> Option<String> {
    match key {
        key if is_document(key) => Some(WIDEST_DOCUMENT.to_string()),
        VariableKey::ContractPricePerSack
        | VariableKey::ContractTotal
        | VariableKey::ContractPremiumPerSack
        | VariableKey::ContractBrokerCommission => Some(widest_money()),
        VariableKey::ContractQuantitySacks => Some(widest_number(2)),
        VariableKey::ContractQuantityKg => Some(widest_number(3)),
        VariableKey::ContractDate
        | VariableKey::ContractPaymentCondition
        | VariableKey::ContractPaymentDueOn
        | VariableKey::ContractDeliveryFrom
        | VariableKey::ContractDeliveryUntil
        | VariableKey::ContractDeliveryPeriod
        | VariableKey::DateToday => Some(WIDEST_DATE.to_string()),
        _ => None,
    }
}

pub fn is_document(key: VariableKey) -> bool {
    matches!(
        key,
        VariableKey::CompanyDocument | VariableKey::PartnerDocument
    )
}

pub fn widest_of_free_field(field_type: FreeFieldType) -> Option<String> {
    match field_type {
        FreeFieldType::Number { decimals } => Some(widest_number(decimals)),
        FreeFieldType::Money => Some(widest_money()),
        FreeFieldType::Date => Some(WIDEST_DATE.to_string()),
        FreeFieldType::ShortText { .. } | FreeFieldType::LongText { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_numbers_money_and_dates_have_a_widest_value_and_texts_have_none() {
        let variable = |key| widest_of_variable(key).unwrap_or_default();
        assert_eq!(variable(VariableKey::PartnerDocument), "00.000.000/0000-00");
        assert_eq!(
            variable(VariableKey::ContractTotal),
            "R$ 100.000.000.000,00"
        );
        assert_eq!(
            variable(VariableKey::ContractQuantitySacks),
            "100.000.000.000,00"
        );
        assert_eq!(variable(VariableKey::ContractDeliveryPeriod), "00/00/0000");
        assert_eq!(widest_of_variable(VariableKey::PartnerName), None);

        let free = widest_of_free_field;
        assert_eq!(
            free(FreeFieldType::Number { decimals: 0 }).unwrap(),
            "100.000.000.000"
        );
        assert_eq!(free(FreeFieldType::Money).unwrap(), "R$ 100.000.000.000,00");
        assert_eq!(free(FreeFieldType::Date).unwrap(), "00/00/0000");
        assert_eq!(free(FreeFieldType::ShortText { max_chars: 40 }), None);
    }
}
