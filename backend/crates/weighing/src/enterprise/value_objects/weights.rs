use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn moment(value: DateTime<Utc>) -> DateTime<Utc> {
    value.trunc_subsecs(6)
}

pub fn check_weights(tare_weight_kg: i32, gross_weight_kg: i32) -> Result<(), DomainError> {
    if tare_weight_kg <= 0 {
        return Err(invalid("tare_weight_kg", "A tara deve ser maior que zero."));
    }
    if gross_weight_kg < tare_weight_kg {
        return Err(invalid(
            "gross_weight_kg",
            "O peso bruto não pode ser menor que a tara.",
        ));
    }
    Ok(())
}

pub fn check_weighings(
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
) -> Result<(), DomainError> {
    if second_weighing_at < first_weighing_at {
        return Err(invalid(
            "second_weighing_at",
            "A 2ª pesagem não pode ser antes da 1ª.",
        ));
    }
    Ok(())
}

pub fn check_discount_weight(weight_kg: i32) -> Result<(), DomainError> {
    if weight_kg < 0 {
        return Err(invalid(
            "discounts.weight_kg",
            "O peso descontado não pode ser negativo.",
        ));
    }
    Ok(())
}

pub fn check_discount_total(net_weight_kg: i32, total_kg: i64) -> Result<(), DomainError> {
    if total_kg > i64::from(net_weight_kg) {
        return Err(invalid(
            "discounts",
            "Os descontos somam mais que o peso líquido. Confira os pesos.",
        ));
    }
    Ok(())
}

pub fn repeated_discount() -> DomainError {
    invalid(
        "discounts",
        "O ticket tem o mesmo desconto mais de uma vez.",
    )
}

pub fn repeated_participant() -> DomainError {
    invalid(
        "participants",
        "O ticket tem mais de um participante com o mesmo papel.",
    )
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn the_tare_is_above_zero_and_the_gross_not_below_it() {
        assert!(check_weights(1, 1).is_ok());
        assert!(matches!(
            check_weights(0, 10),
            Err(DomainError::Invalid {
                field: "tare_weight_kg",
                ..
            })
        ));
        assert!(matches!(
            check_weights(10, 9),
            Err(DomainError::Invalid {
                field: "gross_weight_kg",
                ..
            })
        ));
    }

    #[test]
    fn the_second_weighing_may_be_the_first_but_not_before_it() {
        let now = Utc::now();

        assert!(check_weighings(now, now).is_ok());
        assert!(matches!(
            check_weighings(now, now - Duration::seconds(1)),
            Err(DomainError::Invalid {
                field: "second_weighing_at",
                ..
            })
        ));
    }

    #[test]
    fn the_discounts_may_reach_the_net_weight_but_not_pass_it() {
        assert!(check_discount_total(100, 100).is_ok());
        assert!(matches!(
            check_discount_total(100, 101),
            Err(DomainError::Invalid {
                field: "discounts",
                ..
            })
        ));
        assert!(check_discount_weight(-1).is_err());
    }

    #[test]
    fn moments_keep_microseconds_as_the_database_does() {
        let value: DateTime<Utc> = "2026-10-13T17:20:00.123456789Z".parse().unwrap();

        assert_eq!(
            moment(value),
            "2026-10-13T17:20:00.123456Z"
                .parse::<DateTime<Utc>>()
                .unwrap()
        );
    }
}
