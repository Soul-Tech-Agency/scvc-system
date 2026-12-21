use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::scale_review::{AUTO_REVERSAL_WINDOW, ReviewGates};
use crate::enterprise::value_objects::text::NAME;
use crate::enterprise::value_objects::weights::moment;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleKind {
    Scale,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scale {
    id: Uuid,
    company_id: Uuid,
    kind: ScaleKind,
    name: String,
    responsible_user_id: Uuid,
    auto_resolve_since: Option<DateTime<Utc>>,
    auto_resolve_enabled_by_user_id: Option<Uuid>,
    auto_cap_notified_at: Option<DateTime<Utc>>,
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
    pub auto_resolve_enabled_by_user_id: Option<Uuid>,
    pub auto_cap_notified_at: Option<DateTime<Utc>>,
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
            kind: ScaleKind::Scale,
            name: NAME.required(name)?,
            responsible_user_id,
            auto_resolve_since: None,
            auto_resolve_enabled_by_user_id: None,
            auto_cap_notified_at: None,
            presence_first_accepted_at: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: ScaleRecord) -> Result<Self, DomainError> {
        if record.auto_resolve_since.is_some() != record.auto_resolve_enabled_by_user_id.is_some() {
            return Err(DomainError::Invalid {
                field: "auto_resolve_enabled_by_user_id",
                message: "Estorno automático sem quem o ligou.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            kind: ScaleKind::Scale,
            name: NAME.required(&record.name)?,
            responsible_user_id: record.responsible_user_id,
            auto_resolve_since: record.auto_resolve_since,
            auto_resolve_enabled_by_user_id: record.auto_resolve_enabled_by_user_id,
            auto_cap_notified_at: record.auto_cap_notified_at,
            presence_first_accepted_at: record.presence_first_accepted_at,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn new_manual(company_id: Uuid, responsible_user_id: Uuid) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            kind: ScaleKind::Manual,
            name: String::new(),
            responsible_user_id,
            auto_resolve_since: None,
            auto_resolve_enabled_by_user_id: None,
            auto_cap_notified_at: None,
            presence_first_accepted_at: None,
            created_at: moment(Utc::now()),
            deleted_at: None,
        }
    }

    pub fn restore_manual(
        id: Uuid,
        company_id: Uuid,
        responsible_user_id: Uuid,
        created_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            kind: ScaleKind::Manual,
            name: String::new(),
            responsible_user_id,
            auto_resolve_since: None,
            auto_resolve_enabled_by_user_id: None,
            auto_cap_notified_at: None,
            presence_first_accepted_at: None,
            created_at,
            deleted_at: None,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn kind(&self) -> ScaleKind {
        self.kind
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

    pub fn auto_resolve_since(&self) -> Option<DateTime<Utc>> {
        self.auto_resolve_since
    }

    pub fn auto_resolve_enabled_by_user_id(&self) -> Option<Uuid> {
        self.auto_resolve_enabled_by_user_id
    }

    pub fn turn_auto_reversal(&mut self, enabled: bool, user_id: Uuid, now: DateTime<Utc>) -> bool {
        match (enabled, self.auto_resolve_since.is_some()) {
            (true, false) => {
                self.auto_resolve_since = Some(moment(now));
                self.auto_resolve_enabled_by_user_id = Some(user_id);
                true
            }
            (false, true) => {
                self.auto_resolve_since = None;
                self.auto_resolve_enabled_by_user_id = None;
                true
            }
            _ => false,
        }
    }

    pub fn auto_reversal_covers(&self, detected_at: DateTime<Utc>) -> bool {
        self.deleted_at.is_none()
            && self
                .auto_resolve_since
                .is_some_and(|since| since <= detected_at)
    }

    pub fn cap_notice_due(&self, now: DateTime<Utc>) -> bool {
        self.auto_cap_notified_at
            .is_none_or(|at| at <= now - AUTO_REVERSAL_WINDOW)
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
        self.auto_resolve_enabled_by_user_id = Some(Uuid::now_v7());
    }

    #[cfg(test)]
    pub fn notice_cap_for_test(&mut self, at: DateTime<Utc>) {
        self.auto_cap_notified_at = Some(at);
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
    fn turning_automatic_reversal_on_starts_now_by_the_user_and_off_clears_both() {
        let mut scale = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();
        let owner = Uuid::now_v7();
        let now = Utc::now();

        assert!(scale.turn_auto_reversal(true, owner, now));
        assert_eq!(scale.auto_resolve_since(), Some(moment(now)));
        assert_eq!(scale.auto_resolve_enabled_by_user_id(), Some(owner));
        assert!(!scale.turn_auto_reversal(true, Uuid::now_v7(), now + chrono::Duration::hours(1)));
        assert_eq!(scale.auto_resolve_since(), Some(moment(now)));

        assert!(scale.turn_auto_reversal(false, owner, now));
        assert_eq!(scale.auto_resolve_since(), None);
        assert_eq!(scale.auto_resolve_enabled_by_user_id(), None);
        assert!(!scale.turn_auto_reversal(false, owner, now));
    }

    #[test]
    fn automatic_reversal_covers_only_what_was_detected_since_it_was_last_turned_on() {
        let mut scale = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();
        let detected = Utc::now() - chrono::Duration::hours(1);
        assert!(!scale.auto_reversal_covers(detected));

        scale.turn_auto_reversal(true, Uuid::now_v7(), detected - chrono::Duration::hours(1));
        assert!(scale.auto_reversal_covers(detected));

        scale.turn_auto_reversal(false, Uuid::now_v7(), Utc::now());
        scale.turn_auto_reversal(true, Uuid::now_v7(), Utc::now());
        assert!(!scale.auto_reversal_covers(detected));

        let mut removed = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();
        removed.turn_auto_reversal(true, Uuid::now_v7(), detected - chrono::Duration::hours(1));
        removed.remove();
        assert!(!removed.auto_reversal_covers(detected));
    }

    #[test]
    fn the_owners_are_told_of_the_cap_at_most_once_in_24_hours() {
        let mut scale = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();
        let now = Utc::now();
        assert!(scale.cap_notice_due(now));

        scale.notice_cap_for_test(now - chrono::Duration::hours(23));
        assert!(!scale.cap_notice_due(now));
        scale.notice_cap_for_test(now - chrono::Duration::hours(24));
        assert!(scale.cap_notice_due(now));
    }

    #[test]
    fn a_scale_from_the_routes_is_physical() {
        let scale = Scale::new(Uuid::now_v7(), "Balança", Uuid::now_v7()).unwrap();

        assert_eq!(scale.kind(), ScaleKind::Scale);
    }

    #[test]
    fn the_manual_scale_loads_with_an_empty_name() {
        let created_at = Utc::now();
        let scale =
            Scale::restore_manual(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7(), created_at);

        assert_eq!(scale.kind(), ScaleKind::Manual);
        assert_eq!(scale.name(), "");
        assert_eq!(scale.deleted_at(), None);
        assert_eq!(
            Scale::new_manual(Uuid::now_v7(), Uuid::now_v7()).kind(),
            ScaleKind::Manual
        );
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
