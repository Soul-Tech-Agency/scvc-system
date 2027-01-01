use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::{first_of_month, format_month};
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::paid_days::{PaidDays, invalid_days};
use crate::enterprise::value_objects::salary_line::{
    MAX_SALARY_LINES, SalaryLine, SalaryLineKind, deductions_exceed,
};
use crate::enterprise::value_objects::text::NOTES;

/// Who created the payment: a clerk, or the system for a month of an employee's scheduled
/// salary (ADR 0015), identified by the launch id `staff` sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmployeePaymentOrigin {
    Manual,
    ScheduledSalary(Uuid),
}

impl EmployeePaymentOrigin {
    pub fn kind(self) -> EmployeePaymentOriginKind {
        match self {
            Self::Manual => EmployeePaymentOriginKind::Manual,
            Self::ScheduledSalary(_) => EmployeePaymentOriginKind::ScheduledSalary,
        }
    }

    pub fn id(self) -> Option<Uuid> {
        match self {
            Self::Manual => None,
            Self::ScheduledSalary(id) => Some(id),
        }
    }

    pub fn restore(origin: &str, origin_id: Option<Uuid>) -> Result<Self, DomainError> {
        match (origin, origin_id) {
            ("manual", None) => Ok(Self::Manual),
            ("scheduled_salary", Some(id)) => Ok(Self::ScheduledSalary(id)),
            _ => Err(DomainError::Invalid {
                field: "origin",
                message: "Origem inválida.".to_string(),
            }),
        }
    }
}

/// What an advance took off the salary of its month (FOL F1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deduction {
    pub salary_id: Uuid,
    /// Less than the advance when it passes what was left of the salary.
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeePayment {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    kind: EmployeePaymentKind,
    reference_month: NaiveDate,
    amount: i64,
    days: Option<PaidDays>,
    due_on: NaiveDate,
    category_id: Uuid,
    notes: Option<String>,
    origin: EmployeePaymentOrigin,
    status: EmployeePaymentStatus,
    version: i64,
    created_at: DateTime<Utc>,
    /// The salary before its lines and the advances; `None` while it has none.
    gross_amount: Option<i64>,
    deduction: Option<Deduction>,
    /// What the accountant adds to and takes off an automatic salary (FOL F3).
    lines: Vec<SalaryLine>,
    /// What this advance passes of its month's salary comes off the next ones (#183).
    goes_on: bool,
    /// What salaries of other months took from this advance.
    parts: Vec<Deduction>,
}

pub struct EmployeePaymentDraft<'a> {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub kind: EmployeePaymentKind,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub days: Option<PaidDays>,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
    pub notes: Option<&'a str>,
    pub origin: EmployeePaymentOrigin,
}

pub struct EmployeePaymentRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub kind: EmployeePaymentKind,
    pub reference_month: NaiveDate,
    pub amount: i64,
    pub half_days: Option<i16>,
    pub due_on: NaiveDate,
    pub category_id: Uuid,
    pub notes: Option<String>,
    pub origin: String,
    pub origin_id: Option<Uuid>,
    pub status: EmployeePaymentStatus,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub gross_amount: Option<i64>,
    pub deduction: Option<Deduction>,
    pub lines: Vec<SalaryLine>,
    pub goes_on: bool,
    pub parts: Vec<Deduction>,
}

fn check(
    kind: EmployeePaymentKind,
    days: Option<PaidDays>,
    amount: i64,
) -> Result<(), DomainError> {
    if amount <= 0 {
        return Err(DomainError::Invalid {
            field: "amount",
            message: "O valor deve ser maior que zero.".to_string(),
        });
    }
    if (kind == EmployeePaymentKind::DailyWage) != days.is_some() {
        return Err(invalid_days());
    }
    Ok(())
}

impl EmployeePayment {
    pub fn new(draft: EmployeePaymentDraft<'_>) -> Result<Self, DomainError> {
        check(draft.kind, draft.days, draft.amount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            employee_id: draft.employee_id,
            kind: draft.kind,
            reference_month: first_of_month(draft.reference_month),
            amount: draft.amount,
            days: draft.days,
            due_on: draft.due_on,
            category_id: draft.category_id,
            notes: NOTES.optional(draft.notes)?,
            origin: draft.origin,
            status: EmployeePaymentStatus::Registered,
            version: 0,
            created_at: Utc::now(),
            gross_amount: None,
            deduction: None,
            lines: Vec::new(),
            goes_on: false,
            parts: Vec::new(),
        })
    }

    pub fn restore(record: EmployeePaymentRecord) -> Result<Self, DomainError> {
        let days = record.half_days.map(PaidDays::from_half_days).transpose()?;
        check(record.kind, days, record.amount)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            employee_id: record.employee_id,
            kind: record.kind,
            reference_month: record.reference_month,
            amount: record.amount,
            days,
            due_on: record.due_on,
            category_id: record.category_id,
            notes: NOTES.stored(record.notes.as_deref())?,
            origin: EmployeePaymentOrigin::restore(&record.origin, record.origin_id)?,
            status: record.status,
            version: record.version,
            created_at: record.created_at,
            gross_amount: record.gross_amount,
            deduction: record.deduction,
            lines: record.lines,
            goes_on: record.goes_on,
            parts: record.parts,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn employee_id(&self) -> Uuid {
        self.employee_id
    }

    pub fn kind(&self) -> EmployeePaymentKind {
        self.kind
    }

    pub fn reference_month(&self) -> NaiveDate {
        self.reference_month
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    /// The amount before the advances taken off it.
    pub fn gross(&self) -> i64 {
        self.gross_amount.unwrap_or(self.amount)
    }

    pub fn gross_amount(&self) -> Option<i64> {
        self.gross_amount
    }

    pub fn lines(&self) -> &[SalaryLine] {
        &self.lines
    }

    pub fn deduction(&self) -> Option<Deduction> {
        self.deduction
    }

    /// The canceled advance gives back what it took off the salary.
    pub fn undo_deduction(&mut self) {
        self.deduction = None;
    }

    pub fn goes_on(&self) -> bool {
        self.goes_on
    }

    /// Marks a new advance.
    pub fn going_on(mut self) -> Self {
        self.goes_on = true;
        self
    }

    /// What every salary took from this advance.
    pub fn takes(&self) -> impl Iterator<Item = Deduction> + '_ {
        self.deduction.into_iter().chain(self.parts.iter().copied())
    }

    /// The part of the salary of the advance's own month.
    pub fn taken_by(mut self, deduction: Option<Deduction>) -> Self {
        self.deduction = deduction;
        self
    }

    #[cfg(test)]
    pub fn replace_part(&mut self, salary_id: Uuid, amount: Option<i64>) {
        self.parts.retain(|part| part.salary_id != salary_id);
        self.parts
            .extend(amount.map(|amount| Deduction { salary_id, amount }));
    }

    pub fn is_scheduled_salary(&self) -> bool {
        self.origin.id().is_some()
    }

    pub fn days(&self) -> Option<PaidDays> {
        self.days
    }

    pub fn due_on(&self) -> NaiveDate {
        self.due_on
    }

    pub fn category_id(&self) -> Uuid {
        self.category_id
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn origin(&self) -> EmployeePaymentOrigin {
        self.origin
    }

    pub fn status(&self) -> EmployeePaymentStatus {
        self.status
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn is_canceled(&self) -> bool {
        self.status == EmployeePaymentStatus::Canceled
    }

    pub fn describe(&self) -> String {
        let label = format!(
            "{} {}",
            self.kind.payable_label(),
            format_month(self.reference_month)
        );
        match self.days {
            Some(days) => format!("{label} ({})", days.describe()),
            None => label,
        }
    }

    pub fn cancel(&mut self) -> Result<(), DomainError> {
        if self.is_canceled() {
            return Err(DomainError::Invalid {
                field: "status",
                message: "Este pagamento já foi cancelado.".to_string(),
            });
        }
        self.status = EmployeePaymentStatus::Canceled;
        Ok(())
    }

    /// Replaces the lines of the salary; [`Self::change_scheduled_salary_amount`] comes next.
    /// Refused when the deductions, with the whole of the `advances`, leave less than one cent.
    pub fn set_lines(
        &mut self,
        lines: Vec<SalaryLine>,
        gross: i64,
        advances: &[EmployeePayment],
    ) -> Result<(), DomainError> {
        if lines.iter().filter(|line| !line.is_repeating()).count() > MAX_SALARY_LINES {
            return Err(DomainError::Invalid {
                field: "lines",
                message: format!("Informe no máximo {MAX_SALARY_LINES} linhas."),
            });
        }
        let taken: i64 = advances.iter().map(|advance| advance.amount).sum();
        let left = gross + lines.iter().map(SalaryLine::signed).sum::<i64>() - taken;
        if left < 1
            && lines
                .iter()
                .any(|line| line.kind() == SalaryLineKind::Deduct)
        {
            return Err(deductions_exceed(1 - left));
        }
        self.lines = lines;
        Ok(())
    }

    /// The lines with their rates over `gross`, and what they leave of it, at least one cent.
    pub fn with_lines(&self, gross: i64) -> Result<(Vec<SalaryLine>, i64), DomainError> {
        let lines = self
            .lines
            .iter()
            .map(|line| line.for_gross(gross))
            .collect::<Result<Vec<_>, _>>()?;
        let left = gross + lines.iter().map(SalaryLine::signed).sum::<i64>();
        if left < 1 {
            return Err(deductions_exceed(1 - left));
        }
        Ok((lines, left))
    }

    /// The amount of a registered scheduled-salary payment from its gross (a raise, ADR 0015
    /// C1-S3), its lines (FOL F3 and F5) and the month's advances taken off it, in their order
    /// (FOL F1). At least one cent is left to pay: what an advance passes of it isn't deducted. A
    /// manual payment never changes amount.
    pub fn change_scheduled_salary_amount(
        &mut self,
        gross: i64,
        advances: &mut [EmployeePayment],
    ) -> Result<(), DomainError> {
        if !self.is_scheduled_salary() || self.is_canceled() {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "Só o valor de um salário lançado automaticamente pode mudar.".to_string(),
            });
        }
        check(self.kind, self.days, gross)?;
        let (lines, mut left) = self.with_lines(gross)?;
        for advance in advances {
            let amount = advance.amount.min(left - 1);
            left -= amount;
            advance.deduction = Some(Deduction {
                salary_id: self.id,
                amount,
            });
        }
        self.lines = lines;
        self.gross_amount = Some(gross);
        self.leave(left);
        Ok(())
    }

    /// What is left to pay of a scheduled salary, over the gross it has.
    pub fn leave(&mut self, left: i64) {
        let gross = self.gross();
        self.gross_amount = (left != gross || !self.lines.is_empty()).then_some(gross);
        self.amount = left;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn draft(
        kind: EmployeePaymentKind,
        days: Option<&str>,
        amount: i64,
    ) -> EmployeePaymentDraft<'static> {
        EmployeePaymentDraft {
            company_id: Uuid::now_v7(),
            employee_id: Uuid::now_v7(),
            kind,
            reference_month: date("2026-09-17"),
            amount,
            days: days.map(|text| PaidDays::from_days(text.parse().unwrap()).unwrap()),
            due_on: date("2026-10-05"),
            category_id: Uuid::now_v7(),
            notes: Some("  pago no balcão "),
            origin: EmployeePaymentOrigin::Manual,
        }
    }

    #[test]
    fn a_salary_is_described_by_its_kind_and_month() {
        let payment =
            EmployeePayment::new(draft(EmployeePaymentKind::Salary, None, 250_000)).unwrap();

        assert_eq!(payment.describe(), "Salário 09/2026");
        assert_eq!(payment.reference_month(), date("2026-09-01"));
        assert_eq!(payment.notes(), Some("pago no balcão"));
        assert_eq!(payment.status(), EmployeePaymentStatus::Registered);
    }

    #[test]
    fn a_daily_wage_names_its_days() {
        let payment =
            EmployeePayment::new(draft(EmployeePaymentKind::DailyWage, Some("4.5"), 45_000))
                .unwrap();

        assert_eq!(payment.describe(), "Diárias 09/2026 (4,5 dias)");
        assert_eq!(payment.days().unwrap().half_days(), 9);
    }

    #[test]
    fn only_a_daily_wage_has_days_and_it_always_has_them() {
        for (kind, days) in [
            (EmployeePaymentKind::DailyWage, None),
            (EmployeePaymentKind::Salary, Some("2")),
        ] {
            assert!(matches!(
                EmployeePayment::new(draft(kind, days, 10_000)),
                Err(DomainError::Invalid { field: "days", .. })
            ));
        }
    }

    #[test]
    fn the_amount_is_above_zero() {
        for amount in [0, -1] {
            assert!(matches!(
                EmployeePayment::new(draft(EmployeePaymentKind::Bonus, None, amount)),
                Err(DomainError::Invalid {
                    field: "amount",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_payment_is_canceled_once() {
        let mut payment =
            EmployeePayment::new(draft(EmployeePaymentKind::Advance, None, 50_000)).unwrap();

        payment.cancel().unwrap();

        assert!(payment.is_canceled());
        assert!(matches!(
            payment.cancel(),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
    }

    #[test]
    fn only_a_registered_scheduled_salary_changes_amount() {
        let draft = |origin| EmployeePaymentDraft {
            company_id: Uuid::now_v7(),
            employee_id: Uuid::now_v7(),
            kind: EmployeePaymentKind::Salary,
            reference_month: date("2026-11-01"),
            amount: 250_000,
            days: None,
            due_on: date("2026-11-07"),
            category_id: Uuid::now_v7(),
            notes: None,
            origin,
        };
        let mut scheduled = EmployeePayment::new(draft(EmployeePaymentOrigin::ScheduledSalary(
            Uuid::now_v7(),
        )))
        .unwrap();
        scheduled
            .change_scheduled_salary_amount(380_000, &mut [])
            .unwrap();
        assert_eq!(scheduled.amount(), 380_000);
        assert!(
            scheduled
                .change_scheduled_salary_amount(0, &mut [])
                .is_err()
        );
        assert_eq!(scheduled.amount(), 380_000);

        let mut manual = EmployeePayment::new(draft(EmployeePaymentOrigin::Manual)).unwrap();
        assert!(
            manual
                .change_scheduled_salary_amount(380_000, &mut [])
                .is_err()
        );
        assert_eq!(manual.amount(), 250_000);

        scheduled.cancel().unwrap();
        assert!(
            scheduled
                .change_scheduled_salary_amount(400_000, &mut [])
                .is_err()
        );
    }

    #[test]
    fn advances_come_off_the_gross_and_never_leave_less_than_a_cent() {
        let advance = |amount| {
            EmployeePayment::new(draft(EmployeePaymentKind::Advance, None, amount)).unwrap()
        };
        let mut salary = EmployeePayment::new(EmployeePaymentDraft {
            origin: EmployeePaymentOrigin::ScheduledSalary(Uuid::now_v7()),
            ..draft(EmployeePaymentKind::Salary, None, 300_000)
        })
        .unwrap();
        let taken = |advances: &[EmployeePayment]| -> Vec<i64> {
            advances
                .iter()
                .map(|advance| advance.deduction().unwrap().amount)
                .collect()
        };

        let mut advances = [advance(50_000), advance(20_000)];
        salary
            .change_scheduled_salary_amount(300_000, &mut advances)
            .unwrap();
        assert_eq!((salary.amount(), salary.gross()), (230_000, 300_000));
        assert_eq!(taken(&advances), [50_000, 20_000]);

        salary
            .change_scheduled_salary_amount(60_000, &mut advances)
            .unwrap();
        assert_eq!((salary.amount(), salary.gross()), (1, 60_000));
        assert_eq!(taken(&advances), [50_000, 9_999]);

        salary
            .change_scheduled_salary_amount(300_000, &mut [])
            .unwrap();
        assert_eq!((salary.amount(), salary.gross_amount()), (300_000, None));
    }

    #[test]
    fn the_lines_change_what_is_paid_and_leave_at_least_a_cent() {
        let line = |name: &str, kind, amount| SalaryLine::new(name, kind, amount, None).unwrap();
        let mut salary = EmployeePayment::new(EmployeePaymentDraft {
            origin: EmployeePaymentOrigin::ScheduledSalary(Uuid::now_v7()),
            ..draft(EmployeePaymentKind::Salary, None, 300_000)
        })
        .unwrap();
        let mut advances =
            [EmployeePayment::new(draft(EmployeePaymentKind::Advance, None, 50_000)).unwrap()];

        salary
            .set_lines(
                vec![
                    line("INSS", SalaryLineKind::Deduct, 25_000),
                    line("Hora extra", SalaryLineKind::Add, 10_000),
                ],
                300_000,
                &advances,
            )
            .unwrap();
        salary
            .change_scheduled_salary_amount(300_000, &mut advances)
            .unwrap();
        assert_eq!((salary.amount(), salary.gross()), (235_000, 300_000));

        let refused = salary
            .set_lines(
                vec![line("Desconto", SalaryLineKind::Deduct, 260_000)],
                300_000,
                &advances,
            )
            .unwrap_err();
        assert_eq!(refused.to_string(), deductions_exceed(10_001).to_string());
        assert_eq!(salary.lines().len(), 2);

        let refused = salary
            .change_scheduled_salary_amount(15_000, &mut advances)
            .unwrap_err();
        assert_eq!(refused.to_string(), deductions_exceed(1).to_string());
    }

    #[test]
    fn restores_long_notes_and_refuses_longer_ones() {
        let saved =
            EmployeePayment::new(draft(EmployeePaymentKind::Salary, None, 250_000)).unwrap();
        let long = "é".repeat(10_000);

        let restored = EmployeePayment::restore(EmployeePaymentRecord {
            id: saved.id,
            company_id: saved.company_id,
            employee_id: saved.employee_id,
            kind: saved.kind,
            reference_month: saved.reference_month,
            amount: saved.amount,
            half_days: None,
            due_on: saved.due_on,
            category_id: saved.category_id,
            notes: Some(long.clone()),
            origin: "manual".to_string(),
            origin_id: None,
            status: saved.status,
            version: saved.version,
            created_at: saved.created_at,
            gross_amount: saved.gross_amount,
            deduction: saved.deduction,
            lines: saved.lines.clone(),
            goes_on: false,
            parts: Vec::new(),
        })
        .unwrap();

        assert_eq!(restored.notes(), Some(long.as_str()));
        let too_long = "é".repeat(10_001);
        let written = EmployeePaymentDraft {
            notes: Some(&too_long),
            ..draft(EmployeePaymentKind::Salary, None, 250_000)
        };
        assert!(EmployeePayment::new(written).is_err());
    }
}
