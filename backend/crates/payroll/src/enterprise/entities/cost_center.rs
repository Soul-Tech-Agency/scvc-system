use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::cost_center_name::CostCenterName;
use crate::enterprise::value_objects::kinds::{CostCenterKind, CostCenterSystemKey};

pub const ADMINISTRATIVE_NAME: &str = "Administrativo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostCenter {
    id: Uuid,
    company_id: Uuid,
    kind: CostCenterKind,
    name: CostCenterName,
    field_id: Option<Uuid>,
    system_key: Option<CostCenterSystemKey>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl CostCenter {
    pub fn new(
        company_id: Uuid,
        kind: CostCenterKind,
        name: &str,
        field_id: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if (kind == CostCenterKind::Field) != field_id.is_some() {
            return Err(DomainError::Invalid {
                field: "field_id",
                message: "Um centro de custo de talhão aponta para um talhão, e só ele."
                    .to_string(),
            });
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            kind,
            name: CostCenterName::new(name)?,
            field_id,
            system_key: None,
            version: 1,
            created_at: now,
            deleted_at: None,
        })
    }

    pub fn administrative(company_id: Uuid, now: DateTime<Utc>) -> Self {
        let name = CostCenterName::restore(
            ADMINISTRATIVE_NAME.to_string(),
            CostCenterName::key(ADMINISTRATIVE_NAME),
        );
        Self {
            id: Uuid::now_v7(),
            company_id,
            kind: CostCenterKind::Administrative,
            name,
            field_id: None,
            system_key: Some(CostCenterSystemKey::Administrative),
            version: 1,
            created_at: now,
            deleted_at: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        kind: CostCenterKind,
        name: CostCenterName,
        field_id: Option<Uuid>,
        system_key: Option<CostCenterSystemKey>,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            kind,
            name,
            field_id,
            system_key,
            version,
            created_at,
            deleted_at,
        }
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = CostCenterName::new(name)?;
        Ok(())
    }

    pub fn remove(&mut self, at: DateTime<Utc>) {
        self.deleted_at = Some(at);
    }

    pub fn mark_saved(&mut self) {
        self.version += 1;
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn kind(&self) -> CostCenterKind {
        self.kind
    }

    pub fn name(&self) -> &CostCenterName {
        &self.name
    }

    pub fn field_id(&self) -> Option<Uuid> {
        self.field_id
    }

    pub fn system_key(&self) -> Option<CostCenterSystemKey> {
        self.system_key
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_cost_center_needs_its_field_and_only_it_has_one() {
        assert!(
            CostCenter::new(
                Uuid::nil(),
                CostCenterKind::Field,
                "Talhão 1",
                None,
                Utc::now()
            )
            .is_err()
        );
        assert!(
            CostCenter::new(
                Uuid::nil(),
                CostCenterKind::Silo,
                "Silo 3",
                Some(Uuid::now_v7()),
                Utc::now()
            )
            .is_err()
        );
        let field = Uuid::now_v7();
        let talhao = CostCenter::new(
            Uuid::nil(),
            CostCenterKind::Field,
            "Talhão 1",
            Some(field),
            Utc::now(),
        )
        .unwrap();
        assert_eq!(talhao.field_id(), Some(field));
        assert_eq!(talhao.name().key_str(), "talhao 1");
    }

    #[test]
    fn the_administrative_center_carries_the_system_key() {
        let administrative = CostCenter::administrative(Uuid::nil(), Utc::now());

        assert_eq!(administrative.name().as_str(), "Administrativo");
        assert_eq!(administrative.name().key_str(), "administrativo");
        assert_eq!(administrative.kind(), CostCenterKind::Administrative);
        assert_eq!(
            administrative.system_key(),
            Some(CostCenterSystemKey::Administrative)
        );
    }

    #[test]
    fn renaming_recomputes_the_key() {
        let mut machine = CostCenter::new(
            Uuid::nil(),
            CostCenterKind::Machine,
            "Colheitadeira",
            None,
            Utc::now(),
        )
        .unwrap();

        machine.rename("  COLHEITADEIRA  JD S680 ").unwrap();

        assert_eq!(machine.name().as_str(), "COLHEITADEIRA JD S680");
        assert_eq!(machine.name().key_str(), "colheitadeira jd s680");
        assert!(machine.rename("").is_err());
    }
}
