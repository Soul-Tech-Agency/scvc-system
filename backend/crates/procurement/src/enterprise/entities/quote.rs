use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::quantity::Quantity;
use crate::enterprise::value_objects::text::STORE_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    id: Uuid,
    store_name: String,
    product_unit_price: i64,
    service_unit_price: i64,
    created_at: DateTime<Utc>,
}

pub struct QuoteChanges {
    pub store_name: Option<String>,
    pub product_unit_price: Option<i64>,
    pub service_unit_price: Option<i64>,
}

pub const PRICE_LIMIT: i64 = 10_000_000_000;

fn check_prices(product_unit_price: i64, service_unit_price: i64) -> Result<(), DomainError> {
    for (field, price) in [
        ("product_unit_price", product_unit_price),
        ("service_unit_price", service_unit_price),
    ] {
        if price < 0 {
            return Err(DomainError::Invalid {
                field,
                message: "O preço não pode ser negativo.".to_string(),
            });
        }
        if price >= PRICE_LIMIT {
            return Err(DomainError::Invalid {
                field,
                message: "O preço deve ser menor que R$ 100.000.000,00.".to_string(),
            });
        }
    }
    if product_unit_price == 0 && service_unit_price == 0 {
        return Err(DomainError::Invalid {
            field: "product_unit_price",
            message: "Informe o preço do produto ou do serviço.".to_string(),
        });
    }
    Ok(())
}

impl Quote {
    pub fn new(
        store_name: Option<&str>,
        product_unit_price: i64,
        service_unit_price: i64,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let store_name = STORE_NAME.required(store_name)?;
        check_prices(product_unit_price, service_unit_price)?;
        Ok(Self {
            id: Uuid::now_v7(),
            store_name,
            product_unit_price,
            service_unit_price,
            created_at: now,
        })
    }

    pub fn restore(
        id: Uuid,
        store_name: String,
        product_unit_price: i64,
        service_unit_price: i64,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        check_prices(product_unit_price, service_unit_price)?;
        Ok(Self {
            id,
            store_name,
            product_unit_price,
            service_unit_price,
            created_at,
        })
    }

    pub fn change(&mut self, changes: &QuoteChanges) -> Result<bool, DomainError> {
        let store_name = match changes.store_name.as_deref() {
            Some(name) => STORE_NAME.required(Some(name))?,
            None => self.store_name.clone(),
        };
        let product_unit_price = changes
            .product_unit_price
            .unwrap_or(self.product_unit_price);
        let service_unit_price = changes
            .service_unit_price
            .unwrap_or(self.service_unit_price);
        check_prices(product_unit_price, service_unit_price)?;
        let changed = store_name != self.store_name
            || product_unit_price != self.product_unit_price
            || service_unit_price != self.service_unit_price;
        self.store_name = store_name;
        self.product_unit_price = product_unit_price;
        self.service_unit_price = service_unit_price;
        Ok(changed)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn store_name(&self) -> &str {
        &self.store_name
    }

    pub fn product_unit_price(&self) -> i64 {
        self.product_unit_price
    }

    pub fn service_unit_price(&self) -> i64 {
        self.service_unit_price
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn total(&self, quantity: Quantity) -> Option<i64> {
        quantity.total(
            self.product_unit_price
                .checked_add(self.service_unit_price)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use rust_decimal::Decimal;

    use super::*;

    fn quantity(text: &str) -> Quantity {
        Quantity::new(Decimal::from_str(text).unwrap()).unwrap()
    }

    fn invalid(result: Result<Quote, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn the_total_is_the_quantity_times_both_prices() {
        let quote = Quote::new(Some("Casa do Construtor"), 3_800, 500, Utc::now()).unwrap();

        assert_eq!(quote.total(quantity("10")), Some(43_000));
    }

    #[test]
    fn the_total_is_rounded_half_up() {
        let quote = Quote::new(Some("Loja A"), 3_333, 0, Utc::now()).unwrap();

        assert_eq!(quote.total(quantity("2.5")), Some(8_333));
    }

    #[test]
    fn a_total_that_does_not_fit_in_cents_is_none() {
        let quote =
            Quote::new(Some("Loja A"), PRICE_LIMIT - 1, PRICE_LIMIT - 1, Utc::now()).unwrap();

        assert_eq!(quote.total(quantity("999999999999.999")), None);
        assert!(quote.total(quantity("100000000")).is_some());
    }

    #[test]
    fn a_price_of_one_hundred_million_reais_or_more_is_invalid() {
        assert_eq!(
            invalid(Quote::new(Some("Loja A"), PRICE_LIMIT, 0, Utc::now())),
            (
                "product_unit_price",
                "O preço deve ser menor que R$ 100.000.000,00.".to_string()
            )
        );
        assert_eq!(
            invalid(Quote::new(Some("Loja A"), 0, i64::MAX, Utc::now())).0,
            "service_unit_price"
        );
        assert!(Quote::new(Some("Loja A"), PRICE_LIMIT - 1, 0, Utc::now()).is_ok());
    }

    #[test]
    fn a_quote_without_the_store_is_invalid() {
        assert_eq!(
            invalid(Quote::new(Some(" "), 100, 0, Utc::now())),
            ("store_name", "Informe a loja.".to_string())
        );
    }

    #[test]
    fn a_negative_price_is_invalid() {
        assert_eq!(
            invalid(Quote::new(Some("Loja A"), -1, 100, Utc::now())),
            (
                "product_unit_price",
                "O preço não pode ser negativo.".to_string()
            )
        );
        assert_eq!(
            invalid(Quote::new(Some("Loja A"), 100, -1, Utc::now())).0,
            "service_unit_price"
        );
    }

    #[test]
    fn both_prices_at_zero_is_invalid() {
        assert_eq!(
            invalid(Quote::new(Some("Loja A"), 0, 0, Utc::now())),
            (
                "product_unit_price",
                "Informe o preço do produto ou do serviço.".to_string()
            )
        );
    }

    #[test]
    fn a_labor_only_quote_is_valid() {
        assert!(Quote::new(Some("Oficina"), 0, 15_000, Utc::now()).is_ok());
    }

    #[test]
    fn changing_to_the_same_values_changes_nothing() {
        let mut quote = Quote::new(Some("Loja A"), 100, 0, Utc::now()).unwrap();

        let changed = quote
            .change(&QuoteChanges {
                store_name: Some(" Loja A ".to_string()),
                product_unit_price: Some(100),
                service_unit_price: None,
            })
            .unwrap();

        assert!(!changed);
    }

    #[test]
    fn a_change_keeps_the_invariant() {
        let mut quote = Quote::new(Some("Loja A"), 100, 0, Utc::now()).unwrap();

        assert!(
            quote
                .change(&QuoteChanges {
                    store_name: None,
                    product_unit_price: Some(0),
                    service_unit_price: None,
                })
                .is_err()
        );
        assert_eq!(quote.product_unit_price(), 100);
    }
}
