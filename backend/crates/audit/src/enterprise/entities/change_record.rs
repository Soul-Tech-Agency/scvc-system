use std::fmt;

use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{ANONYMIZED, MASKED, PurgedSubject, anonymized_month};
use crate::enterprise::value_objects::{ActorKind, SubjectKind};

#[derive(Clone, PartialEq)]
pub(crate) struct ChangeRecord {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor_kind: ActorKind,
    actor_id: Option<Uuid>,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<serde_json::Value>,
    after: Option<serde_json::Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    other_company_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

pub(crate) struct ChangeRecordFields {
    pub(crate) id: Uuid,
    pub(crate) request_id: Option<Uuid>,
    pub(crate) company_id: Option<Uuid>,
    pub(crate) actor_kind: ActorKind,
    pub(crate) actor_id: Option<Uuid>,
    pub(crate) action: String,
    pub(crate) entity: String,
    pub(crate) entity_id: Uuid,
    pub(crate) before: Option<serde_json::Value>,
    pub(crate) after: Option<serde_json::Value>,
    pub(crate) personal_fields: Vec<String>,
    pub(crate) subject_ids: Vec<Uuid>,
    pub(crate) other_company_id: Option<Uuid>,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) anonymized_at: Option<DateTime<Utc>>,
}

impl fmt::Debug for ChangeRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChangeRecord")
            .field("id", &self.id)
            .field("request_id", &self.request_id)
            .field("company_id", &self.company_id)
            .field("other_company_id", &self.other_company_id)
            .field("actor_kind", &self.actor_kind)
            .field("actor_id", &self.actor_id)
            .field("action", &self.action)
            .field("entity", &self.entity)
            .field("entity_id", &self.entity_id)
            .field("occurred_at", &self.occurred_at)
            .field("anonymized_at", &self.anonymized_at)
            .finish_non_exhaustive()
    }
}

impl ChangeRecord {
    pub(crate) fn new(fields: ChangeRecordFields) -> Result<Self, DomainError> {
        Self::restore(ChangeRecordFields {
            occurred_at: fields.occurred_at.trunc_subsecs(6),
            anonymized_at: None,
            ..fields
        })
    }

    pub(crate) fn restore(fields: ChangeRecordFields) -> Result<Self, DomainError> {
        if fields.actor_kind.has_id() != fields.actor_id.is_some() {
            return Err(DomainError::invalid(
                "actor_id",
                "O id do autor não combina com o tipo do autor.",
            ));
        }
        if fields.action.trim().is_empty() {
            return Err(DomainError::invalid("action", "Informe a ação."));
        }
        if fields.entity.trim().is_empty() {
            return Err(DomainError::invalid("entity", "Informe a entidade."));
        }
        Ok(Self {
            id: fields.id,
            request_id: fields.request_id,
            company_id: fields.company_id,
            actor_kind: fields.actor_kind,
            actor_id: fields.actor_id,
            action: fields.action,
            entity: fields.entity,
            entity_id: fields.entity_id,
            before: fields.before,
            after: fields.after,
            personal_fields: fields.personal_fields,
            subject_ids: fields.subject_ids,
            other_company_id: fields.other_company_id,
            occurred_at: fields.occurred_at,
            anonymized_at: fields.anonymized_at,
        })
    }

    pub(crate) fn checked_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self
            .actor_id
            .into_iter()
            .chain(self.subject_ids.iter().copied())
            .chain(self.company_id)
            .chain(std::iter::once(self.entity_id))
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    pub(crate) fn apply_purged(&mut self, purged: &[PurgedSubject], now: DateTime<Utc>) {
        for subject in purged {
            self.anonymize(subject, Uuid::new_v4(), now);
        }
    }

    pub(crate) fn anonymize(
        &mut self,
        subject: &PurgedSubject,
        replacement: Uuid,
        now: DateTime<Utc>,
    ) -> bool {
        let id = subject.subject_id();
        match subject.kind() {
            SubjectKind::Company => {
                if self.company_id != Some(id) {
                    return false;
                }
                self.before = None;
                self.after = None;
                true
            }
            SubjectKind::User | SubjectKind::Partner => {
                let mut changed = false;
                if subject.kind() == SubjectKind::User && self.actor_id == Some(id) {
                    self.actor_id = Some(replacement);
                    changed = true;
                }
                if self.subject_ids.contains(&id) {
                    for subject_id in &mut self.subject_ids {
                        if *subject_id == id {
                            *subject_id = replacement;
                        }
                    }
                    self.anonymize_personal_fields();
                    changed = true;
                }
                if self.entity_id == id {
                    self.entity_id = replacement;
                    changed = true;
                }
                for state in [self.before.as_mut(), self.after.as_mut()]
                    .into_iter()
                    .flatten()
                {
                    changed |= replace_id(state, id, replacement);
                }
                if changed {
                    self.anonymized_at = Some(anonymized_month(self.anonymized_at.unwrap_or(now)));
                }
                changed
            }
        }
    }

    pub(crate) fn masked(&self) -> Self {
        let mut masked = self.clone();
        for path in &self.personal_fields {
            for state in [masked.before.as_mut(), masked.after.as_mut()]
                .into_iter()
                .flatten()
            {
                if let Some(value) = state.pointer_mut(path) {
                    *value = serde_json::Value::String(MASKED.to_string());
                }
            }
        }
        masked
    }

    fn anonymize_personal_fields(&mut self) {
        for path in &self.personal_fields {
            for state in [self.before.as_mut(), self.after.as_mut()]
                .into_iter()
                .flatten()
            {
                if let Some(value) = state.pointer_mut(path) {
                    *value = serde_json::Value::String(ANONYMIZED.to_string());
                }
            }
        }
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn request_id(&self) -> Option<Uuid> {
        self.request_id
    }

    pub(crate) fn company_id(&self) -> Option<Uuid> {
        self.company_id
    }

    pub(crate) fn actor_kind(&self) -> ActorKind {
        self.actor_kind
    }

    pub(crate) fn actor_id(&self) -> Option<Uuid> {
        self.actor_id
    }

    pub(crate) fn action(&self) -> &str {
        &self.action
    }

    pub(crate) fn entity(&self) -> &str {
        &self.entity
    }

    pub(crate) fn entity_id(&self) -> Uuid {
        self.entity_id
    }

    pub(crate) fn before(&self) -> Option<&serde_json::Value> {
        self.before.as_ref()
    }

    pub(crate) fn after(&self) -> Option<&serde_json::Value> {
        self.after.as_ref()
    }

    pub(crate) fn personal_fields(&self) -> &[String] {
        &self.personal_fields
    }

    pub(crate) fn subject_ids(&self) -> &[Uuid] {
        &self.subject_ids
    }

    pub(crate) fn other_company_id(&self) -> Option<Uuid> {
        self.other_company_id
    }

    pub(crate) fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub(crate) fn anonymized_at(&self) -> Option<DateTime<Utc>> {
        self.anonymized_at
    }
}

fn is_id(text: &str, id: Uuid) -> bool {
    Uuid::parse_str(text).is_ok_and(|parsed| parsed == id)
}

fn replace_id(value: &mut serde_json::Value, id: Uuid, replacement: Uuid) -> bool {
    match value {
        serde_json::Value::String(text) if is_id(text, id) => {
            *text = replacement.to_string();
            true
        }
        serde_json::Value::Array(items) => items.iter_mut().fold(false, |changed, item| {
            replace_id(item, id, replacement) | changed
        }),
        serde_json::Value::Object(map) => {
            let mut changed = false;
            let keys: Vec<String> = map.keys().filter(|key| is_id(key, id)).cloned().collect();
            for key in keys {
                if let Some(item) = map.remove(&key) {
                    map.insert(replacement.to_string(), item);
                    changed = true;
                }
            }
            map.values_mut().fold(changed, |changed, item| {
                replace_id(item, id, replacement) | changed
            })
        }
        _ => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;

    pub(crate) fn fields(actor_kind: ActorKind, actor_id: Option<Uuid>) -> ChangeRecordFields {
        ChangeRecordFields {
            id: Uuid::now_v7(),
            request_id: Some(Uuid::now_v7()),
            company_id: Some(Uuid::now_v7()),
            actor_kind,
            actor_id,
            action: "party.partner.update".into(),
            entity: "partner".into(),
            entity_id: Uuid::now_v7(),
            before: Some(
                json!({ "name": "Ana", "phone": "+5514999999999", "types": ["producer"] }),
            ),
            after: Some(json!({ "name": "Ana Souza", "types": ["producer"] })),
            personal_fields: vec!["/name".into(), "/phone".into()],
            subject_ids: Vec::new(),
            other_company_id: None,
            occurred_at: Utc::now(),
            anonymized_at: None,
        }
    }

    pub(crate) fn change_fields_of(record: &ChangeRecord) -> ChangeRecordFields {
        ChangeRecordFields {
            id: record.id,
            request_id: record.request_id,
            company_id: record.company_id,
            actor_kind: record.actor_kind,
            actor_id: record.actor_id,
            action: record.action.clone(),
            entity: record.entity.clone(),
            entity_id: record.entity_id,
            before: record.before.clone(),
            after: record.after.clone(),
            personal_fields: record.personal_fields.clone(),
            subject_ids: record.subject_ids.clone(),
            other_company_id: record.other_company_id,
            occurred_at: record.occurred_at,
            anonymized_at: record.anonymized_at,
        }
    }

    pub(crate) fn record_about(subject_ids: &[Uuid], actor_id: Uuid) -> ChangeRecord {
        ChangeRecord::new(ChangeRecordFields {
            subject_ids: subject_ids.to_vec(),
            ..fields(ActorKind::User, Some(actor_id))
        })
        .unwrap()
    }

    fn purged(kind: SubjectKind, id: Uuid) -> PurgedSubject {
        PurgedSubject::new(kind, id, Utc::now())
    }

    #[test]
    fn the_actor_id_matches_the_actor_kind() {
        assert!(ChangeRecord::new(fields(ActorKind::User, None)).is_err());
        assert!(ChangeRecord::new(fields(ActorKind::System, Some(Uuid::now_v7()))).is_err());
        assert!(ChangeRecord::new(fields(ActorKind::System, None)).is_ok());
        assert!(ChangeRecord::new(fields(ActorKind::Anonymous, None)).is_ok());
    }

    #[test]
    fn rejects_an_empty_action_or_entity() {
        let base = || fields(ActorKind::System, None);

        assert!(
            ChangeRecord::new(ChangeRecordFields {
                action: String::new(),
                ..base()
            })
            .is_err()
        );
        assert!(
            ChangeRecord::new(ChangeRecordFields {
                entity: " ".into(),
                ..base()
            })
            .is_err()
        );
    }

    #[test]
    fn checks_the_actor_the_subjects_the_company_and_the_entity_once_each() {
        let actor = Uuid::now_v7();
        let record = record_about(&[actor], actor);

        let ids = record.checked_ids();

        assert_eq!(ids.len(), 3);
        assert!(ids.contains(&actor));
        assert!(ids.contains(&record.company_id().unwrap()));
    }

    #[test]
    fn a_purged_subject_anonymizes_the_personal_fields_and_its_id() {
        let partner_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut record = record_about(&[partner_id, other], Uuid::now_v7());
        let subject = purged(SubjectKind::Partner, partner_id);
        let replacement = Uuid::now_v7();

        assert!(record.anonymize(&subject, replacement, Utc::now()));

        assert_eq!(
            record.before(),
            Some(
                &json!({ "name": "[anonymized]", "phone": "[anonymized]", "types": ["producer"] })
            )
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": "[anonymized]", "types": ["producer"] }))
        );
        assert_eq!(record.subject_ids(), &[replacement, other]);
        assert!(record.anonymized_at().is_some());
    }

    #[test]
    fn paths_inside_lists_are_anonymized() {
        let user_id = Uuid::now_v7();
        let mut record = ChangeRecord::new(ChangeRecordFields {
            before: None,
            after: Some(json!({ "participants": [{ "name": "Ana" }, { "name": "Bia" }] })),
            personal_fields: vec!["/participants/0/name".into(), "/participants/1/name".into()],
            subject_ids: vec![user_id],
            ..fields(ActorKind::System, None)
        })
        .unwrap();

        record.anonymize(
            &purged(SubjectKind::User, user_id),
            Uuid::now_v7(),
            Utc::now(),
        );

        assert_eq!(
            record.after(),
            Some(
                &json!({ "participants": [{ "name": "[anonymized]" }, { "name": "[anonymized]" }] })
            )
        );
        assert!(record.before().is_none());
    }

    #[test]
    fn a_purged_user_as_actor_gets_the_replacement_and_keeps_the_data() {
        let user_id = Uuid::now_v7();
        let mut record = record_about(&[Uuid::now_v7()], user_id);
        let before = record.before().cloned();
        let subject = purged(SubjectKind::User, user_id);
        let replacement = Uuid::now_v7();

        assert!(record.anonymize(&subject, replacement, Utc::now()));

        assert_eq!(record.actor_id(), Some(replacement));
        assert_eq!(record.before().cloned(), before);
    }

    #[test]
    fn a_user_both_actor_and_subject_gets_the_same_replacement_in_both() {
        let user_id = Uuid::now_v7();
        let mut record = record_about(&[user_id], user_id);
        let subject = purged(SubjectKind::User, user_id);
        let replacement = Uuid::now_v7();

        record.anonymize(&subject, replacement, Utc::now());

        assert_eq!(record.actor_id(), Some(replacement));
        assert_eq!(record.subject_ids(), &[replacement]);
    }

    #[test]
    fn a_partner_is_never_matched_as_actor() {
        let id = Uuid::now_v7();
        let mut record = record_about(&[], id);

        assert!(!record.anonymize(
            &purged(SubjectKind::Partner, id),
            Uuid::now_v7(),
            Utc::now()
        ));
        assert_eq!(record.actor_id(), Some(id));
        assert!(record.anonymized_at().is_none());
    }

    #[test]
    fn records_without_personal_fields_keep_before_and_after() {
        let user_id = Uuid::now_v7();
        let mut record = ChangeRecord::new(ChangeRecordFields {
            personal_fields: Vec::new(),
            subject_ids: vec![user_id],
            ..fields(ActorKind::System, None)
        })
        .unwrap();
        let before = record.before().cloned();

        record.anonymize(
            &purged(SubjectKind::User, user_id),
            Uuid::now_v7(),
            Utc::now(),
        );

        assert_eq!(record.before().cloned(), before);
    }

    #[test]
    fn a_purged_company_clears_before_and_after_and_keeps_who_did_it() {
        let actor = Uuid::now_v7();
        let mut record = record_about(&[], actor);
        let company = purged(SubjectKind::Company, record.company_id().unwrap());

        assert!(record.anonymize(&company, Uuid::now_v7(), Utc::now()));

        assert!(record.before().is_none());
        assert!(record.after().is_none());
        assert_eq!(record.actor_id(), Some(actor));
    }

    #[test]
    fn a_late_record_gets_a_random_id_without_a_timestamp() {
        let user_id = Uuid::now_v7();
        let mut record = record_about(&[user_id], user_id);

        record.apply_purged(&[purged(SubjectKind::User, user_id)], Utc::now());

        assert_eq!(record.actor_id().unwrap().get_version_num(), 4);
        assert_eq!(record.subject_ids()[0].get_version_num(), 4);
    }

    #[test]
    fn unrelated_subjects_change_nothing() {
        let mut record = record_about(&[Uuid::now_v7()], Uuid::now_v7());
        let before = record.clone();

        record.apply_purged(
            &[
                purged(SubjectKind::User, Uuid::now_v7()),
                purged(SubjectKind::Partner, Uuid::now_v7()),
                purged(SubjectKind::Company, Uuid::now_v7()),
            ],
            Utc::now(),
        );

        assert!(record == before);
    }

    #[test]
    fn a_purged_user_id_is_replaced_in_the_entity_id_and_inside_before_and_after() {
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut record = ChangeRecord::new(ChangeRecordFields {
            entity: "member".into(),
            entity_id: user_id,
            before: Some(json!({
                "user_id": user_id.to_string(),
                "invited_by": user_id.to_string().to_uppercase(),
                "members": [{ "id": user_id, "role": "owner" }, { "id": other }],
                "roles": { user_id.to_string(): "owner" },
                "note": format!("added by {user_id}"),
            })),
            after: Some(json!({ "user_ids": [user_id, other] })),
            personal_fields: Vec::new(),
            subject_ids: Vec::new(),
            ..fields(ActorKind::System, None)
        })
        .unwrap();
        let subject = purged(SubjectKind::User, user_id);
        let replacement = Uuid::now_v7();

        assert!(record.anonymize(&subject, replacement, Utc::now()));

        assert_eq!(record.entity_id(), replacement);
        assert_eq!(
            record.before(),
            Some(&json!({
                "user_id": replacement.to_string(),
                "invited_by": replacement.to_string(),
                "members": [{ "id": replacement, "role": "owner" }, { "id": other }],
                "roles": { replacement.to_string(): "owner" },
                "note": format!("added by {user_id}"),
            }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "user_ids": [replacement, other] }))
        );
        assert!(record.anonymized_at().is_some());
        assert!(record.checked_ids().contains(&replacement));
    }

    #[test]
    fn a_purged_partner_id_is_replaced_in_the_entity_id_and_inside_before_and_after() {
        let partner_id = Uuid::now_v7();
        let mut record = ChangeRecord::new(ChangeRecordFields {
            entity: "partner".into(),
            entity_id: partner_id,
            before: Some(json!({ "id": partner_id, "name": "Ana" })),
            after: None,
            personal_fields: vec!["/name".into()],
            subject_ids: vec![partner_id],
            ..fields(ActorKind::System, None)
        })
        .unwrap();
        let subject = purged(SubjectKind::Partner, partner_id);
        let replacement = Uuid::now_v7();

        assert!(record.anonymize(&subject, replacement, Utc::now()));

        assert_eq!(record.entity_id(), replacement);
        assert_eq!(
            record.before(),
            Some(&json!({ "id": replacement, "name": "[anonymized]" }))
        );
        assert_eq!(record.subject_ids(), &[replacement]);
    }

    #[test]
    fn the_entity_id_is_checked_for_late_records() {
        let record = record_about(&[], Uuid::now_v7());

        assert!(record.checked_ids().contains(&record.entity_id()));
    }

    #[test]
    fn masked_hides_the_personal_fields_and_keeps_the_stored_record() {
        let mut record = record_about(&[], Uuid::now_v7());
        record.after = Some(json!({ "name": "Ana Souza", "types": ["producer"] }));

        let masked = record.masked();

        assert_eq!(
            masked.before(),
            Some(&json!({ "name": "[masked]", "phone": "[masked]", "types": ["producer"] }))
        );
        assert_eq!(
            masked.after(),
            Some(&json!({ "name": "[masked]", "types": ["producer"] }))
        );
        assert_eq!(masked.actor_id(), record.actor_id());
        assert_eq!(record.before().unwrap()["name"], json!("Ana"));
    }

    #[test]
    fn late_records_get_a_new_replacement_each() {
        let user_id = Uuid::now_v7();
        let subject = purged(SubjectKind::User, user_id);
        let mut first = record_about(&[user_id], user_id);
        let mut second = record_about(&[user_id], user_id);

        first.apply_purged(std::slice::from_ref(&subject), Utc::now());
        second.apply_purged(std::slice::from_ref(&subject), Utc::now());

        let first_id = first.actor_id().unwrap();
        assert_ne!(first_id, user_id);
        assert_eq!(first.subject_ids(), &[first_id]);
        assert_ne!(second.actor_id(), Some(first_id));
        assert_ne!(second.actor_id(), Some(user_id));
    }

    #[test]
    fn debug_hides_before_and_after() {
        let record = record_about(&[], Uuid::now_v7());

        let output = format!("{record:?}");

        assert!(output.contains(&record.id().to_string()));
        assert!(!output.contains("Ana"));
        assert!(!output.contains("+5514999999999"));
    }
}
