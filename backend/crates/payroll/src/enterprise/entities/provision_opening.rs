use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::OpeningKind;
use crate::enterprise::value_objects::money::cents;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvisionOpening {
    id: Uuid,
    company_id: Uuid,
    employee_id: Uuid,
    kind: OpeningKind,
    as_of: Competence,
    amount: i64,
    document_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

impl ProvisionOpening {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        company_id: Uuid,
        employee_id: Uuid,
        kind: OpeningKind,
        as_of: Competence,
        amount: i64,
        document_id: Option<Uuid>,
        created_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            employee_id,
            kind,
            as_of,
            amount: cents("amount", amount)?,
            document_id,
            created_by,
            created_at: now,
            superseded_at: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        employee_id: Uuid,
        kind: OpeningKind,
        as_of: Competence,
        amount: i64,
        document_id: Option<Uuid>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
        superseded_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            employee_id,
            kind,
            as_of,
            amount,
            document_id,
            created_by,
            created_at,
            superseded_at,
        }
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

    pub fn kind(&self) -> OpeningKind {
        self.kind
    }

    pub fn as_of(&self) -> Competence {
        self.as_of
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    pub fn document_id(&self) -> Option<Uuid> {
        self.document_id
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn superseded_at(&self) -> Option<DateTime<Utc>> {
        self.superseded_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opening_balance_is_money_without_charges() {
        let as_of = Competence::of(2026, 11).unwrap();
        let opening = ProvisionOpening::new(
            Uuid::nil(),
            Uuid::now_v7(),
            OpeningKind::VacationDue,
            as_of,
            386_667,
            None,
            Uuid::nil(),
            Utc::now(),
        )
        .unwrap();

        assert_eq!(opening.amount(), 386_667);
        assert_eq!(opening.as_of(), as_of);
        assert_eq!(opening.superseded_at(), None);
        assert!(
            ProvisionOpening::new(
                Uuid::nil(),
                Uuid::now_v7(),
                OpeningKind::VacationDue,
                as_of,
                -1,
                None,
                Uuid::nil(),
                Utc::now(),
            )
            .is_err()
        );
    }
}
