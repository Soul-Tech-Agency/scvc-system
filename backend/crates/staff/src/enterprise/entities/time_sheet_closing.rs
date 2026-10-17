use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::text::REOPEN_REASON;

pub const SIGNED_ON_MESSAGE: &str =
    "A data da assinatura deve ser depois do fim do mês e não pode ser no futuro.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSheetClosing {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    month: Month,
    signed_on: NaiveDate,
    closed_by: Uuid,
    created_at: DateTime<Utc>,
    reopening: Option<Reopening>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reopening {
    pub at: DateTime<Utc>,
    pub by: Uuid,
    pub reason: String,
}

pub struct TimeSheetClosingRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub month: NaiveDate,
    pub signed_on: NaiveDate,
    pub closed_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reopened_at: Option<DateTime<Utc>>,
    pub reopened_by: Option<Uuid>,
    pub reopen_reason: Option<String>,
}

pub struct NewClosing {
    pub company_id: Uuid,
    pub employee_id: Uuid,
    pub month: Month,
    pub signed_on: Option<NaiveDate>,
    pub closed_by: Uuid,
}

impl TimeSheetClosing {
    pub fn new(input: NewClosing, today: NaiveDate) -> Result<Self, DomainError> {
        if !input.month.has_ended(today) {
            return Err(DomainError::Rule {
                code: "month_not_ended",
                message: "O mês ainda não terminou.".to_string(),
            });
        }
        let signed_on = input
            .signed_on
            .filter(|signed_on| *signed_on >= input.month.last_day() && *signed_on <= today)
            .ok_or_else(|| DomainError::Invalid {
                field: "signed_on",
                message: SIGNED_ON_MESSAGE.to_string(),
            })?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: input.company_id,
            employee_id: input.employee_id,
            month: input.month,
            signed_on,
            closed_by: input.closed_by,
            created_at: Utc::now(),
            reopening: None,
        })
    }

    pub fn restore(record: TimeSheetClosingRecord) -> Result<Self, DomainError> {
        let reopening = match (record.reopened_at, record.reopened_by, record.reopen_reason) {
            (Some(at), Some(by), Some(reason)) => Some(Reopening { at, by, reason }),
            (None, None, None) => None,
            _ => {
                return Err(DomainError::Invalid {
                    field: "reopened_at",
                    message: "Reabertura incompleta.".to_string(),
                });
            }
        };
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            employee_id: record.employee_id,
            month: Month::restore(record.month)?,
            signed_on: record.signed_on,
            closed_by: record.closed_by,
            created_at: record.created_at,
            reopening,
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

    pub fn month(&self) -> Month {
        self.month
    }

    pub fn signed_on(&self) -> NaiveDate {
        self.signed_on
    }

    pub fn closed_by(&self) -> Uuid {
        self.closed_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn reopening(&self) -> Option<&Reopening> {
        self.reopening.as_ref()
    }

    #[cfg(test)]
    pub fn is_reopened(&self) -> bool {
        self.reopening.is_some()
    }

    pub fn reopen(&mut self, by: Uuid, reason: Option<&str>) -> Result<(), DomainError> {
        let reason = REOPEN_REASON.required(reason)?;
        if self.reopening.is_none() {
            self.reopening = Some(Reopening {
                at: Utc::now(),
                by,
                reason,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn closing(signed_on: Option<&str>, today: &str) -> Result<TimeSheetClosing, DomainError> {
        TimeSheetClosing::new(
            NewClosing {
                company_id: Uuid::now_v7(),
                employee_id: Uuid::now_v7(),
                month: Month::parse("2026-10").unwrap(),
                signed_on: signed_on.map(date),
                closed_by: Uuid::now_v7(),
            },
            date(today),
        )
    }

    #[test]
    fn closes_an_ended_month_signed_from_its_last_day_until_today() {
        assert!(closing(Some("2026-10-31"), "2026-11-03").is_ok());
        let closed = closing(Some("2026-11-03"), "2026-11-03").unwrap();

        assert_eq!(closed.signed_on(), date("2026-11-03"));
        assert!(!closed.is_reopened());
    }

    #[test]
    fn a_month_not_ended_is_not_closed() {
        assert!(matches!(
            closing(Some("2026-10-31"), "2026-10-31"),
            Err(DomainError::Rule {
                code: "month_not_ended",
                ..
            })
        ));
    }

    #[test]
    fn the_signature_is_not_before_the_months_end_nor_in_the_future() {
        for signed_on in [Some("2026-10-30"), Some("2026-11-04"), None] {
            assert!(matches!(
                closing(signed_on, "2026-11-03"),
                Err(DomainError::Invalid {
                    field: "signed_on",
                    ..
                })
            ));
        }
    }

    #[test]
    fn reopening_needs_a_reason() {
        let mut closed = closing(Some("2026-11-03"), "2026-11-03").unwrap();

        assert!(matches!(
            closed.reopen(Uuid::now_v7(), Some("  ")),
            Err(DomainError::Invalid {
                field: "reason",
                ..
            })
        ));
        closed
            .reopen(Uuid::now_v7(), Some(" Faltou uma saída "))
            .unwrap();

        assert_eq!(closed.reopening().unwrap().reason, "Faltou uma saída");
    }

    #[test]
    fn restore_keeps_the_reopening_fields_together() {
        let record = TimeSheetClosingRecord {
            id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            employee_id: Uuid::now_v7(),
            month: date("2026-10-01"),
            signed_on: date("2026-11-03"),
            closed_by: Uuid::now_v7(),
            created_at: Utc::now(),
            reopened_at: Some(Utc::now()),
            reopened_by: None,
            reopen_reason: None,
        };

        assert!(TimeSheetClosing::restore(record).is_err());
    }
}
