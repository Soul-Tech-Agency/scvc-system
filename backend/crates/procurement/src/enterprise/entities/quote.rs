use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::quantity::Quantity;
use crate::enterprise::value_objects::quote_link::QuoteLink;
use crate::enterprise::value_objects::text::{MODEL, QUOTE_NOTES, STORE_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quote {
    id: Uuid,
    store_name: String,
    product_unit_price: i64,
    service_unit_price: i64,
    link: Option<String>,
    model: Option<String>,
    quantity: Option<Quantity>,
    freight: i64,
    notes: Option<String>,
    registered_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

#[derive(Default)]
pub struct QuoteDetails {
    pub link: Option<String>,
    pub model: Option<String>,
    pub quantity: Option<Decimal>,
    pub freight: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Default)]
pub struct QuoteChanges {
    pub store_name: Option<String>,
    pub product_unit_price: Option<i64>,
    pub service_unit_price: Option<i64>,
    pub link: Option<Option<String>>,
    pub model: Option<Option<String>>,
    pub quantity: Option<Option<Decimal>>,
    pub freight: Option<i64>,
    pub notes: Option<Option<String>>,
}

pub struct RestoredQuote {
    pub id: Uuid,
    pub store_name: String,
    pub product_unit_price: i64,
    pub service_unit_price: i64,
    pub link: Option<String>,
    pub model: Option<String>,
    pub quantity: Option<Decimal>,
    pub freight: i64,
    pub notes: Option<String>,
    pub registered_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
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
            message: "Informe o preço por unidade.".to_string(),
        });
    }
    Ok(())
}

fn check_freight(freight: i64) -> Result<(), DomainError> {
    let message = if freight < 0 {
        "O frete não pode ser negativo."
    } else if freight >= PRICE_LIMIT {
        "O frete deve ser menor que R$ 100.000.000,00."
    } else {
        return Ok(());
    };
    Err(DomainError::Invalid {
        field: "freight",
        message: message.to_string(),
    })
}

fn link(input: Option<&str>) -> Result<Option<String>, DomainError> {
    Ok(QuoteLink::optional(input)?.map(|link| link.as_str().to_string()))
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
            link: None,
            model: None,
            quantity: None,
            freight: 0,
            notes: None,
            registered_by: None,
            created_at: now,
        })
    }

    pub fn with_details(mut self, details: QuoteDetails) -> Result<Self, DomainError> {
        self.change(&QuoteChanges {
            link: Some(details.link),
            model: Some(details.model),
            quantity: Some(details.quantity),
            freight: details.freight,
            notes: Some(details.notes),
            ..QuoteChanges::default()
        })?;
        Ok(self)
    }

    pub fn with_registered_by(self, member: Option<Uuid>) -> Self {
        Self {
            registered_by: member,
            ..self
        }
    }

    pub fn restore(data: RestoredQuote) -> Result<Self, DomainError> {
        check_prices(data.product_unit_price, data.service_unit_price)?;
        check_freight(data.freight)?;
        Ok(Self {
            id: data.id,
            store_name: data.store_name,
            product_unit_price: data.product_unit_price,
            service_unit_price: data.service_unit_price,
            link: data.link,
            model: data.model,
            quantity: data.quantity.map(Quantity::new).transpose()?,
            freight: data.freight,
            notes: data.notes,
            registered_by: data.registered_by,
            created_at: data.created_at,
        })
    }

    pub fn change(&mut self, changes: &QuoteChanges) -> Result<bool, DomainError> {
        let mut next = self.clone();
        if let Some(name) = changes.store_name.as_deref() {
            next.store_name = STORE_NAME.required(Some(name))?;
        }
        if let Some(price) = changes.product_unit_price {
            next.product_unit_price = price;
        }
        if let Some(price) = changes.service_unit_price {
            next.service_unit_price = price;
        }
        check_prices(next.product_unit_price, next.service_unit_price)?;
        if let Some(address) = &changes.link {
            next.link = link(address.as_deref())?;
        }
        if let Some(model) = &changes.model {
            next.model = MODEL.optional(model.as_deref())?;
        }
        if let Some(quantity) = changes.quantity {
            next.quantity = quantity.map(Quantity::new).transpose()?;
        }
        if let Some(freight) = changes.freight {
            check_freight(freight)?;
            next.freight = freight;
        }
        if let Some(notes) = &changes.notes {
            next.notes = QUOTE_NOTES.optional_lines(notes.as_deref())?;
        }
        let changed = next != *self;
        *self = next;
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

    pub fn link(&self) -> Option<&str> {
        self.link.as_deref()
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn quantity(&self) -> Option<Quantity> {
        self.quantity
    }

    pub fn freight(&self) -> i64 {
        self.freight
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    /// The member who registered it; none for an integration key and for the quotes from before it
    /// was kept.
    pub fn registered_by(&self) -> Option<Uuid> {
        self.registered_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn goods_total(&self, request_quantity: Quantity) -> Option<i64> {
        self.quantity.unwrap_or(request_quantity).total(
            self.product_unit_price
                .checked_add(self.service_unit_price)?,
        )
    }

    pub fn total(&self, request_quantity: Quantity) -> Option<i64> {
        self.goods_total(request_quantity)?
            .checked_add(self.freight)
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
                "Informe o preço por unidade.".to_string()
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
                ..QuoteChanges::default()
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
                    product_unit_price: Some(0),
                    ..QuoteChanges::default()
                })
                .is_err()
        );
        assert_eq!(quote.product_unit_price(), 100);
    }

    fn detailed(details: QuoteDetails) -> Result<Quote, DomainError> {
        Quote::new(Some("Loja A"), 25_000, 0, Utc::now())?.with_details(details)
    }

    #[test]
    fn the_freight_enters_the_total_once() {
        let quote = detailed(QuoteDetails {
            freight: Some(8_000),
            ..QuoteDetails::default()
        })
        .unwrap();

        assert_eq!(quote.total(quantity("8")), Some(208_000));
        assert_eq!(quote.goods_total(quantity("8")), Some(200_000));
    }

    #[test]
    fn the_goods_are_rounded_before_the_freight() {
        let quote = Quote::new(Some("Loja A"), 3_333, 0, Utc::now())
            .unwrap()
            .with_details(QuoteDetails {
                freight: Some(1),
                ..QuoteDetails::default()
            })
            .unwrap();

        assert_eq!(quote.total(quantity("2.5")), Some(8_334));
    }

    #[test]
    fn a_quote_with_its_own_quantity_ignores_the_requests() {
        let quote = Quote::new(Some("Loja A"), 90_000, 0, Utc::now())
            .unwrap()
            .with_details(QuoteDetails {
                quantity: Some(Decimal::from(2)),
                ..QuoteDetails::default()
            })
            .unwrap();

        assert_eq!(quote.total(quantity("8")), Some(180_000));
        assert_eq!(quote.total(quantity("80")), Some(180_000));
    }

    #[test]
    fn a_total_the_freight_takes_out_of_cents_is_none() {
        let quote = Quote::new(Some("Loja A"), 9_223_372_036, 0, Utc::now())
            .unwrap()
            .with_details(QuoteDetails {
                freight: Some(PRICE_LIMIT - 1),
                ..QuoteDetails::default()
            })
            .unwrap();

        assert!(quote.goods_total(quantity("1000000000")).is_some());
        assert_eq!(quote.total(quantity("1000000000")), None);
    }

    #[test]
    fn the_freight_is_zero_or_more_and_below_the_limit_of_a_price() {
        for (freight, message) in [
            (-1, "O frete não pode ser negativo."),
            (PRICE_LIMIT, "O frete deve ser menor que R$ 100.000.000,00."),
        ] {
            assert_eq!(
                invalid(detailed(QuoteDetails {
                    freight: Some(freight),
                    ..QuoteDetails::default()
                })),
                ("freight", message.to_string())
            );
        }
        assert_eq!(detailed(QuoteDetails::default()).unwrap().freight(), 0);
    }

    #[test]
    fn every_detail_is_validated_on_its_field() {
        let cases = [
            (
                "link",
                QuoteDetails {
                    link: Some("ftp://example.com".to_string()),
                    ..QuoteDetails::default()
                },
            ),
            (
                "model",
                QuoteDetails {
                    model: Some("a".repeat(201)),
                    ..QuoteDetails::default()
                },
            ),
            (
                "quantity",
                QuoteDetails {
                    quantity: Some(Decimal::ZERO),
                    ..QuoteDetails::default()
                },
            ),
            (
                "notes",
                QuoteDetails {
                    notes: Some("a".repeat(10_001)),
                    ..QuoteDetails::default()
                },
            ),
        ];

        for (field, details) in cases {
            assert_eq!(invalid(detailed(details)).0, field);
        }
    }

    #[test]
    fn an_absent_detail_stays_and_a_cleared_one_goes() {
        let mut quote = detailed(QuoteDetails {
            link: Some("https://loja-a.example/modelo-1".to_string()),
            model: Some("Modelo 1".to_string()),
            quantity: Some(Decimal::from(2)),
            freight: Some(8_000),
            notes: Some("Entrega em 5 dias".to_string()),
        })
        .unwrap();
        let before = quote.clone();

        assert!(!quote.change(&QuoteChanges::default()).unwrap());
        assert_eq!(quote, before);
        let changed = quote
            .change(&QuoteChanges {
                link: Some(None),
                model: Some(None),
                quantity: Some(None),
                freight: Some(0),
                notes: Some(None),
                ..QuoteChanges::default()
            })
            .unwrap();

        assert!(changed);
        assert_eq!(quote.link(), None);
        assert_eq!(quote.model(), None);
        assert_eq!(quote.quantity(), None);
        assert_eq!(quote.freight(), 0);
        assert_eq!(quote.notes(), None);
    }
}
