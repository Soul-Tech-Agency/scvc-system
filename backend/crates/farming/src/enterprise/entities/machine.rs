use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::machine_kind::MachineKind;
use crate::enterprise::value_objects::text::{MACHINE_IDENTIFICATION, MACHINE_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Machine {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: MachineKind,
    identification: Option<String>,
    active: bool,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct MachineRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub kind: MachineKind,
    pub identification: Option<String>,
    pub active: bool,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

impl Machine {
    pub fn new(
        company_id: Uuid,
        name: &str,
        kind: MachineKind,
        identification: Option<&str>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: MACHINE_NAME.required(name)?,
            kind,
            identification: MACHINE_IDENTIFICATION.optional(identification)?,
            active: true,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: MachineRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: MACHINE_NAME.required(&record.name)?,
            kind: record.kind,
            identification: MACHINE_IDENTIFICATION.optional(record.identification.as_deref())?,
            active: record.active,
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

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> MachineKind {
        self.kind
    }

    pub fn identification(&self) -> Option<&str> {
        self.identification.as_deref()
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = MACHINE_NAME.required(name)?;
        Ok(())
    }

    pub fn change_kind(&mut self, kind: MachineKind) {
        self.kind = kind;
    }

    pub fn change_identification(
        &mut self,
        identification: Option<&str>,
    ) -> Result<(), DomainError> {
        self.identification = MACHINE_IDENTIFICATION.optional(identification)?;
        Ok(())
    }

    pub fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_trims_the_texts_starts_active_and_only_the_name_is_required() {
        let company_id = Uuid::now_v7();
        let tractor = Machine::new(
            company_id,
            " Trator azul ",
            MachineKind::Tractor,
            Some(" ABC1D23 "),
        )
        .unwrap();
        let blank = Machine::new(company_id, "Grade", MachineKind::Other, Some("  ")).unwrap();

        assert_eq!(tractor.name(), "Trator azul");
        assert_eq!(tractor.identification(), Some("ABC1D23"));
        assert!(tractor.is_active());
        assert_eq!(blank.identification(), None);
        assert!(matches!(
            Machine::new(company_id, " ", MachineKind::Tractor, None),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert!(matches!(
            Machine::new(company_id, "A", MachineKind::Tractor, Some("a\nb")),
            Err(DomainError::Invalid {
                field: "identification",
                ..
            })
        ));
    }
}
