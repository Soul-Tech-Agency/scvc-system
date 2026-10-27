use crate::error::DomainError;

pub const MONEY_CAP_CENTS: i64 = 10_000_000_000_000;

pub fn capped_money(field: &'static str, cents: i64) -> Result<i64, DomainError> {
    if cents.unsigned_abs() > MONEY_CAP_CENTS.unsigned_abs() {
        return Err(DomainError::Invalid {
            field,
            message: "Informe um valor de até R$ 100.000.000.000,00.".to_string(),
        });
    }
    Ok(cents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_up_to_one_hundred_billion_reais_either_sign() {
        for cents in [0, 1, MONEY_CAP_CENTS, -MONEY_CAP_CENTS] {
            assert_eq!(capped_money("amount", cents).unwrap(), cents);
        }
    }

    #[test]
    fn refuses_one_cent_above_the_cap_on_its_field() {
        for cents in [
            MONEY_CAP_CENTS + 1,
            -MONEY_CAP_CENTS - 1,
            i64::MAX,
            i64::MIN,
        ] {
            match capped_money("amount", cents) {
                Err(DomainError::Invalid { field, message }) => {
                    assert_eq!(field, "amount");
                    assert_eq!(message, "Informe um valor de até R$ 100.000.000.000,00.");
                }
                other => panic!("expected invalid amount, got {other:?}"),
            }
        }
    }
}
