//! What a raise leaves unpaid in months already settled at the old amount (#74 S3, AC-47).
//! Pure: the use case reads finance's registered `Salário` payments before the transaction.

use crate::enterprise::value_objects::month::Month;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentOrigin {
    /// Registered by a clerk.
    Manual,
    /// The scheduled salary's own launch.
    Scheduled,
}

/// One registered `Salário` payment of the employee, from finance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidSalary {
    pub reference_month: Month,
    pub origin: PaymentOrigin,
    pub amount: i64,
    pub has_settlement: bool,
}

/// A reference month already paid for less than the new amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidMonth {
    pub reference_month: Month,
    /// `None` when several salaries exist for the month.
    pub paid_amount: Option<i64>,
    /// Cents, above zero; `None` when several salaries exist for the month.
    pub missing_amount: Option<i64>,
    pub several_salaries: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaidAtOldAmount {
    /// Oldest first.
    pub months: Vec<PaidMonth>,
    pub total_missing: i64,
}

/// The reference months from `start` on that were paid for less than `new_amount` gives for
/// each (AC-47): the admission month is proportional.
///
/// - The salary of a month is the automatic launch's total when it has a settlement, else the
///   sum of the manual payments.
/// - A month with both an automatic payment and a manual one is listed as `several_salaries`,
///   with no amounts.
/// - An automatic launch with no settlement is being changed by the raise and is not listed.
/// - A month is listed only when `new_amount` is above what was paid.
pub fn paid_at_old_amount(
    payments: &[PaidSalary],
    start: Month,
    new_amount: impl Fn(Month) -> i64,
) -> Option<PaidAtOldAmount> {
    let mut months: Vec<Month> = payments
        .iter()
        .map(|payment| payment.reference_month)
        .filter(|month| *month >= start)
        .collect();
    months.sort();
    months.dedup();
    let mut listed = Vec::new();
    for month in months {
        let of_month: Vec<&PaidSalary> = payments
            .iter()
            .filter(|payment| payment.reference_month == month)
            .collect();
        let scheduled = of_month
            .iter()
            .any(|payment| payment.origin == PaymentOrigin::Scheduled);
        let manual = of_month
            .iter()
            .any(|payment| payment.origin == PaymentOrigin::Manual);
        if scheduled && manual {
            listed.push(PaidMonth {
                reference_month: month,
                paid_amount: None,
                missing_amount: None,
                several_salaries: true,
            });
            continue;
        }
        if scheduled && !of_month.iter().any(|payment| payment.has_settlement) {
            continue;
        }
        let paid: i64 = of_month.iter().map(|payment| payment.amount).sum();
        let missing = new_amount(month) - paid;
        if missing > 0 {
            listed.push(PaidMonth {
                reference_month: month,
                paid_amount: Some(paid),
                missing_amount: Some(missing),
                several_salaries: false,
            });
        }
    }
    if listed.is_empty() {
        return None;
    }
    let total_missing = listed.iter().filter_map(|month| month.missing_amount).sum();
    Some(PaidAtOldAmount {
        months: listed,
        total_missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month(text: &str) -> Month {
        Month::parse(text).unwrap()
    }

    fn paid(reference: &str, origin: PaymentOrigin, amount: i64, settled: bool) -> PaidSalary {
        PaidSalary {
            reference_month: month(reference),
            origin,
            amount,
            has_settlement: settled,
        }
    }

    /// AC-47's example: two months paid at 1.000,00, the new amount 1.200,00.
    #[test]
    fn two_months_paid_at_the_old_amount_total_what_is_missing() {
        let payments = [
            paid("2026-10", PaymentOrigin::Manual, 100_000, false),
            paid("2026-11", PaymentOrigin::Scheduled, 100_000, true),
        ];

        let list = paid_at_old_amount(&payments, month("2026-10"), |_| 120_000).unwrap();

        assert_eq!(list.months.len(), 2);
        assert_eq!(list.months[0].missing_amount, Some(20_000));
        assert_eq!(list.months[1].paid_amount, Some(100_000));
        assert_eq!(list.total_missing, 40_000);
    }

    #[test]
    fn a_month_with_an_automatic_and_a_manual_salary_asks_for_a_check() {
        let payments = [
            paid("2026-10", PaymentOrigin::Scheduled, 100_000, true),
            paid("2026-10", PaymentOrigin::Manual, 50_000, false),
        ];

        let list = paid_at_old_amount(&payments, month("2026-10"), |_| 120_000).unwrap();

        assert_eq!(list.months.len(), 1);
        assert!(list.months[0].several_salaries);
        assert_eq!(
            (list.months[0].paid_amount, list.months[0].missing_amount),
            (None, None)
        );
        assert_eq!(list.total_missing, 0, "only the non-null amounts add up");
    }

    #[test]
    fn an_automatic_launch_without_a_settlement_is_being_changed_and_not_listed() {
        let payments = [paid("2026-11", PaymentOrigin::Scheduled, 100_000, false)];

        assert_eq!(
            paid_at_old_amount(&payments, month("2026-10"), |_| 120_000),
            None
        );
    }

    #[test]
    fn a_decrease_or_an_equal_amount_lists_nothing() {
        let payments = [paid("2026-10", PaymentOrigin::Manual, 100_000, false)];

        assert_eq!(
            paid_at_old_amount(&payments, month("2026-10"), |_| 90_000),
            None
        );
        assert_eq!(
            paid_at_old_amount(&payments, month("2026-10"), |_| 100_000),
            None
        );
    }

    #[test]
    fn months_before_the_start_are_left_out_and_manual_payments_add_up() {
        let payments = [
            paid("2026-09", PaymentOrigin::Manual, 100_000, false),
            paid("2026-10", PaymentOrigin::Manual, 60_000, false),
            paid("2026-10", PaymentOrigin::Manual, 30_000, false),
        ];

        let list = paid_at_old_amount(&payments, month("2026-10"), |_| 120_000).unwrap();

        assert_eq!(list.months.len(), 1);
        assert_eq!(list.months[0].paid_amount, Some(90_000));
        assert_eq!(list.total_missing, 30_000);
    }
}
