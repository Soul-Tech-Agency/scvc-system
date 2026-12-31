use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::{first_of_month, format_month};
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_origin_kind::EmployeePaymentOriginKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::paid_days::{PaidDays, invalid_days};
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
            notes: NOTES.optional(record.notes.as_deref())?,
            origin: EmployeePaymentOrigin::restore(&record.origin, record.origin_id)?,
            status: record.status,
            version: record.version,
            created_at: record.created_at,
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

    /// The amount of a registered scheduled-salary payment after a raise (ADR 0015 C1-S3). A
    /// manual payment never changes amount.
    pub fn change_scheduled_salary_amount(&mut self, amount: i64) -> Result<(), DomainError> {
        if self.origin.id().is_none() || self.is_canceled() {
            return Err(DomainError::Invalid {
                field: "amount",
                message: "Só o valor de um salário lançado automaticamente pode mudar.".to_string(),
            });
        }
        check(self.kind, self.days, amount)?;
        self.amount = amount;
        Ok(())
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
        scheduled.change_scheduled_salary_amount(380_000).unwrap();
        assert_eq!(scheduled.amount(), 380_000);
        assert!(scheduled.change_scheduled_salary_amount(0).is_err());
        assert_eq!(scheduled.amount(), 380_000);

        let mut manual = EmployeePayment::new(draft(EmployeePaymentOrigin::Manual)).unwrap();
        assert!(manual.change_scheduled_salary_amount(380_000).is_err());
        assert_eq!(manual.amount(), 250_000);

        scheduled.cancel().unwrap();
        assert!(scheduled.change_scheduled_salary_amount(400_000).is_err());
    }
}
