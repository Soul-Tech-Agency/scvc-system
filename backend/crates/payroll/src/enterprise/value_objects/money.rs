use shared_kernel::DomainError;

pub const MAX_CENTS: i64 = 10_000_000_000_000;

pub fn cents(field: &'static str, value: i64) -> Result<i64, DomainError> {
    if (0..=MAX_CENTS).contains(&value) {
        Ok(value)
    } else {
        Err(DomainError::Invalid {
            field,
            message: "Valor fora do limite (de R$ 0,00 a R$ 100 bilhões).".to_string(),
        })
    }
}

pub fn signed_cents(field: &'static str, value: i64) -> Result<i64, DomainError> {
    cents(field, value.saturating_abs()).map(|_| value)
}

pub fn overflow() -> DomainError {
    DomainError::Rule {
        code: "payroll_overflow",
        message: "Os valores da folha passam do limite de R$ 100 bilhões.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_capped_at_one_hundred_billion_reais() {
        assert_eq!(cents("amount", 0).unwrap(), 0);
        assert_eq!(cents("amount", MAX_CENTS).unwrap(), MAX_CENTS);
        assert!(matches!(
            cents("amount", MAX_CENTS + 1),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
        assert!(cents("amount", -1).is_err());
    }

    #[test]
    fn signed_money_is_capped_on_both_sides() {
        assert_eq!(signed_cents("net", -500).unwrap(), -500);
        assert!(signed_cents("net", -MAX_CENTS - 1).is_err());
        assert!(signed_cents("net", i64::MIN).is_err());
    }
}
