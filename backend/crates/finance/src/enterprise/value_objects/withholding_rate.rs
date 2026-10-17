use shared_kernel::DomainError;

use super::money::{cents, round_div};

pub const FULL_RATE: i32 = 10_000;

const RATE_MESSAGE: &str = "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WithholdingRate(i32);

fn invalid_rate() -> DomainError {
    DomainError::Invalid {
        field: "rate",
        message: RATE_MESSAGE.to_string(),
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|character| character.is_ascii_digit())
}

impl WithholdingRate {
    pub fn new(hundredths: i32) -> Result<Self, DomainError> {
        if !(1..=FULL_RATE).contains(&hundredths) {
            return Err(invalid_rate());
        }
        Ok(Self(hundredths))
    }

    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let text = text.trim();
        let (whole, fraction) = text.split_once('.').unwrap_or((text, "00"));
        if !digits(whole) || !digits(fraction) || fraction.len() > 2 || whole.len() > 6 {
            return Err(invalid_rate());
        }
        let whole: i32 = whole.parse().map_err(|_| invalid_rate())?;
        let fraction: i32 = format!("{fraction:0<2}")
            .parse()
            .map_err(|_| invalid_rate())?;
        Self::new(whole * 100 + fraction)
    }

    pub fn hundredths(&self) -> i32 {
        self.0
    }

    pub fn as_decimal(&self) -> String {
        format!("{}.{:02}", self.0 / 100, self.0 % 100)
    }

    pub fn amount_of(&self, gross: i64) -> Result<i64, DomainError> {
        cents(round_div(
            i128::from(gross) * i128::from(self.0),
            i128::from(FULL_RATE),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_decimal_with_up_to_two_places() {
        for (text, hundredths) in [
            ("1.63", 163),
            ("1.5", 150),
            ("0.2", 20),
            ("2", 200),
            ("100", 10_000),
            (" 1.63 ", 163),
        ] {
            assert_eq!(
                WithholdingRate::parse(text).unwrap().hundredths(),
                hundredths
            );
        }
    }

    #[test]
    fn a_rate_of_zero_above_100_or_with_more_places_is_invalid() {
        for text in [
            "0", "0.00", "100.01", "1.631", "-1", "1,63", "", ".5", "1.", "1e2", "9999999",
        ] {
            assert!(
                matches!(
                    WithholdingRate::parse(text),
                    Err(DomainError::Invalid { field: "rate", .. })
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn a_rate_is_from_one_hundredth_of_a_percent_up_to_a_hundred_percent() {
        assert_eq!(WithholdingRate::new(1).unwrap().as_decimal(), "0.01");
        assert_eq!(WithholdingRate::new(10_000).unwrap().hundredths(), 10_000);
        for hundredths in [0, -1, 10_001, i32::MAX] {
            assert!(matches!(
                WithholdingRate::new(hundredths),
                Err(DomainError::Invalid { field: "rate", .. })
            ));
        }
        assert_eq!(
            WithholdingRate::parse("0.01").unwrap(),
            WithholdingRate::new(1).unwrap()
        );
        assert_eq!(
            WithholdingRate::parse("100.00").unwrap(),
            WithholdingRate::new(10_000).unwrap()
        );
    }

    #[test]
    fn a_rate_message_is_the_one_the_doc_fixes() {
        match WithholdingRate::parse("0") {
            Err(DomainError::Invalid { message, .. }) => assert_eq!(
                message,
                "Informe um percentual maior que 0 e até 100, com até 2 casas decimais."
            ),
            other => panic!("expected an invalid rate, got {other:?}"),
        }
    }

    #[test]
    fn answers_two_decimal_places() {
        assert_eq!(WithholdingRate::new(163).unwrap().as_decimal(), "1.63");
        assert_eq!(WithholdingRate::new(150).unwrap().as_decimal(), "1.50");
        assert_eq!(WithholdingRate::new(10_000).unwrap().as_decimal(), "100.00");
    }

    #[test]
    fn withholds_on_the_gross_rounded_half_up_to_the_cent() {
        let funrural = WithholdingRate::new(163).unwrap();

        assert_eq!(funrural.amount_of(3_000_000).unwrap(), 48_900);
        assert_eq!(funrural.amount_of(2_196_000).unwrap(), 35_795);
        assert_eq!(
            WithholdingRate::new(1).unwrap().amount_of(5_000).unwrap(),
            1
        );
        assert_eq!(
            WithholdingRate::new(1).unwrap().amount_of(4_999).unwrap(),
            0
        );
    }
}
