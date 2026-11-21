use shared_kernel::DomainError;
use uuid::Uuid;

use super::non_negative;

pub(crate) const DEFAULT_WITHDRAWAL_MARKUP: i64 = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    company_id: Uuid,
    withdrawal_markup_per_sack: i64,
    drying_cleaning_fee_per_sack: Option<i64>,
}

impl Settings {
    pub(crate) fn default_for(company_id: Uuid) -> Self {
        Self {
            company_id,
            withdrawal_markup_per_sack: DEFAULT_WITHDRAWAL_MARKUP,
            drying_cleaning_fee_per_sack: None,
        }
    }

    pub(crate) fn restore(
        company_id: Uuid,
        withdrawal_markup_per_sack: i64,
        drying_cleaning_fee_per_sack: Option<i64>,
    ) -> Result<Self, DomainError> {
        let mut settings = Self::default_for(company_id);
        settings.update(withdrawal_markup_per_sack, drying_cleaning_fee_per_sack)?;
        Ok(settings)
    }

    pub(crate) fn update(
        &mut self,
        withdrawal_markup_per_sack: i64,
        drying_cleaning_fee_per_sack: Option<i64>,
    ) -> Result<(), DomainError> {
        self.withdrawal_markup_per_sack =
            non_negative("withdrawal_markup_per_sack", withdrawal_markup_per_sack)?;
        self.drying_cleaning_fee_per_sack = drying_cleaning_fee_per_sack
            .map(|fee| non_negative("drying_cleaning_fee_per_sack", fee))
            .transpose()?;
        Ok(())
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn withdrawal_markup_per_sack(&self) -> i64 {
        self.withdrawal_markup_per_sack
    }

    pub(crate) fn drying_cleaning_fee_per_sack(&self) -> Option<i64> {
        self.drying_cleaning_fee_per_sack
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_the_markup_and_no_fee() {
        let settings = Settings::default_for(Uuid::now_v7());
        assert_eq!(settings.withdrawal_markup_per_sack(), 1000);
        assert_eq!(settings.drying_cleaning_fee_per_sack(), None);
    }

    #[test]
    fn refuses_negative_values() {
        let mut settings = Settings::default_for(Uuid::now_v7());
        assert!(settings.update(-1, None).is_err());
        assert!(settings.update(0, Some(-1)).is_err());
        assert!(settings.update(0, Some(250)).is_ok());
        assert_eq!(settings.drying_cleaning_fee_per_sack(), Some(250));
    }
}
