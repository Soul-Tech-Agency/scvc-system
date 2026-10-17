use chrono::{Datelike, Months, NaiveDate};
use uuid::Uuid;

use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::calendar::{first_of_month, format_month};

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

pub fn describe(tax_name: &str, month: NaiveDate) -> String {
    format!("{tax_name} retido em {}", format_month(month))
}

impl MonthlyWithholding {
    pub fn new(tax: &WithholdingTax, purchased_on: NaiveDate) -> Self {
        let month = first_of_month(purchased_on);
        Self {
            id: Uuid::now_v7(),
            company_id: tax.company_id(),
            tax_id: tax.id(),
            month,
            payee_id: tax.payee_id(),
            due_on: due_date(month, tax.due_day()),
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
        WithholdingTax::new(WithholdingTaxDraft {
            company_id: Uuid::now_v7(),
            name: "Funrural",
            rate: WithholdingRate::new(163).unwrap(),
            withheld_by_default: true,
            active: true,
            payee_id: Uuid::now_v7(),
            due_day,
        })
        .unwrap()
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
