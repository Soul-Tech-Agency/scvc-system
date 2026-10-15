use shared_kernel::DomainError;
use uuid::Uuid;

pub const DEFAULT_WITHDRAWAL_MARKUP_PER_SACK: i64 = 1_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    company_id: Uuid,
    withdrawal_markup_per_sack: i64,
    drying_cleaning_fee_per_sack: Option<i64>,
}

fn check(field: &'static str, value: i64) -> Result<(), DomainError> {
    if value < 0 {
        return Err(DomainError::Invalid {
            field,
            message: "O valor não pode ser negativo.".to_string(),
        });
    }
    Ok(())
}

impl Settings {
    pub fn defaults(company_id: Uuid) -> Self {
        Self {
            company_id,
            withdrawal_markup_per_sack: DEFAULT_WITHDRAWAL_MARKUP_PER_SACK,
            drying_cleaning_fee_per_sack: None,
        }
    }

    pub fn restore(
        company_id: Uuid,
        withdrawal_markup_per_sack: i64,
        drying_cleaning_fee_per_sack: Option<i64>,
    ) -> Result<Self, DomainError> {
        let mut settings = Self::defaults(company_id);
        settings.set_withdrawal_markup(withdrawal_markup_per_sack)?;
        if let Some(fee) = drying_cleaning_fee_per_sack {
            settings.set_drying_cleaning_fee(fee)?;
        }
        Ok(settings)
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn withdrawal_markup_per_sack(&self) -> i64 {
        self.withdrawal_markup_per_sack
    }

    pub fn drying_cleaning_fee_per_sack(&self) -> Option<i64> {
        self.drying_cleaning_fee_per_sack
    }

    pub fn set_withdrawal_markup(&mut self, value: i64) -> Result<(), DomainError> {
        check("withdrawal_markup_per_sack", value)?;
        self.withdrawal_markup_per_sack = value;
        Ok(())
    }

    pub fn set_drying_cleaning_fee(&mut self, value: i64) -> Result<(), DomainError> {
        check("drying_cleaning_fee_per_sack", value)?;
        self.drying_cleaning_fee_per_sack = Some(value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_ten_reais_of_markup_and_no_fee() {
        let settings = Settings::defaults(Uuid::now_v7());

        assert_eq!(settings.withdrawal_markup_per_sack(), 1_000);
        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }

    #[test]
    fn values_are_never_negative() {
        let mut settings = Settings::defaults(Uuid::now_v7());

        assert!(settings.set_withdrawal_markup(0).is_ok());
        assert!(settings.set_drying_cleaning_fee(0).is_ok());
        assert!(matches!(
            settings.set_withdrawal_markup(-1),
            Err(DomainError::Invalid {
                field: "withdrawal_markup_per_sack",
                ..
            })
        ));
        assert!(matches!(
            settings.set_drying_cleaning_fee(-1),
            Err(DomainError::Invalid {
                field: "drying_cleaning_fee_per_sack",
                ..
            })
        ));
    }
}
