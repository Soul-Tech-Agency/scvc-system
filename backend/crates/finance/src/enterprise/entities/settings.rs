use chrono::NaiveDate;
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::payment_terms::add_business_days;

pub const DEFAULT_WITHDRAWAL_MARKUP_PER_SACK: i64 = 1_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    company_id: Uuid,
    withdrawal_markup_per_sack: i64,
    drying_cleaning_fee_per_sack: Option<i64>,
    shareholder_ids: Vec<Uuid>,
    buyer_payment_business_days: Option<i32>,
    producer_payment_business_days: Option<i32>,
    shortfall_charge_term_business_days: Option<i32>,
    shareholder_withdrawals_fee_free: bool,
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

fn check_days(field: &'static str, value: Option<i32>) -> Result<Option<i32>, DomainError> {
    if value.is_some_and(|days| !(0..=365).contains(&days)) {
        return Err(DomainError::Invalid {
            field,
            message: "Informe de 0 a 365 dias úteis.".to_string(),
        });
    }
    Ok(value)
}

/// A term counts from the later of the operation and its price, so no bill starts overdue. Without
/// one, the bill is due on the operation's own day.
fn due_by(days: Option<i32>, on: NaiveDate, priced_on: NaiveDate) -> NaiveDate {
    match days {
        Some(days) if days > 0 => add_business_days(on.max(priced_on), days),
        _ => on,
    }
}

impl Settings {
    pub fn defaults(company_id: Uuid) -> Self {
        Self {
            company_id,
            withdrawal_markup_per_sack: DEFAULT_WITHDRAWAL_MARKUP_PER_SACK,
            drying_cleaning_fee_per_sack: None,
            shareholder_ids: Vec::new(),
            buyer_payment_business_days: None,
            producer_payment_business_days: None,
            shortfall_charge_term_business_days: None,
            shareholder_withdrawals_fee_free: false,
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

    pub fn shareholder_ids(&self) -> &[Uuid] {
        &self.shareholder_ids
    }

    pub fn buyer_payment_business_days(&self) -> Option<i32> {
        self.buyer_payment_business_days
    }

    pub fn producer_payment_business_days(&self) -> Option<i32> {
        self.producer_payment_business_days
    }

    /// When the receivable of a sale without a contract is due (FIN-02), by the buyer's term.
    pub fn sale_due(&self, sold_on: NaiveDate, priced_on: NaiveDate) -> NaiveDate {
        due_by(self.buyer_payment_business_days, sold_on, priced_on)
    }

    /// When the payable of a purchase without a contract is due (FIN-02), by the producer's term.
    pub fn purchase_due(&self, purchased_on: NaiveDate, priced_on: NaiveDate) -> NaiveDate {
        due_by(self.producer_payment_business_days, purchased_on, priced_on)
    }

    pub fn shortfall_charge_term_business_days(&self) -> Option<i32> {
        self.shortfall_charge_term_business_days
    }

    pub fn shareholder_withdrawals_fee_free(&self) -> bool {
        self.shareholder_withdrawals_fee_free
    }

    /// A shareholder never pays the withdrawal fee by default; the old switch decides nothing.
    pub fn exempts_shareholder(&self, partner_id: Uuid) -> bool {
        self.shareholder_ids.contains(&partner_id)
    }

    pub fn set_shareholder_withdrawals_fee_free(&mut self, on: bool) {
        self.shareholder_withdrawals_fee_free = on;
    }

    pub fn is_house(&self, owner_id: Option<Uuid>) -> bool {
        owner_id.is_none_or(|id| self.shareholder_ids.contains(&id))
    }

    pub fn set_shareholders(&mut self, mut ids: Vec<Uuid>) {
        ids.sort();
        ids.dedup();
        self.shareholder_ids = ids;
    }

    pub fn set_buyer_payment_days(&mut self, days: Option<i32>) -> Result<(), DomainError> {
        self.buyer_payment_business_days = check_days("buyer_payment_business_days", days)?;
        Ok(())
    }

    pub fn set_producer_payment_days(&mut self, days: Option<i32>) -> Result<(), DomainError> {
        self.producer_payment_business_days = check_days("producer_payment_business_days", days)?;
        Ok(())
    }

    pub fn set_shortfall_charge_term(&mut self, days: Option<i32>) -> Result<(), DomainError> {
        self.shortfall_charge_term_business_days =
            check_days("shortfall_charge_term_business_days", days)?;
        Ok(())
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
    fn the_shortfall_charge_term_takes_0_to_365_business_days_or_none() {
        let mut settings = Settings::defaults(Uuid::now_v7());

        for days in [-1, 366] {
            assert!(matches!(
                settings.set_shortfall_charge_term(Some(days)),
                Err(DomainError::Invalid {
                    field: "shortfall_charge_term_business_days",
                    ..
                })
            ));
        }
        settings.set_shortfall_charge_term(Some(5)).unwrap();
        assert_eq!(settings.shortfall_charge_term_business_days(), Some(5));
        settings.set_shortfall_charge_term(None).unwrap();
        assert_eq!(settings.shortfall_charge_term_business_days(), None);
    }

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

    #[test]
    fn the_shareholders_keep_each_id_once_and_with_the_company_are_the_house() {
        let mut settings = Settings::defaults(Uuid::now_v7());
        let (magno, clovito, joao) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());

        settings.set_shareholders(vec![magno, clovito, magno]);

        assert_eq!(settings.shareholder_ids().len(), 2);
        assert!(settings.is_house(None));
        assert!(settings.is_house(Some(magno)));
        assert!(settings.is_house(Some(clovito)));
        assert!(!settings.is_house(Some(joao)));
    }

    #[test]
    fn only_a_shareholder_is_exempt_whatever_the_old_switch_says() {
        let mut settings = Settings::defaults(Uuid::now_v7());
        let (magno, joao) = (Uuid::now_v7(), Uuid::now_v7());
        settings.set_shareholders(vec![magno]);

        for on in [false, true] {
            settings.set_shareholder_withdrawals_fee_free(on);
            assert!(settings.exempts_shareholder(magno));
            assert!(!settings.exempts_shareholder(joao));
        }
    }

    #[test]
    fn a_payment_term_is_from_0_to_365_business_days_or_unset() {
        let mut settings = Settings::defaults(Uuid::now_v7());

        assert!(settings.set_buyer_payment_days(Some(0)).is_ok());
        assert!(settings.set_producer_payment_days(Some(365)).is_ok());
        assert!(matches!(
            settings.set_buyer_payment_days(Some(-1)),
            Err(DomainError::Invalid {
                field: "buyer_payment_business_days",
                ..
            })
        ));
        assert!(matches!(
            settings.set_producer_payment_days(Some(366)),
            Err(DomainError::Invalid {
                field: "producer_payment_business_days",
                ..
            })
        ));
        assert_eq!(settings.producer_payment_business_days(), Some(365));
        settings.set_producer_payment_days(None).unwrap();
        assert_eq!(settings.producer_payment_business_days(), None);
    }

    #[test]
    fn each_term_counts_business_days_from_the_operation_and_no_term_keeps_its_day() {
        let day = |day: u32| NaiveDate::from_ymd_opt(2026, 4, day).unwrap();
        let mut settings = Settings::defaults(Uuid::now_v7());
        assert_eq!(settings.sale_due(day(18), day(18)), day(18));
        assert_eq!(settings.purchase_due(day(18), day(18)), day(18));

        settings.set_buyer_payment_days(Some(0)).unwrap();
        settings.set_producer_payment_days(Some(5)).unwrap();
        assert_eq!(settings.sale_due(day(18), day(18)), day(18));
        assert_eq!(settings.purchase_due(day(16), day(16)), day(24));

        settings.set_buyer_payment_days(Some(1)).unwrap();
        assert_eq!(settings.sale_due(day(20), day(20)), day(22));
    }

    #[test]
    fn a_price_agreed_later_moves_the_start_of_the_term_and_never_the_day_without_one() {
        let day = |day: u32| NaiveDate::from_ymd_opt(2026, 3, day).unwrap();
        let mut settings = Settings::defaults(Uuid::now_v7());
        assert_eq!(settings.sale_due(day(2), day(20)), day(2));
        assert_eq!(settings.purchase_due(day(2), day(20)), day(2));

        settings.set_buyer_payment_days(Some(5)).unwrap();
        settings.set_producer_payment_days(Some(5)).unwrap();
        assert_eq!(settings.sale_due(day(2), day(20)), day(27));
        assert_eq!(settings.purchase_due(day(2), day(20)), day(27));
        assert_eq!(settings.purchase_due(day(2), day(1)), day(9));

        settings.set_buyer_payment_days(Some(0)).unwrap();
        assert_eq!(settings.sale_due(day(2), day(20)), day(2));
    }
}
