use chrono::{Datelike, Months, NaiveDate};
use uuid::Uuid;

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
    use crate::enterprise::entities::withholding_tax::WithholdingTaxDraft;
    use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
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
