use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::UNMARK_REASON;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmarking {
    pub by: Uuid,
    pub at: DateTime<Utc>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderBillMark {
    id: Uuid,
    company_id: Uuid,
    title_id: Uuid,
    partner_id: Uuid,
    marked_by: Uuid,
    marked_at: DateTime<Utc>,
    unmarking: Option<Unmarking>,
}

pub struct ShareholderBillMarkRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub title_id: Uuid,
    pub partner_id: Uuid,
    pub marked_by: Uuid,
    pub marked_at: DateTime<Utc>,
    pub unmarking: Option<Unmarking>,
}

impl ShareholderBillMark {
    pub fn new(company_id: Uuid, title_id: Uuid, partner_id: Uuid, marked_by: Uuid) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            title_id,
            partner_id,
            marked_by,
            marked_at: Utc::now(),
            unmarking: None,
        }
    }

    pub fn restore(record: ShareholderBillMarkRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            title_id: record.title_id,
            partner_id: record.partner_id,
            marked_by: record.marked_by,
            marked_at: record.marked_at,
            unmarking: record.unmarking,
        }
    }

    pub fn unmark(&mut self, by: Uuid, reason: &str) -> Result<(), DomainError> {
        let reason = UNMARK_REASON.required(reason)?;
        if !self.is_live() {
            return Err(DomainError::Rule {
                code: "shareholder_bill_already_unmarked",
                message: "Esta marcação já foi desfeita.".to_string(),
            });
        }
        self.unmarking = Some(Unmarking {
            by,
            at: Utc::now(),
            reason,
        });
        Ok(())
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn title_id(&self) -> Uuid {
        self.title_id
    }

    pub fn partner_id(&self) -> Uuid {
        self.partner_id
    }

    pub fn marked_by(&self) -> Uuid {
        self.marked_by
    }

    pub fn marked_at(&self) -> DateTime<Utc> {
        self.marked_at
    }

    pub fn unmarking(&self) -> Option<&Unmarking> {
        self.unmarking.as_ref()
    }

    pub fn is_live(&self) -> bool {
        self.unmarking.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark() -> ShareholderBillMark {
        ShareholderBillMark::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        )
    }

    fn invalid_reason(result: Result<(), DomainError>) -> Option<String> {
        match result {
            Err(DomainError::Invalid {
                field: "reason",
                message,
            }) => Some(message),
            _ => None,
        }
    }

    #[test]
    fn a_new_mark_is_live() {
        assert!(mark().is_live());
    }

    #[test]
    fn unmarking_keeps_who_and_the_trimmed_reason() {
        let mut mark = mark();
        let by = Uuid::now_v7();

        mark.unmark(by, "  Conta era da empresa ").unwrap();

        let unmarking = mark.unmarking().unwrap();
        assert!(!mark.is_live());
        assert_eq!(unmarking.by, by);
        assert_eq!(unmarking.reason, "Conta era da empresa");
    }

    #[test]
    fn unmarking_needs_a_reason() {
        let mut mark = mark();

        assert_eq!(
            invalid_reason(mark.unmark(Uuid::now_v7(), "   ")).as_deref(),
            Some("Informe o motivo para desmarcar.")
        );
        assert!(mark.is_live());
    }

    #[test]
    fn the_reason_has_at_most_two_hundred_characters_and_no_control_character() {
        let mut mark = mark();

        assert!(invalid_reason(mark.unmark(Uuid::now_v7(), &"a".repeat(201))).is_some());
        assert!(invalid_reason(mark.unmark(Uuid::now_v7(), "linha\numa")).is_some());
        assert!(mark.unmark(Uuid::now_v7(), &"a".repeat(200)).is_ok());
    }

    #[test]
    fn an_unmarked_mark_cannot_be_unmarked_again() {
        let mut mark = mark();
        mark.unmark(Uuid::now_v7(), "Engano").unwrap();

        assert!(matches!(
            mark.unmark(Uuid::now_v7(), "De novo"),
            Err(DomainError::Rule {
                code: "shareholder_bill_already_unmarked",
                ..
            })
        ));
    }
}
