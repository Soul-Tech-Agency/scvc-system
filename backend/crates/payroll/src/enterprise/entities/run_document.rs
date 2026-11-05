use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::charge_profile::Stamp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDocument {
    id: Uuid,
    company_id: Uuid,
    run_id: Uuid,
    document_id: Uuid,
    attached_by: Uuid,
    attached_at: DateTime<Utc>,
    detached: Option<Stamp>,
}

impl RunDocument {
    pub fn new(
        company_id: Uuid,
        run_id: Uuid,
        document_id: Uuid,
        attached_by: Uuid,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            run_id,
            document_id,
            attached_by,
            attached_at: now,
            detached: None,
        }
    }

    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        run_id: Uuid,
        document_id: Uuid,
        attached_by: Uuid,
        attached_at: DateTime<Utc>,
        detached: Option<Stamp>,
    ) -> Self {
        Self {
            id,
            company_id,
            run_id,
            document_id,
            attached_by,
            attached_at,
            detached,
        }
    }

    pub fn detach(&mut self, by: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        if self.detached.is_some() {
            return Err(DomainError::Rule {
                code: "document_detached",
                message: "Este arquivo já foi retirado da folha.".to_string(),
            });
        }
        self.detached = Some(Stamp { at, by });
        Ok(())
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn run_id(&self) -> Uuid {
        self.run_id
    }

    pub fn document_id(&self) -> Uuid {
        self.document_id
    }

    pub fn attached_by(&self) -> Uuid {
        self.attached_by
    }

    pub fn attached_at(&self) -> DateTime<Utc> {
        self.attached_at
    }

    pub fn detached(&self) -> Option<Stamp> {
        self.detached
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_detached_once() {
        let mut link = RunDocument::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            Utc::now(),
        );

        link.detach(Uuid::now_v7(), Utc::now()).unwrap();

        assert!(link.detached().is_some());
        assert!(link.detach(Uuid::now_v7(), Utc::now()).is_err());
    }
}
