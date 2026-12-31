use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::{CallerKind, DomainError};
use uuid::Uuid;

use crate::enterprise::value_objects::actor_kind::{ActorKind, actor_id};
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

pub const ANONYMIZED: &str = "[anonymized]";
pub const RESTRICTED: &str = "[restricted]";
const LINE_IDS: &[&str] = &["product_id", "owner_id", "harvest_id"];
const BALANCE_FIELDS: &[&str] = &["product_id", "owner_id", "harvest_id", "quantity"];

#[derive(Debug, Clone, PartialEq)]
pub struct ChangeRecord {
    id: Uuid,
    request_id: Option<Uuid>,
    company_id: Option<Uuid>,
    actor: CallerKind,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<Value>,
    after: Option<Value>,
    personal_fields: Vec<String>,
    subject_ids: Vec<Uuid>,
    read_permission: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    anonymized_at: Option<DateTime<Utc>>,
}

pub struct ChangeRecordFields {
    pub id: Uuid,
    pub request_id: Option<Uuid>,
    pub company_id: Option<Uuid>,
    pub actor: CallerKind,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub personal_fields: Vec<String>,
    pub subject_ids: Vec<Uuid>,
    pub read_permission: Option<String>,
    pub assistant_connection_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
}

impl ChangeRecord {
    pub fn new(fields: ChangeRecordFields) -> Result<Self, DomainError> {
        Self::restore(fields, None)
    }

    pub fn restore(
        fields: ChangeRecordFields,
        anonymized_at: Option<DateTime<Utc>>,
    ) -> Result<Self, DomainError> {
        if fields.action.trim().is_empty() {
            return Err(DomainError::Invalid {
                field: "action",
                message: "Informe a ação do registro.".to_string(),
            });
        }
        if fields.entity.trim().is_empty() {
            return Err(DomainError::Invalid {
                field: "entity",
                message: "Informe o tipo de registro alterado.".to_string(),
            });
        }

        Ok(Self {
            id: fields.id,
            request_id: fields.request_id,
            company_id: fields.company_id,
            actor: fields.actor,
            action: fields.action,
            entity: fields.entity,
            entity_id: fields.entity_id,
            before: fields.before,
            after: fields.after,
            personal_fields: fields.personal_fields,
            subject_ids: fields.subject_ids,
            read_permission: fields.read_permission,
            assistant_connection_id: fields.assistant_connection_id,
            occurred_at: fields.occurred_at,
            anonymized_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn request_id(&self) -> Option<Uuid> {
        self.request_id
    }

    pub fn company_id(&self) -> Option<Uuid> {
        self.company_id
    }

    pub fn actor(&self) -> &CallerKind {
        &self.actor
    }

    pub fn actor_kind(&self) -> ActorKind {
        ActorKind::of(&self.actor)
    }

    pub fn actor_id(&self) -> Option<Uuid> {
        actor_id(&self.actor)
    }

    /// A finance document's record, which an assistant connection never reads.
    pub fn is_about_a_document(&self) -> bool {
        self.action().starts_with("finance.document.")
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn entity(&self) -> &str {
        &self.entity
    }

    pub fn entity_id(&self) -> Uuid {
        self.entity_id
    }

    pub fn before(&self) -> Option<&Value> {
        self.before.as_ref()
    }

    pub fn after(&self) -> Option<&Value> {
        self.after.as_ref()
    }

    pub fn personal_fields(&self) -> &[String] {
        &self.personal_fields
    }

    pub fn subject_ids(&self) -> &[Uuid] {
        &self.subject_ids
    }

    pub fn read_permission(&self) -> Option<&str> {
        self.read_permission.as_deref()
    }

    pub fn assistant_connection_id(&self) -> Option<Uuid> {
        self.assistant_connection_id
    }

    pub fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub fn anonymized_at(&self) -> Option<DateTime<Utc>> {
        self.anonymized_at
    }

    pub fn referenced_ids(&self) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = match self.actor {
            CallerKind::User(user_id) => vec![user_id],
            _ => Vec::new(),
        };
        ids.extend(&self.subject_ids);
        ids.extend(self.company_id);
        ids.sort();
        ids.dedup();
        ids
    }

    pub fn apply_purge(&mut self, purged: &PurgedSubject, at: DateTime<Utc>) -> bool {
        let changed = match *purged {
            PurgedSubject::User {
                user_id,
                replacement_id,
            } => {
                let actor = self.replace_actor(user_id, replacement_id);
                let subject = self.anonymize_subject(user_id, replacement_id);
                actor || subject
            }
            PurgedSubject::Partner {
                partner_id,
                replacement_id,
            } => self.anonymize_subject(partner_id, replacement_id),
            PurgedSubject::Company { company_id } => self.clear_company_data(company_id),
        };
        if changed {
            self.anonymized_at = Some(at);
        }
        changed
    }

    fn replace_actor(&mut self, user_id: Uuid, replacement_id: Uuid) -> bool {
        if self.actor != CallerKind::User(user_id) {
            return false;
        }
        self.actor = CallerKind::User(replacement_id);
        true
    }

    fn anonymize_subject(&mut self, subject_id: Uuid, replacement_id: Uuid) -> bool {
        if !self.subject_ids.contains(&subject_id) {
            return false;
        }
        for id in self.subject_ids.iter_mut().filter(|id| **id == subject_id) {
            *id = replacement_id;
        }
        self.replace_personal_values(ANONYMIZED);
        true
    }

    pub fn restrict(&mut self) {
        self.replace_personal_values(RESTRICTED);
    }

    pub fn restrict_values(&mut self, paths: &[&str]) {
        for path in paths {
            replace_value([&mut self.before, &mut self.after], path, RESTRICTED);
        }
    }

    /// Hides every value of the record: who, when and what was done stay, with the names of the
    /// fields and the `null`s.
    pub fn restrict_everything(&mut self) {
        for state in [&mut self.before, &mut self.after].into_iter().flatten() {
            match state {
                Value::Object(fields) => {
                    for value in fields.values_mut().filter(|value| !value.is_null()) {
                        *value = Value::String(RESTRICTED.to_string());
                    }
                }
                Value::Null => {}
                other => *other = Value::String(RESTRICTED.to_string()),
            }
        }
    }

    pub fn restrict_other_companies_lines(&mut self) {
        for state in [&mut self.before, &mut self.after].into_iter().flatten() {
            restrict_other_companies(state, self.company_id);
        }
    }

    fn replace_personal_values(&mut self, marker: &str) {
        for path in &self.personal_fields {
            replace_value([&mut self.before, &mut self.after], path, marker);
        }
    }

    fn clear_company_data(&mut self, company_id: Uuid) -> bool {
        if self.company_id != Some(company_id) || (self.before.is_none() && self.after.is_none()) {
            return false;
        }
        self.before = None;
        self.after = None;
        true
    }
}

fn replace_value(states: [&mut Option<Value>; 2], path: &str, marker: &str) {
    for state in states.into_iter().flatten() {
        if let Some(value) = state.pointer_mut(path).filter(|value| !value.is_null()) {
            *value = Value::String(marker.to_string());
        }
    }
}

/// Hides what a movement's state (`before` or `after`) holds of another company: the ids of its
/// `lines`, and the ids and the `quantity` of its `negative_balances`, which is that company's
/// balance. An entry that doesn't say its company is taken as another's. Answers whether it hid
/// anything.
pub fn restrict_other_companies(state: &mut Value, company_id: Option<Uuid>) -> bool {
    let mut hidden = false;
    for (list, fields) in [("lines", LINE_IDS), ("negative_balances", BALANCE_FIELDS)] {
        let entries = state
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut);
        for entry in entries {
            let entry_company = entry
                .get("company_id")
                .and_then(Value::as_str)
                .and_then(|id| id.parse::<Uuid>().ok());
            if entry_company.is_some() && entry_company == company_id {
                continue;
            }
            for field in fields {
                if let Some(value) = entry.get_mut(*field).filter(|value| !value.is_null()) {
                    *value = Value::String(RESTRICTED.to_string());
                    hidden = true;
                }
            }
        }
    }
    hidden
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fields(actor: CallerKind) -> ChangeRecordFields {
        ChangeRecordFields {
            id: Uuid::now_v7(),
            request_id: Some(Uuid::now_v7()),
            company_id: Some(Uuid::now_v7()),
            actor,
            action: "party.partner.update".to_string(),
            entity: "partner".to_string(),
            entity_id: Uuid::now_v7(),
            before: Some(
                json!({ "name": "João", "phone": "+5514999999999", "types": ["producer"] }),
            ),
            after: Some(
                json!({ "name": "João Silva", "phone": "+5514999999999", "types": ["carrier"] }),
            ),
            personal_fields: vec!["/name".to_string(), "/phone".to_string()],
            subject_ids: Vec::new(),
            read_permission: None,
            assistant_connection_id: None,
            occurred_at: Utc::now(),
        }
    }

    #[test]
    fn restricting_everything_keeps_only_the_names_of_the_fields_and_the_nulls() {
        let mut fields = fields(CallerKind::System);
        fields.before = Some(json!({ "amount": 300_000, "notes": null, "lines": [{ "a": 1 }] }));
        fields.after = Some(json!(["Salário"]));
        fields.personal_fields = Vec::new();
        let mut record = ChangeRecord::new(fields).unwrap();

        record.restrict_everything();

        assert_eq!(
            record.before(),
            Some(&json!({ "amount": RESTRICTED, "notes": null, "lines": RESTRICTED }))
        );
        assert_eq!(record.after(), Some(&json!(RESTRICTED)));
    }

    #[test]
    fn restricting_hides_the_personal_values_and_keeps_the_rest_the_nulls_and_the_record() {
        let mut fields = fields(CallerKind::System);
        fields.before = Some(json!({ "name": "João", "phone": null, "types": ["producer"] }));
        fields.read_permission = Some("partner_payment_account:read".to_string());
        let mut record = ChangeRecord::new(fields).unwrap();

        record.restrict();

        assert_eq!(
            record.before(),
            Some(&json!({ "name": RESTRICTED, "phone": null, "types": ["producer"] }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": RESTRICTED, "phone": RESTRICTED, "types": ["carrier"] }))
        );
        assert_eq!(record.personal_fields(), ["/name", "/phone"]);
        assert_eq!(
            record.read_permission(),
            Some("partner_payment_account:read")
        );
        assert_eq!(record.anonymized_at(), None);
    }

    #[test]
    fn restricting_skips_a_missing_state_and_a_missing_path_and_reaches_a_list_element() {
        let mut fields = fields(CallerKind::System);
        fields.before = None;
        fields.after = Some(json!({
            "participants": [{ "name": "Ana" }, { "name": "Bia" }],
            "kept": "x"
        }));
        fields.personal_fields = [
            "/participants/0/name",
            "/participants/1/name",
            "/participants/2/name",
            "/missing",
        ]
        .map(String::from)
        .to_vec();
        let mut record = ChangeRecord::new(fields).unwrap();

        record.restrict();

        assert_eq!(record.before(), None);
        assert_eq!(
            record.after(),
            Some(&json!({
                "participants": [{ "name": RESTRICTED }, { "name": RESTRICTED }],
                "kept": "x"
            }))
        );
    }

    #[test]
    fn restricting_a_path_to_an_object_hides_the_whole_value() {
        let mut fields = fields(CallerKind::System);
        fields.before = None;
        fields.after = Some(json!({
            "holder": { "name": "Maria", "document": "11144477735" },
            "method": "pix"
        }));
        fields.personal_fields = vec!["/holder".to_string()];
        let mut record = ChangeRecord::new(fields).unwrap();

        record.restrict();

        assert_eq!(
            record.after(),
            Some(&json!({ "holder": RESTRICTED, "method": "pix" }))
        );
    }

    #[test]
    fn restricting_a_record_without_personal_fields_changes_nothing() {
        let mut fields = fields(CallerKind::System);
        fields.personal_fields = Vec::new();
        fields.read_permission = Some("partner_payment_account:read".to_string());
        let original = ChangeRecord::new(fields).unwrap();
        let mut record = original.clone();

        record.restrict();

        assert_eq!(record, original);
    }

    #[test]
    fn restricting_twice_is_the_same_as_restricting_once() {
        let mut once = ChangeRecord::new(fields(CallerKind::System)).unwrap();
        once.restrict();
        let mut twice = once.clone();

        twice.restrict();

        assert_eq!(twice, once);
    }

    #[test]
    fn restricting_an_anonymized_record_hides_what_was_anonymized_and_keeps_when_it_was() {
        let partner_id = Uuid::now_v7();
        let at = Utc::now();
        let mut fields = fields(CallerKind::System);
        fields.subject_ids = vec![partner_id];
        let mut record = ChangeRecord::new(fields).unwrap();
        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), at));
        assert_eq!(record.after().unwrap()["name"], ANONYMIZED);

        record.restrict();

        assert_eq!(record.after().unwrap()["name"], RESTRICTED);
        assert_eq!(record.before().unwrap()["phone"], RESTRICTED);
        assert_eq!(record.anonymized_at(), Some(at));
    }

    fn about(subject_ids: Vec<Uuid>) -> ChangeRecord {
        let mut fields = fields(CallerKind::User(Uuid::now_v7()));
        fields.subject_ids = subject_ids;
        ChangeRecord::new(fields).unwrap()
    }

    #[test]
    fn keeps_what_the_action_performed_carries() {
        let user_id = Uuid::now_v7();
        let fields = fields(CallerKind::User(user_id));
        let (id, entity_id) = (fields.id, fields.entity_id);

        let record = ChangeRecord::new(fields).unwrap();

        assert_eq!(record.id(), id);
        assert_eq!(record.actor_kind(), ActorKind::User);
        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.action(), "party.partner.update");
        assert_eq!(record.entity(), "partner");
        assert_eq!(record.entity_id(), entity_id);
        assert_eq!(record.personal_fields(), ["/name", "/phone"]);
        assert_eq!(record.anonymized_at(), None);
    }

    #[test]
    fn the_system_has_no_actor_id() {
        let record = ChangeRecord::new(fields(CallerKind::System)).unwrap();

        assert_eq!(record.actor_kind(), ActorKind::System);
        assert_eq!(record.actor_id(), None);
    }

    #[test]
    fn requires_an_action_and_an_entity() {
        let mut no_action = fields(CallerKind::System);
        no_action.action = " ".to_string();
        let mut no_entity = fields(CallerKind::System);
        no_entity.entity = String::new();

        assert!(matches!(
            ChangeRecord::new(no_action),
            Err(DomainError::Invalid {
                field: "action",
                ..
            })
        ));
        assert!(matches!(
            ChangeRecord::new(no_entity),
            Err(DomainError::Invalid {
                field: "entity",
                ..
            })
        ));
    }

    #[test]
    fn references_the_user_actor_the_subjects_and_the_company_once_each() {
        let (user_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = fields(CallerKind::User(user_id));
        fields.subject_ids = vec![partner_id, user_id];
        let company_id = fields.company_id.unwrap();

        let mut expected = vec![user_id, partner_id, company_id];
        expected.sort();
        assert_eq!(
            ChangeRecord::new(fields).unwrap().referenced_ids(),
            expected
        );
    }

    #[test]
    fn a_purged_partner_has_the_personal_fields_anonymized_and_the_id_replaced() {
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        let at = Utc::now();
        let mut record = about(vec![partner_id]);

        assert!(record.apply_purge(&purged, at));

        assert_eq!(
            record.before(),
            Some(&json!({ "name": ANONYMIZED, "phone": ANONYMIZED, "types": ["producer"] }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "phone": ANONYMIZED, "types": ["carrier"] }))
        );
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
        assert_eq!(record.anonymized_at(), Some(at));
    }

    #[test]
    fn a_path_missing_from_one_state_is_skipped_there() {
        let partner_id = Uuid::now_v7();
        let mut fields = fields(CallerKind::System);
        fields.before = None;
        fields.after = Some(json!({ "participants": [{ "name": "Ana" }, { "name": "Bia" }] }));
        fields.personal_fields = vec![
            "/participants/0/name".to_string(),
            "/participants/1/name".to_string(),
            "/participants/2/name".to_string(),
        ];
        fields.subject_ids = vec![partner_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(record.before(), None);
        assert_eq!(
            record.after(),
            Some(&json!({ "participants": [{ "name": ANONYMIZED }, { "name": ANONYMIZED }] }))
        );
    }

    #[test]
    fn empty_personal_fields_keep_the_states_but_replace_the_subject() {
        let partner_id = Uuid::now_v7();
        let mut fields = fields(CallerKind::System);
        fields.personal_fields = Vec::new();
        fields.subject_ids = vec![partner_id];
        let before = fields.before.clone();
        let mut record = ChangeRecord::new(fields).unwrap();
        let purged = PurgedSubject::partner(partner_id);

        assert!(record.apply_purge(&purged, Utc::now()));

        assert_eq!(record.before(), before.as_ref());
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
    }

    #[test]
    fn a_purged_user_as_actor_is_replaced_without_touching_the_data() {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let mut record = ChangeRecord::new(fields(CallerKind::User(user_id))).unwrap();
        let before = record.before().cloned();

        assert!(record.apply_purge(&purged, Utc::now()));

        assert_eq!(record.actor_id(), purged.replacement_id());
        assert_eq!(record.before(), before.as_ref());
        assert!(record.anonymized_at().is_some());
    }

    #[test]
    fn a_purged_user_as_actor_and_subject_is_replaced_in_both_with_the_same_id() {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let mut fields = fields(CallerKind::User(user_id));
        fields.subject_ids = vec![user_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&purged, Utc::now()));

        assert_eq!(record.actor_id(), purged.replacement_id());
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
        assert_eq!(record.after().unwrap()["name"], ANONYMIZED);
    }

    #[test]
    fn a_purge_of_someone_else_changes_nothing() {
        let original = about(vec![Uuid::now_v7()]);

        for purged in [
            PurgedSubject::user(Uuid::now_v7()),
            PurgedSubject::partner(Uuid::now_v7()),
            PurgedSubject::company(Uuid::now_v7()),
        ] {
            let mut record = original.clone();
            assert!(!record.apply_purge(&purged, Utc::now()));
            assert_eq!(record, original);
        }
    }

    #[test]
    fn a_purged_company_clears_both_states_and_keeps_who_did_what() {
        let user_id = Uuid::now_v7();
        let mut record = ChangeRecord::new(fields(CallerKind::User(user_id))).unwrap();
        let company_id = record.company_id().unwrap();

        assert!(record.apply_purge(&PurgedSubject::company(company_id), Utc::now()));

        assert_eq!(record.before(), None);
        assert_eq!(record.after(), None);
        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.action(), "party.partner.update");
        assert_eq!(record.company_id(), Some(company_id));
        assert!(record.anonymized_at().is_some());
    }

    #[test]
    fn a_company_record_already_without_states_is_left_as_it_is() {
        let mut fields = fields(CallerKind::System);
        fields.before = None;
        fields.after = None;
        let mut record = ChangeRecord::new(fields).unwrap();
        let company_id = record.company_id().unwrap();

        assert!(!record.apply_purge(&PurgedSubject::company(company_id), Utc::now()));
        assert_eq!(record.anonymized_at(), None);
    }

    fn about_with(after: Value, paths: &[&str], subject_ids: Vec<Uuid>) -> ChangeRecord {
        let mut fields = fields(CallerKind::System);
        fields.before = None;
        fields.after = Some(after);
        fields.personal_fields = paths.iter().map(|path| path.to_string()).collect();
        fields.subject_ids = subject_ids;
        ChangeRecord::new(fields).unwrap()
    }

    #[test]
    fn personal_field_paths_follow_the_json_pointer_escapes() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "a/b": "x", "a~b": "y", "kept": "z" }),
            &["/a~1b", "/a~0b"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({ "a/b": ANONYMIZED, "a~b": ANONYMIZED, "kept": "z" }))
        );
    }

    #[test]
    fn a_path_to_an_object_anonymizes_the_whole_value() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "address": { "street": "Rua A", "city": "Bauru" }, "kind": "farm" }),
            &["/address"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({ "address": ANONYMIZED, "kind": "farm" }))
        );
    }

    #[test]
    fn a_path_that_points_nowhere_or_is_not_a_json_pointer_is_skipped() {
        let partner_id = Uuid::now_v7();
        let after = json!({ "name": "João", "types": ["producer"] });
        let mut record = about_with(
            after.clone(),
            &["name", "/missing", "/types/9", "/name/first", "/types/x"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(record.after(), Some(&after));
    }

    #[test]
    fn a_null_at_a_marked_path_stays_null() {
        let partner_id = Uuid::now_v7();
        let mut fields = fields(CallerKind::System);
        fields.before = Some(json!({ "notes": null }));
        fields.after = Some(json!({ "notes": null }));
        fields.personal_fields = vec!["/notes".to_string()];
        fields.subject_ids = vec![partner_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(record.before(), Some(&json!({ "notes": null })));
        assert_eq!(record.after(), Some(&json!({ "notes": null })));
    }

    #[test]
    fn a_marked_string_is_replaced() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "notes": "Cliente antigo" }),
            &["/notes"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(record.after(), Some(&json!({ "notes": ANONYMIZED })));
    }

    #[test]
    fn marked_numbers_booleans_and_lists_are_replaced() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "code": 42, "active": false, "plates": ["ABC1D23"], "empty": "" }),
            &["/code", "/active", "/plates", "/empty"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({
                "code": ANONYMIZED,
                "active": ANONYMIZED,
                "plates": ANONYMIZED,
                "empty": ANONYMIZED
            }))
        );
    }

    #[test]
    fn a_purged_user_record_mixing_nulls_strings_and_missing_paths_replaces_only_the_present_values()
     {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let mut fields = fields(CallerKind::System);
        fields.before = Some(json!({
            "name": "Ana",
            "notes": null,
            "participants": [{ "name": "Bia", "phone": null }]
        }));
        fields.after = Some(json!({
            "name": "Ana Souza",
            "notes": "Sem observações",
            "participants": [{ "name": null }]
        }));
        fields.personal_fields = vec![
            "/name".to_string(),
            "/notes".to_string(),
            "/participants/0/name".to_string(),
            "/participants/0/phone".to_string(),
            "/participants/1/name".to_string(),
        ];
        fields.subject_ids = vec![user_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&purged, Utc::now()));

        assert_eq!(
            record.before(),
            Some(&json!({
                "name": ANONYMIZED,
                "notes": null,
                "participants": [{ "name": ANONYMIZED, "phone": null }]
            }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({
                "name": ANONYMIZED,
                "notes": ANONYMIZED,
                "participants": [{ "name": null }]
            }))
        );
        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
    }

    #[test]
    fn zero_empty_lists_and_empty_objects_are_values_and_are_replaced() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "count": 0, "ratio": 0.0, "plates": [], "extra": {} }),
            &["/count", "/ratio", "/plates", "/extra"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({
                "count": ANONYMIZED,
                "ratio": ANONYMIZED,
                "plates": ANONYMIZED,
                "extra": ANONYMIZED
            }))
        );
    }

    #[test]
    fn a_list_or_object_holding_only_nulls_is_replaced_whole() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "plates": [null, null], "address": { "street": null, "city": null } }),
            &["/plates", "/address"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({ "plates": ANONYMIZED, "address": ANONYMIZED }))
        );
    }

    #[test]
    fn a_marked_path_below_a_null_parent_is_skipped_and_the_parent_stays_null() {
        let partner_id = Uuid::now_v7();
        let after = json!({ "address": null, "plates": null });
        let mut record = about_with(
            after.clone(),
            &["/address/street", "/plates/0", "/address", "/plates"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(record.after(), Some(&after));
    }

    #[test]
    fn a_marked_child_and_its_marked_parent_end_up_replaced_in_any_order() {
        for paths in [
            ["/address/street", "/address"],
            ["/address", "/address/street"],
        ] {
            for street in [json!("Rua A"), Value::Null] {
                let partner_id = Uuid::now_v7();
                let mut record = about_with(
                    json!({ "address": { "street": street } }),
                    &paths,
                    vec![partner_id],
                );

                assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

                assert_eq!(record.after(), Some(&json!({ "address": ANONYMIZED })));
            }
        }
    }

    #[test]
    fn a_null_behind_an_escaped_path_stays_null() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "a/b": null, "a~b": "y" }),
            &["/a~1b", "/a~0b"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({ "a/b": null, "a~b": ANONYMIZED }))
        );
    }

    #[test]
    fn a_record_whose_marked_values_are_all_null_still_has_its_subject_replaced_and_is_marked() {
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        let at = Utc::now();
        let mut fields = fields(CallerKind::System);
        fields.before = Some(json!({ "notes": null, "phone": null }));
        fields.after = Some(json!({ "notes": null, "phone": null }));
        fields.personal_fields = vec!["/notes".to_string(), "/phone".to_string()];
        fields.subject_ids = vec![partner_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&purged, at));

        assert_eq!(record.subject_ids(), [purged.replacement_id().unwrap()]);
        assert_eq!(record.anonymized_at(), Some(at));
        assert_eq!(
            record.after(),
            Some(&json!({ "notes": null, "phone": null }))
        );
    }

    #[test]
    fn nulls_at_unmarked_paths_are_left_alone_next_to_replaced_values() {
        let partner_id = Uuid::now_v7();
        let mut record = about_with(
            json!({ "name": "Ana", "complement": null, "deleted_at": null }),
            &["/name"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&PurgedSubject::partner(partner_id), Utc::now()));

        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "complement": null, "deleted_at": null }))
        );
    }

    #[test]
    fn a_purged_user_who_is_actor_and_subject_keeps_the_nulls_and_replaces_the_rest() {
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        let mut fields = fields(CallerKind::User(user_id));
        fields.before = Some(json!({ "name": "Ana", "notes": null }));
        fields.after = Some(json!({ "name": null, "notes": "Texto" }));
        fields.personal_fields = vec!["/name".to_string(), "/notes".to_string()];
        fields.subject_ids = vec![user_id];
        let mut record = ChangeRecord::new(fields).unwrap();

        assert!(record.apply_purge(&purged, Utc::now()));

        let replacement = purged.replacement_id().unwrap();
        assert_eq!(record.actor_id(), Some(replacement));
        assert_eq!(record.subject_ids(), [replacement]);
        assert_eq!(
            record.before(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": null, "notes": ANONYMIZED }))
        );
    }

    #[test]
    fn a_record_with_nulls_purged_twice_changes_nothing_the_second_time() {
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        let mut record = about_with(
            json!({ "name": "Ana", "notes": null }),
            &["/name", "/notes"],
            vec![partner_id],
        );

        assert!(record.apply_purge(&purged, Utc::now()));
        let after_the_first = record.clone();

        assert!(!record.apply_purge(&purged, Utc::now()));
        assert_eq!(record, after_the_first);
        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
    }

    #[test]
    fn applying_the_same_purge_twice_changes_nothing_the_second_time() {
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        let mut record = about(vec![partner_id]);

        assert!(record.apply_purge(&purged, Utc::now()));
        let after_the_first = record.clone();

        assert!(!record.apply_purge(&purged, Utc::now()));
        assert_eq!(record, after_the_first);
    }

    #[test]
    fn a_purge_keeps_the_other_subjects_of_the_record() {
        let (purged_id, other_id) = (Uuid::now_v7(), Uuid::now_v7());
        let purged = PurgedSubject::partner(purged_id);
        let mut record = about(vec![purged_id, other_id]);

        assert!(record.apply_purge(&purged, Utc::now()));

        assert_eq!(
            record.subject_ids(),
            [purged.replacement_id().unwrap(), other_id]
        );
    }

    #[test]
    fn an_id_repeated_in_the_subjects_is_replaced_everywhere() {
        let partner_id = Uuid::now_v7();
        let purged = PurgedSubject::partner(partner_id);
        let mut record = about(vec![partner_id, partner_id]);

        assert!(record.apply_purge(&purged, Utc::now()));

        let replacement = purged.replacement_id().unwrap();
        assert_eq!(record.subject_ids(), [replacement, replacement]);
    }

    #[test]
    fn a_purged_user_leaves_the_records_of_an_integration_key_with_the_same_id_alone() {
        let id = Uuid::now_v7();
        let mut record = ChangeRecord::new(fields(CallerKind::Integration(id))).unwrap();

        assert!(!record.apply_purge(&PurgedSubject::user(id), Utc::now()));

        assert_eq!(record.actor_id(), Some(id));
        assert_eq!(record.anonymized_at(), None);
    }

    #[test]
    fn a_purged_company_and_a_purged_partner_can_both_apply_in_any_order() {
        let partner_id = Uuid::now_v7();
        let company_id = Uuid::now_v7();
        let partner = PurgedSubject::partner(partner_id);
        let company = PurgedSubject::company(company_id);
        let mut fields = fields(CallerKind::System);
        fields.company_id = Some(company_id);
        fields.subject_ids = vec![partner_id];
        let original = ChangeRecord::new(fields).unwrap();
        let (mut one, mut other) = (original.clone(), original);
        let at = Utc::now();

        one.apply_purge(&partner, at);
        one.apply_purge(&company, at);
        other.apply_purge(&company, at);
        other.apply_purge(&partner, at);

        assert_eq!(one, other);
        assert_eq!(one.before(), None);
        assert_eq!(one.after(), None);
        assert_eq!(one.subject_ids(), [partner.replacement_id().unwrap()]);
    }
}
