use chrono::{Datelike, Months, NaiveDate};
use uuid::Uuid;

use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::calendar::{first_of_month, format_month};
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthlyWithholding {
    id: Uuid,
    company_id: Uuid,
    tax_id: Uuid,
    month: NaiveDate,
    payee_id: Uuid,
    due_on: NaiveDate,
}

pub struct MonthlyWithholdingRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub tax_id: Uuid,
    pub month: NaiveDate,
    pub payee_id: Uuid,
    pub due_on: NaiveDate,
}

pub fn due_date(month: NaiveDate, due_day: i16) -> NaiveDate {
    let next = first_of_month(month)
        .checked_add_months(Months::new(1))
        .unwrap_or(month);
    let mut day = u32::try_from(due_day.clamp(1, 31)).unwrap_or(1);
    loop {
        if let Some(date) = next.with_day(day) {
            return date;
        }
        if day <= 1 {
            return next;
        }
        day -= 1;
    }
}

pub fn adjusted_due_date(
    month: NaiveDate,
    due_day: i16,
    adjustment: DueDayAdjustment,
) -> NaiveDate {
    let due = due_date(month, due_day);
    adjustment.apply(due, first_of_month(due))
}

pub fn describe(tax_name: &str, month: NaiveDate) -> String {
    format!("{tax_name} retido em {}", format_month(month))
}

/// What tells a guide of a month from its first one, in its description.
pub fn guide_suffix(number: usize) -> String {
    if number > 1 {
        format!(" (guia {number})")
    } else {
        String::new()
    }
}

/// One of a month's payables to the government (guias).
#[derive(Debug, Clone)]
pub struct MonthGuide {
    pub title: Title,
    /// What reversals took from it: in the title's `settled`, and no payment.
    pub reversed: i64,
}

impl MonthGuide {
    pub fn paid(&self) -> i64 {
        self.title.settled() - self.reversed
    }

    pub fn in_force(&self) -> i64 {
        self.title.amount() - self.reversed
    }

    fn has_payment(&self) -> bool {
        self.paid() != 0 || self.title.is_reimbursed()
    }

    /// Whether what enters its month opens another guide: with any payment, while `second_guide`.
    pub fn is_followed(&self, second_guide: bool) -> bool {
        second_guide && self.has_payment()
    }

    /// Whether what leaves it is a reversal: with nothing paid, always while `active`, and after its
    /// first one even when it no longer is (AC-48).
    pub fn loses_by_reversal(&self, active: bool) -> bool {
        (active || self.reversed > 0) && !self.has_payment()
    }

    /// The same for a move between months: `forced`, by the owner, what leaves one with a payment is
    /// a reversal too, of what it still owes (G-3).
    pub fn moves_by_reversal(&self, active: bool, forced: bool) -> bool {
        self.loses_by_reversal(active)
            || (forced && (active || self.reversed > 0) && !self.title.is_reimbursed())
    }

    /// Whether `value` can leave it: by a reversal, all it still has.
    pub fn can_lose(&self, value: i64, active: bool) -> bool {
        if self.loses_by_reversal(active) {
            return value <= self.title.open_amount();
        }
        self.title.can_adjust(-value)
    }

    /// How much its title changes to have `withheld` in force, never less than was paid.
    pub fn delta_to(&self, withheld: i64) -> i64 {
        withheld.max(self.paid()) - self.in_force()
    }
}

/// The guide of a month that receives, of its guides from the first to the newest: the newest in
/// force with nothing paid or, without one, the newest in force, unless it
/// [`MonthGuide::is_followed`] by another.
pub fn receiving_guide(guides: &[MonthGuide]) -> Option<&MonthGuide> {
    let in_force = || {
        guides
            .iter()
            .rev()
            .filter(|guide| !guide.title.is_reversed())
    };
    in_force()
        .find(|guide| !guide.has_payment())
        .or_else(|| in_force().next())
}

impl MonthlyWithholding {
    pub fn new(tax: &WithholdingTax, month: NaiveDate) -> Self {
        let month = first_of_month(month);
        Self {
            id: Uuid::now_v7(),
            company_id: tax.company_id(),
            tax_id: tax.id(),
            month,
            payee_id: tax.payee_id(),
            due_on: adjusted_due_date(month, tax.due_day(), tax.due_day_adjustment()),
        }
    }

    pub fn restore(record: MonthlyWithholdingRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            tax_id: record.tax_id,
            month: record.month,
            payee_id: record.payee_id,
            due_on: record.due_on,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn tax_id(&self) -> Uuid {
        self.tax_id
    }

    pub fn month(&self) -> NaiveDate {
        self.month
    }

    pub fn payee_id(&self) -> Uuid {
        self.payee_id
    }

    pub fn due_on(&self) -> NaiveDate {
        self.due_on
    }

    pub fn due_on_for(&self, tax: &WithholdingTax) -> NaiveDate {
        adjusted_due_date(self.month, tax.due_day(), tax.due_day_adjustment())
    }

    pub fn set_due_on(&mut self, due_on: NaiveDate) {
        self.due_on = due_on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::title::{Installment, TitleRecord};
    use crate::enterprise::entities::withholding_tax::WithholdingTaxDraft;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn guide(amount: i64, paid: i64, reversed: i64, retired: bool) -> MonthGuide {
        let due_on = date("2026-12-18");
        MonthGuide {
            title: Title::restore(TitleRecord {
                id: Uuid::now_v7(),
                company_id: Uuid::nil(),
                kind: TitleKind::Payable,
                partner_id: Some(Uuid::now_v7()),
                description: "Funrural retido em 11/2026".to_string(),
                category_id: Uuid::now_v7(),
                origin: TitleOrigin::MonthlyWithholding(Uuid::nil()),
                planting_id: None,
                machine_id: None,
                purchase_request_id: None,
                fiscal_invoice_id: None,
                installments: vec![
                    Installment::restore(1, due_on, amount, paid + reversed, None).unwrap(),
                ],
                version: 1,
                created_at: chrono::Utc::now(),
                deleted_at: None,
                origin_seq: 1,
                reversed_by_offset_id: retired.then(Uuid::now_v7),
            })
            .unwrap(),
            reversed,
        }
    }

    #[test]
    fn a_new_amount_goes_to_the_newest_guide_in_force_with_nothing_paid() {
        let paid = || guide(48_900, 48_900, 0, false);
        let one_cent = || guide(48_900, 1, 0, false);
        let open = || guide(48_900, 0, 0, false);
        let reduced = || guide(48_900, 0, 16_300, false);
        let retired = || guide(48_900, 0, 48_900, true);
        for (guides, expected) in [
            (vec![], None),
            (vec![retired()], None),
            (vec![paid()], Some(0)),
            (vec![paid(), retired()], Some(0)),
            (vec![paid(), one_cent()], Some(1)),
            (vec![paid(), reduced()], Some(1)),
            (vec![reduced(), one_cent()], Some(0)),
            (vec![open(), open(), retired()], Some(1)),
        ] {
            let found = receiving_guide(&guides).map(|guide| guide.title.id());

            assert_eq!(found, expected.map(|index: usize| guides[index].title.id()));
        }
    }

    #[test]
    fn only_a_guide_with_a_payment_is_followed_by_another_and_only_with_the_switch_on() {
        for (guide, second_guide, followed) in [
            (guide(48_900, 1, 0, false), true, true),
            (guide(48_900, 48_900, 0, false), true, true),
            (guide(48_900, 0, 0, false), true, false),
            (guide(48_900, 0, 16_300, false), true, false),
            (guide(48_900, 48_900, 0, false), false, false),
        ] {
            assert_eq!(guide.is_followed(second_guide), followed);
        }
    }

    #[test]
    fn a_guide_with_nothing_paid_loses_all_it_has_and_a_paid_one_only_what_it_owes() {
        for (guide, value, active, can) in [
            (guide(48_900, 0, 16_300, false), 32_600, true, true),
            (guide(48_900, 0, 16_300, false), 32_601, true, false),
            (guide(48_900, 0, 16_300, false), 32_600, false, true),
            (guide(48_900, 0, 16_300, false), 32_601, false, false),
            (guide(48_900, 0, 0, false), 16_300, false, true),
            (guide(48_900, 20_000, 0, false), 16_300, true, true),
            (guide(48_900, 20_000, 0, false), 32_600, true, false),
        ] {
            assert_eq!(guide.can_lose(value, active), can);
        }
    }

    #[test]
    fn a_guide_changes_to_what_is_withheld_never_below_what_was_paid() {
        for (guide, withheld, delta) in [
            (guide(48_900, 0, 0, false), 32_600, -16_300),
            (guide(48_900, 0, 16_300, false), 32_600, 0),
            (guide(48_900, 0, 16_300, false), 52_160, 19_560),
            (guide(48_900, 0, 16_300, false), 0, -32_600),
            (guide(48_900, 20_000, 16_300, false), 10_000, -12_600),
        ] {
            assert_eq!(guide.delta_to(withheld), delta);
        }
    }

    fn tax(due_day: i16) -> WithholdingTax {
        adjusted_tax(due_day, DueDayAdjustment::default())
    }

    fn adjusted_tax(due_day: i16, due_day_adjustment: DueDayAdjustment) -> WithholdingTax {
        WithholdingTax::new(WithholdingTaxDraft {
            company_id: Uuid::now_v7(),
            name: "Funrural",
            rate: WithholdingRate::new(163).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: Uuid::now_v7(),
            due_day,
            due_day_adjustment,
        })
        .unwrap()
    }

    fn due_on(due_day: i16, adjustment: DueDayAdjustment, competence: &str) -> NaiveDate {
        MonthlyWithholding::new(&adjusted_tax(due_day, adjustment), date(competence)).due_on()
    }

    const NONE: DueDayAdjustment = DueDayAdjustment::None;
    const PREVIOUS: DueDayAdjustment = DueDayAdjustment::PreviousBusinessDay;

    #[test]
    fn funrural_for_december_is_due_on_january_20th_of_the_next_year() {
        for adjustment in [NONE, PREVIOUS] {
            assert_eq!(due_on(20, adjustment, "2026-12-01"), date("2027-01-20"));
        }
    }

    #[test]
    fn funrural_due_on_a_national_holiday_moves_to_the_previous_business_day() {
        assert_eq!(due_on(20, PREVIOUS, "2026-10-01"), date("2026-11-19"));
    }

    #[test]
    fn funrural_due_on_carnival_or_corpus_christi_moves_to_the_previous_business_day() {
        assert_eq!(due_on(9, PREVIOUS, "2027-01-01"), date("2027-02-05"));
        assert_eq!(due_on(27, PREVIOUS, "2027-04-01"), date("2027-05-26"));
        assert_eq!(due_on(31, PREVIOUS, "2026-11-01"), date("2026-12-31"));
    }

    #[test]
    fn a_due_day_the_month_lacks_is_its_last_day_then_moved_to_a_business_day() {
        assert_eq!(due_on(31, PREVIOUS, "2027-03-01"), date("2027-04-30"));
        assert_eq!(due_on(31, NONE, "2027-03-01"), date("2027-04-30"));
        assert_eq!(due_on(31, PREVIOUS, "2027-01-01"), date("2027-02-26"));
        assert_eq!(due_on(31, NONE, "2027-01-01"), date("2027-02-28"));
    }

    #[test]
    fn a_due_date_never_falls_in_its_competence_month_and_moves_to_the_next_business_day() {
        assert_eq!(due_on(1, PREVIOUS, "2026-12-01"), date("2027-01-04"));
        assert_eq!(due_on(1, NONE, "2026-12-01"), date("2027-01-01"));
    }

    #[test]
    fn a_leap_february_carnival_tuesday_moves_back_to_the_friday_before() {
        assert_eq!(due_on(31, PREVIOUS, "2028-01-01"), date("2028-02-25"));
        assert_eq!(due_on(31, NONE, "2028-01-01"), date("2028-02-29"));
    }

    #[test]
    fn a_due_day_on_good_friday_moves_to_the_thursday_before() {
        assert_eq!(due_on(26, PREVIOUS, "2027-02-01"), date("2027-03-25"));
        assert_eq!(due_on(26, NONE, "2027-02-01"), date("2027-03-26"));
    }

    #[test]
    fn the_20th_of_november_is_a_holiday_only_from_2024() {
        assert_eq!(due_on(20, PREVIOUS, "2023-10-01"), date("2023-11-20"));
        assert_eq!(due_on(20, PREVIOUS, "2024-10-01"), date("2024-11-19"));
    }

    #[test]
    fn christmas_moves_to_the_day_before() {
        assert_eq!(due_on(25, PREVIOUS, "2026-11-01"), date("2026-12-24"));
        assert_eq!(due_on(25, NONE, "2026-11-01"), date("2026-12-25"));
    }

    #[test]
    fn every_due_day_of_every_month_lands_on_a_banking_day_in_the_month_after_its_competence() {
        for year in 2024..=2031 {
            for month_number in 1..=12 {
                let competence = NaiveDate::from_ymd_opt(year, month_number, 1).unwrap();
                let next = first_of_month(due_date(competence, 1));
                for due_day in 1..=31 {
                    let base = due_date(competence, due_day);
                    let due = adjusted_due_date(competence, due_day, PREVIOUS);
                    let context = format!("{competence} day {due_day}: {due}");
                    assert!(due >= next, "{context}");
                    assert!(
                        crate::enterprise::value_objects::due_day_adjustment::is_banking_day(due),
                        "{context}"
                    );
                    let banking = |day: &NaiveDate| {
                        crate::enterprise::value_objects::due_day_adjustment::is_banking_day(*day)
                    };
                    if due <= base {
                        assert!(
                            due.iter_days()
                                .skip(1)
                                .take_while(|day| *day <= base)
                                .all(|day| !banking(&day)),
                            "{context}"
                        );
                    } else {
                        assert!(
                            next.iter_days()
                                .take_while(|day| *day <= base)
                                .all(|day| !banking(&day)),
                            "{context}"
                        );
                    }
                    assert_eq!(
                        adjusted_due_date(competence, due_day, NONE),
                        base,
                        "{context}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_month_recalculated_for_a_new_setting_takes_the_date_the_rule_gives() {
        let tax = adjusted_tax(20, PREVIOUS);
        let mut month = MonthlyWithholding::new(&tax, date("2026-11-01"));
        let none = adjusted_tax(20, NONE);

        month.set_due_on(month.due_on_for(&none));

        assert_eq!(month.due_on(), date("2026-12-20"));
        assert_eq!(month.due_on_for(&tax), date("2026-12-18"));
    }

    #[test]
    fn the_month_of_a_purchase_is_due_on_the_tax_day_of_the_next_month() {
        let tax = tax(20);
        let month = MonthlyWithholding::new(&tax, date("2026-03-10"));

        assert_eq!(month.month(), date("2026-03-01"));
        assert_eq!(month.due_on(), date("2026-04-20"));
        assert_eq!(month.payee_id(), tax.payee_id());
        assert_eq!(month.tax_id(), tax.id());
        assert_eq!(
            MonthlyWithholding::new(&tax, date("2026-12-31")).due_on(),
            date("2027-01-20")
        );
    }

    #[test]
    fn a_day_the_next_month_lacks_is_its_last_day() {
        assert_eq!(due_date(date("2026-02-01"), 31), date("2026-03-31"));
        assert_eq!(due_date(date("2026-03-01"), 31), date("2026-04-30"));
        assert_eq!(due_date(date("2026-01-01"), 30), date("2026-02-28"));
        assert_eq!(due_date(date("2028-01-01"), 31), date("2028-02-29"));
    }

    #[test]
    fn the_payable_is_described_with_the_tax_and_the_month() {
        assert_eq!(
            describe("Funrural", date("2026-03-01")),
            "Funrural retido em 03/2026"
        );
    }
}
