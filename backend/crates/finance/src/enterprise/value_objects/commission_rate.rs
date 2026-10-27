use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;

use super::money::{GRAMS_PER_SACK, cents, round_div, value_of};
use super::withholding_rate::{FULL_RATE, WithholdingRate};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommissionRateKind {
    PerSack,
    Percentage,
    Fixed,
}

text_enum!(CommissionRateKind, "rate", "Tipo de comissão inválido: use per_sack, percentage ou fixed.", {
    PerSack => "per_sack",
    Percentage => "percentage",
    Fixed => "fixed",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateValue<'a> {
    Cents(i64),
    Text(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionRate {
    PerSack(i64),
    Percentage(i32),
    Fixed(i64),
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "rate",
        message: message.to_string(),
    }
}

pub fn missing_rate() -> DomainError {
    invalid("Informe a comissão do corretor.")
}

impl CommissionRate {
    pub fn new(kind: CommissionRateKind, value: i64) -> Result<Self, DomainError> {
        match kind {
            CommissionRateKind::PerSack if value > 0 => Ok(Self::PerSack(value)),
            CommissionRateKind::PerSack => {
                Err(invalid("A comissão por saca deve ser maior que zero."))
            }
            CommissionRateKind::Fixed if value > 0 => Ok(Self::Fixed(value)),
            CommissionRateKind::Fixed => {
                Err(invalid("O valor fixo da comissão deve ser maior que zero."))
            }
            CommissionRateKind::Percentage => {
                let hundredths = i32::try_from(value).map_err(|_| percentage_error())?;
                Ok(Self::Percentage(
                    WithholdingRate::new(hundredths)
                        .map_err(|_| percentage_error())?
                        .hundredths(),
                ))
            }
        }
    }

    pub fn parse(kind: &str, value: Option<RateValue<'_>>) -> Result<Self, DomainError> {
        let kind: CommissionRateKind = kind.parse()?;
        let value = value.ok_or_else(missing_rate)?;
        match (kind, value) {
            (CommissionRateKind::Percentage, RateValue::Text(text)) => Ok(Self::Percentage(
                WithholdingRate::parse(text)
                    .map_err(|_| percentage_error())?
                    .hundredths(),
            )),
            (CommissionRateKind::Percentage, RateValue::Cents(_)) => Err(invalid(
                "Informe o percentual da comissão como texto decimal, por exemplo \"0.50\".",
            )),
            (kind, RateValue::Cents(cents)) => Self::new(kind, capped_money("rate", cents)?),
            (_, RateValue::Text(_)) => Err(invalid("Informe a comissão em centavos.")),
        }
    }

    pub fn kind(&self) -> CommissionRateKind {
        match self {
            Self::PerSack(_) => CommissionRateKind::PerSack,
            Self::Percentage(_) => CommissionRateKind::Percentage,
            Self::Fixed(_) => CommissionRateKind::Fixed,
        }
    }

    pub fn stored_value(&self) -> i64 {
        match self {
            Self::PerSack(cents) | Self::Fixed(cents) => *cents,
            Self::Percentage(hundredths) => i64::from(*hundredths),
        }
    }

    pub fn as_decimal(&self) -> Option<String> {
        match self {
            Self::Percentage(hundredths) => {
                Some(format!("{}.{:02}", hundredths / 100, hundredths % 100))
            }
            _ => None,
        }
    }

    pub fn is_fixed(&self) -> bool {
        matches!(self, Self::Fixed(_))
    }

    pub fn delivery_value(
        &self,
        quantity: i64,
        gross: Option<i64>,
    ) -> Result<Option<i64>, DomainError> {
        match self {
            Self::PerSack(cents) => value_of(quantity, *cents).map(Some),
            Self::Percentage(hundredths) => {
                gross.map(|gross| on_value(gross, *hundredths)).transpose()
            }
            Self::Fixed(_) => Ok(None),
        }
    }

    pub fn per_sack(&self, price: Option<i64>, contract_quantity: i64) -> Option<i64> {
        let figure = match self {
            Self::PerSack(cents) => i128::from(*cents),
            Self::Percentage(hundredths) => round_div(
                i128::from(price?) * i128::from(*hundredths),
                i128::from(FULL_RATE),
            ),
            Self::Fixed(amount) if contract_quantity > 0 => round_div(
                i128::from(*amount) * GRAMS_PER_SACK,
                i128::from(contract_quantity),
            ),
            Self::Fixed(_) => return None,
        };
        i64::try_from(figure).ok()
    }

    pub fn share(&self, quantity: i64, price: Option<i64>, contract_quantity: i64) -> Option<i128> {
        let quantity = i128::from(quantity);
        match self {
            Self::PerSack(cents) => Some(round_div(quantity * i128::from(*cents), GRAMS_PER_SACK)),
            Self::Percentage(hundredths) => {
                let value = round_div(quantity.checked_mul(i128::from(price?))?, GRAMS_PER_SACK);
                Some(round_div(
                    value.checked_mul(i128::from(*hundredths))?,
                    i128::from(FULL_RATE),
                ))
            }
            Self::Fixed(amount) if contract_quantity > 0 => Some(round_div(
                quantity.checked_mul(i128::from(*amount))?,
                i128::from(contract_quantity),
            )),
            Self::Fixed(_) => None,
        }
    }
}

fn percentage_error() -> DomainError {
    invalid("Informe um percentual maior que 0 e até 100, com até 2 casas decimais.")
}

fn on_value(gross: i64, hundredths: i32) -> Result<i64, DomainError> {
    cents(round_div(
        i128::from(gross) * i128::from(hundredths),
        i128::from(FULL_RATE),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(CommissionRateKind);

    #[test]
    fn a_commission_in_cents_takes_up_to_one_hundred_billion_reais() {
        let cap = shared_kernel::value_objects::MONEY_CAP_CENTS;
        for kind in ["per_sack", "fixed"] {
            assert_eq!(
                CommissionRate::parse(kind, Some(RateValue::Cents(cap)))
                    .unwrap()
                    .stored_value(),
                cap
            );
            assert_eq!(
                field_of(CommissionRate::parse(kind, Some(RateValue::Cents(cap + 1)))),
                "rate"
            );
        }
    }

    fn field_of(result: Result<CommissionRate, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn reads_each_kind_with_its_own_value() {
        assert_eq!(
            CommissionRate::parse("per_sack", Some(RateValue::Cents(10))).unwrap(),
            CommissionRate::PerSack(10)
        );
        assert_eq!(
            CommissionRate::parse("percentage", Some(RateValue::Text("0.5"))).unwrap(),
            CommissionRate::Percentage(50)
        );
        assert_eq!(
            CommissionRate::parse("fixed", Some(RateValue::Cents(50_000))).unwrap(),
            CommissionRate::Fixed(50_000)
        );
    }

    #[test]
    fn a_missing_zero_or_negative_rate_is_invalid_on_rate() {
        for result in [
            CommissionRate::parse("per_sack", None),
            CommissionRate::parse("per_sack", Some(RateValue::Cents(0))),
            CommissionRate::parse("per_sack", Some(RateValue::Cents(-10))),
            CommissionRate::parse("fixed", Some(RateValue::Cents(0))),
            CommissionRate::parse("percentage", Some(RateValue::Text("0"))),
            CommissionRate::parse("kickback", Some(RateValue::Cents(10))),
        ] {
            assert_eq!(field_of(result), "rate");
        }
    }

    #[test]
    fn a_percentage_above_100_or_with_more_than_two_places_is_invalid() {
        for text in ["100.01", "0.505", "1,5", "-1"] {
            assert_eq!(
                field_of(CommissionRate::parse(
                    "percentage",
                    Some(RateValue::Text(text))
                )),
                "rate",
                "{text}"
            );
        }
        assert_eq!(
            field_of(CommissionRate::parse(
                "percentage",
                Some(RateValue::Cents(50))
            )),
            "rate"
        );
        assert_eq!(
            field_of(CommissionRate::parse(
                "per_sack",
                Some(RateValue::Text("0.10"))
            )),
            "rate"
        );
        assert_eq!(
            CommissionRate::parse("percentage", Some(RateValue::Text("100"))).unwrap(),
            CommissionRate::Percentage(10_000)
        );
    }

    #[test]
    fn a_missing_rate_asks_for_the_commission() {
        match CommissionRate::parse("per_sack", None) {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "Informe a comissão do corretor.")
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn values_a_delivery_per_sack_or_on_its_gross_value() {
        assert_eq!(
            CommissionRate::PerSack(10)
                .delivery_value(30_000_000, None)
                .unwrap(),
            Some(5_000)
        );
        assert_eq!(
            CommissionRate::PerSack(10)
                .delivery_value(27_450_000, None)
                .unwrap(),
            Some(4_575)
        );
        assert_eq!(
            CommissionRate::Percentage(50)
                .delivery_value(30_000_000, Some(3_250_000))
                .unwrap(),
            Some(16_250)
        );
        assert_eq!(
            CommissionRate::Percentage(50)
                .delivery_value(30_000_000, None)
                .unwrap(),
            None
        );
        assert_eq!(
            CommissionRate::Fixed(50_000)
                .delivery_value(30_000_000, Some(1))
                .unwrap(),
            None
        );
    }

    #[test]
    fn a_percentage_rounds_half_up_to_the_cent() {
        assert_eq!(
            CommissionRate::Percentage(1)
                .delivery_value(1, Some(5_000))
                .unwrap(),
            Some(1)
        );
        assert_eq!(
            CommissionRate::Percentage(1)
                .delivery_value(1, Some(4_999))
                .unwrap(),
            Some(0)
        );
    }

    #[test]
    fn the_commission_per_sack_of_each_kind() {
        assert_eq!(
            CommissionRate::PerSack(10).per_sack(None, 30_000_000),
            Some(10)
        );
        assert_eq!(
            CommissionRate::Percentage(50).per_sack(Some(6_500), 30_000_000),
            Some(33)
        );
        assert_eq!(
            CommissionRate::Percentage(50).per_sack(None, 30_000_000),
            None
        );
        assert_eq!(
            CommissionRate::Fixed(50_000).per_sack(None, 30_000_000),
            Some(100)
        );
    }

    #[test]
    fn the_share_of_a_link_of_each_kind() {
        assert_eq!(
            CommissionRate::PerSack(10).share(30_000_000, None, 60_000_000),
            Some(5_000)
        );
        assert_eq!(
            CommissionRate::Percentage(50).share(30_000_000, Some(6_500), 60_000_000),
            Some(16_250)
        );
        assert_eq!(
            CommissionRate::Fixed(60_000).share(30_000_000, None, 60_000_000),
            Some(30_000)
        );
        assert_eq!(
            CommissionRate::Percentage(50).share(30_000_000, None, 60_000_000),
            None
        );
    }

    #[test]
    fn answers_a_percentage_with_two_places_and_stores_its_hundredths() {
        let rate = CommissionRate::Percentage(50);
        assert_eq!(rate.as_decimal().as_deref(), Some("0.50"));
        assert_eq!(rate.stored_value(), 50);
        assert_eq!(
            CommissionRate::new(rate.kind(), rate.stored_value()).unwrap(),
            rate
        );
        assert_eq!(CommissionRate::PerSack(10).as_decimal(), None);
    }

    #[test]
    fn the_smallest_and_the_largest_percentage_are_valid() {
        assert_eq!(
            CommissionRate::parse("percentage", Some(RateValue::Text("0.01"))).unwrap(),
            CommissionRate::Percentage(1)
        );
        assert_eq!(
            CommissionRate::parse("percentage", Some(RateValue::Text("100.00"))).unwrap(),
            CommissionRate::Percentage(10_000)
        );
        assert_eq!(
            field_of(CommissionRate::parse(
                "percentage",
                Some(RateValue::Text("0.00"))
            )),
            "rate"
        );
        assert_eq!(
            field_of(CommissionRate::new(CommissionRateKind::Percentage, 10_001)),
            "rate"
        );
        assert_eq!(
            field_of(CommissionRate::new(
                CommissionRateKind::Percentage,
                i64::MAX
            )),
            "rate"
        );
    }

    #[test]
    fn a_percentage_is_answered_with_two_places_at_both_ends() {
        assert_eq!(
            CommissionRate::Percentage(1).as_decimal().as_deref(),
            Some("0.01")
        );
        assert_eq!(
            CommissionRate::Percentage(10_000).as_decimal().as_deref(),
            Some("100.00")
        );
        assert_eq!(
            CommissionRate::Percentage(1_050).as_decimal().as_deref(),
            Some("10.50")
        );
    }

    #[test]
    fn a_half_cent_per_sack_rounds_up() {
        assert_eq!(
            CommissionRate::PerSack(1)
                .delivery_value(30_000, None)
                .unwrap(),
            Some(1)
        );
        assert_eq!(
            CommissionRate::PerSack(1)
                .delivery_value(29_999, None)
                .unwrap(),
            Some(0)
        );
    }

    #[test]
    fn a_fixed_amount_over_a_contract_without_quantity_has_no_figure() {
        assert_eq!(CommissionRate::Fixed(50_000).per_sack(None, 0), None);
        assert_eq!(CommissionRate::Fixed(50_000).share(1_000, None, 0), None);
    }

    #[test]
    fn a_percentage_without_a_price_has_no_figure_per_sack_nor_share() {
        assert_eq!(
            CommissionRate::Percentage(50).per_sack(None, 30_000_000),
            None
        );
        assert_eq!(
            CommissionRate::Percentage(50).share(30_000_000, None, 30_000_000),
            None
        );
    }

    #[test]
    fn the_share_of_a_link_rounds_half_up_to_the_cent() {
        assert_eq!(CommissionRate::Fixed(1).share(1, None, 2), Some(1));
        assert_eq!(CommissionRate::Fixed(1).share(1, None, 3), Some(0));
    }
}
