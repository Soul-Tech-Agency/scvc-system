use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::scale_review::ReviewGates;
use crate::enterprise::value_objects::text::NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scale {
    id: Uuid,
    company_id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    auto_resolve_since: Option<DateTime<Utc>>,
    presence_first_accepted_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct ScaleRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub responsible_user_id: Uuid,
    pub auto_resolve_since: Option<DateTime<Utc>>,
    pub presence_first_accepted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Scale {
    pub fn new(
        company_id: Uuid,
        name: &str,
        responsible_user_id: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: NAME.required(name)?,
            responsible_user_id,
            auto_resolve_since: None,
            presence_first_accepted_at: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ScaleRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            responsible_user_id: record.responsible_user_id,
            auto_resolve_since: record.auto_resolve_since,
            presence_first_accepted_at: record.presence_first_accepted_at,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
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

    pub fn responsible_user_id(&self) -> Uuid {
        self.responsible_user_id
    }

    pub fn review_gates(&self) -> ReviewGates {
        ReviewGates {
            auto_resolve_since: self.auto_resolve_since,
            first_accepted_at: self.presence_first_accepted_at,
        }
    }

    #[cfg(test)]
    pub fn presence_first_accepted_at(&self) -> Option<DateTime<Utc>> {
        self.presence_first_accepted_at
    }

    #[cfg(test)]
    pub fn accept_first_presence_for_test(&mut self, at: DateTime<Utc>) {
        self.presence_first_accepted_at.get_or_insert(at);
    }

    #[cfg(test)]
    pub fn turn_auto_resolve_on_for_test(&mut self, since: DateTime<Utc>) {
        self.auto_resolve_since = Some(since);
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = NAME.required(name)?;
        Ok(())
    }

    pub fn change_responsible(&mut self, responsible_user_id: Uuid) {
        self.responsible_user_id = responsible_user_id;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_scale_has_a_trimmed_name_and_is_not_removed() {
        let scale = Scale::new(Uuid::now_v7(), "  Balança da matriz ", Uuid::now_v7()).unwrap();

        assert_eq!(scale.name(), "Balança da matriz");
        assert!(!scale.is_removed());
    }

    #[test]
    fn requires_a_name() {
        assert!(matches!(
            Scale::new(Uuid::now_v7(), " ", Uuid::now_v7()),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn removing_twice_keeps_the_first_time() {
        let mut scale = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();
        scale.remove();
        let removed_at = scale.deleted_at();
        scale.remove();

        assert!(scale.is_removed());
        assert_eq!(scale.deleted_at(), removed_at);
    }
}
