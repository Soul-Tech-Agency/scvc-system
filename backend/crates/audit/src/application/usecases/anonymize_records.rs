use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purged_subject_repository::{
    AnonymizedCounts, PurgedSubjectRepository,
};
use crate::application::usecases::require_system;
use crate::enterprise::value_objects::purged_subject::PurgedSubject;

pub const ACTION: &str = "audit.records.anonymize";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purged {
    User { user_id: Uuid },
    Partner { partner_id: Uuid, company_id: Uuid },
    Company { company_id: Uuid },
}

pub struct AnonymizeRecordsRequest {
    pub purged: Purged,
    pub inbox: InboxEntry,
}

pub struct AnonymizeRecordsResponse {
    pub data: Option<AnonymizedCounts>,
}

pub struct AnonymizeRecordsUseCase {
    purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
}

impl AnonymizeRecordsUseCase {
    pub fn new(purged_subject_repository: Arc<dyn PurgedSubjectRepository>) -> Self {
        Self {
            purged_subject_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: AnonymizeRecordsRequest,
    ) -> Result<AnonymizeRecordsResponse, UseCaseError> {
        require_system(caller)?;
        let (subject, company_id) = match request.purged {
            Purged::User { user_id } => (PurgedSubject::user(user_id), None),
            Purged::Partner {
                partner_id,
                company_id,
            } => (PurgedSubject::partner(partner_id), Some(company_id)),
            Purged::Company { company_id } => (PurgedSubject::company(company_id), None),
        };

        let action = move |subject: &PurgedSubject, counts: &AnonymizedCounts| {
            let entity = subject.kind().as_str();
            let entity_id = subject.replacement_id().unwrap_or(subject.subject_id());
            let action = match company_id {
                Some(company_id) => ActionPerformed::new(
                    &Actor::system(caller.request_id(), company_id),
                    ACTION,
                    entity,
                    entity_id,
                ),
                None => ActionPerformed::new(caller, ACTION, entity, entity_id),
            };
            action.after(json!({
                "request_records": counts.request_records,
                "change_records": counts.change_records,
            }))
        };

        let data = self
            .purged_subject_repository
            .anonymize(&subject, Utc::now(), &action, &request.inbox)
            .await?;

        Ok(AnonymizeRecordsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::repositories::fakes::purged_subject_repository::FakePurgedSubjectRepository;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;
    use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, inbox, minutes_ago, request_record,
    };
    use crate::enterprise::entities::change_record::{ANONYMIZED, ChangeRecord};
    use crate::enterprise::entities::request_record::RequestRecord;

    struct Store {
        requests: Arc<FakeRequestRecordRepository>,
        changes: Arc<FakeChangeRecordRepository>,
        subjects: Arc<FakePurgedSubjectRepository>,
    }

    impl Store {
        fn with(requests: Vec<RequestRecord>, changes: Vec<ChangeRecord>) -> Self {
            let requests = Arc::new(FakeRequestRecordRepository::with(requests));
            let changes = Arc::new(FakeChangeRecordRepository::with(changes));
            let subjects = Arc::new(FakePurgedSubjectRepository::new(
                requests.clone(),
                changes.clone(),
            ));
            Self {
                requests,
                changes,
                subjects,
            }
        }

        async fn anonymize(&self, purged: Purged) -> Option<AnonymizedCounts> {
            AnonymizeRecordsUseCase::new(self.subjects.clone())
                .handle(
                    &Caller::system(Some(Uuid::now_v7())),
                    AnonymizeRecordsRequest {
                        purged,
                        inbox: inbox(),
                    },
                )
                .await
                .unwrap()
                .data
        }
    }

    fn about(company_id: Uuid, subject_ids: Vec<Uuid>) -> ChangeRecord {
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        fields.subject_ids = subject_ids;
        ChangeRecord::new(fields).unwrap()
    }

    #[tokio::test]
    async fn a_purged_user_is_replaced_by_one_random_id_everywhere() {
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Store::with(
            vec![
                request_record(Some(company_id), CallerKind::User(user_id), minutes_ago(3)),
                request_record(None, CallerKind::User(user_id), minutes_ago(2)),
                request_record(Some(company_id), CallerKind::Anonymous, minutes_ago(1)),
            ],
            vec![
                change_record(Some(company_id), CallerKind::User(user_id), minutes_ago(2)),
                about(company_id, vec![user_id]),
            ],
        );

        let counts = store.anonymize(Purged::User { user_id }).await.unwrap();

        assert_eq!(
            counts,
            AnonymizedCounts {
                request_records: 2,
                change_records: 2
            }
        );
        let replacement = store.subjects.subjects()[0].replacement_id().unwrap();
        assert_ne!(replacement, user_id);
        let requests = store.requests.all();
        for record in &requests[..2] {
            assert_eq!(record.actor_id(), Some(replacement));
            assert_eq!(record.ip(), None);
            assert_eq!(record.user_agent(), None);
            assert!(record.anonymized_at().is_some());
        }
        assert_eq!(requests[2].ip(), Some("203.0.113.7"));
        assert_eq!(requests[2].anonymized_at(), None);
        let changes = store.changes.all();
        assert_eq!(changes[0].actor_id(), Some(replacement));
        assert_eq!(changes[0].after().unwrap()["name"], "João Silva");
        assert_eq!(changes[1].subject_ids(), [replacement]);
        assert_eq!(changes[1].after().unwrap()["name"], ANONYMIZED);
    }

    #[tokio::test]
    async fn a_purged_partner_is_anonymized_only_where_it_is_a_subject() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Store::with(
            Vec::new(),
            vec![
                about(company_id, vec![partner_id]),
                about(company_id, vec![Uuid::now_v7()]),
            ],
        );

        let counts = store
            .anonymize(Purged::Partner {
                partner_id,
                company_id,
            })
            .await
            .unwrap();

        assert_eq!(counts.change_records, 1);
        assert_eq!(counts.request_records, 0);
        let changes = store.changes.all();
        assert_eq!(changes[0].before().unwrap()["name"], ANONYMIZED);
        assert_ne!(changes[0].subject_ids(), [partner_id]);
        assert_eq!(changes[1].before().unwrap()["name"], "João");
        assert_eq!(changes[1].anonymized_at(), None);
    }

    fn with_notes(
        company_id: Uuid,
        subject_ids: Vec<Uuid>,
        before_notes: serde_json::Value,
        after_notes: serde_json::Value,
    ) -> ChangeRecord {
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, minutes_ago(1));
        fields.before = Some(json!({ "name": "João", "notes": before_notes }));
        fields.after = Some(json!({ "name": "João Silva", "notes": after_notes }));
        fields.personal_fields = vec!["/name".to_string(), "/notes".to_string()];
        fields.subject_ids = subject_ids;
        ChangeRecord::new(fields).unwrap()
    }

    #[tokio::test]
    async fn a_purged_partner_keeps_the_nulls_at_its_marked_paths() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Store::with(
            Vec::new(),
            vec![
                with_notes(
                    company_id,
                    vec![partner_id],
                    serde_json::Value::Null,
                    json!("Cliente antigo"),
                ),
                with_notes(
                    company_id,
                    vec![partner_id],
                    serde_json::Value::Null,
                    serde_json::Value::Null,
                ),
            ],
        );

        let counts = store
            .anonymize(Purged::Partner {
                partner_id,
                company_id,
            })
            .await
            .unwrap();

        assert_eq!(counts.change_records, 2);
        let changes = store.changes.all();
        assert_eq!(
            changes[0].before(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert_eq!(
            changes[0].after(),
            Some(&json!({ "name": ANONYMIZED, "notes": ANONYMIZED }))
        );
        assert_eq!(
            changes[1].after(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert!(changes.iter().all(|r| r.anonymized_at().is_some()));
    }

    #[tokio::test]
    async fn a_purged_user_keeps_the_nulls_at_its_marked_paths() {
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Store::with(
            Vec::new(),
            vec![with_notes(
                company_id,
                vec![user_id],
                json!("Antes"),
                serde_json::Value::Null,
            )],
        );

        let counts = store.anonymize(Purged::User { user_id }).await.unwrap();

        assert_eq!(counts.change_records, 1);
        let record = &store.changes.all()[0];
        assert_eq!(
            record.before(),
            Some(&json!({ "name": ANONYMIZED, "notes": ANONYMIZED }))
        );
        assert_eq!(
            record.after(),
            Some(&json!({ "name": ANONYMIZED, "notes": null }))
        );
        assert_eq!(
            record.subject_ids(),
            [store.subjects.subjects()[0].replacement_id().unwrap()]
        );
    }

    #[tokio::test]
    async fn a_purged_company_has_the_data_of_its_changes_cleared() {
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let store = Store::with(
            vec![request_record(
                Some(company_id),
                CallerKind::User(user_id),
                minutes_ago(1),
            )],
            vec![
                change_record(Some(company_id), CallerKind::User(user_id), minutes_ago(1)),
                change_record(Some(Uuid::now_v7()), CallerKind::System, minutes_ago(1)),
            ],
        );

        let counts = store
            .anonymize(Purged::Company { company_id })
            .await
            .unwrap();

        assert_eq!(
            counts,
            AnonymizedCounts {
                request_records: 0,
                change_records: 1
            }
        );
        let changes = store.changes.all();
        assert_eq!(changes[0].before(), None);
        assert_eq!(changes[0].after(), None);
        assert_eq!(changes[0].actor_id(), Some(user_id));
        assert!(changes[1].after().is_some());
        assert_eq!(store.requests.all()[0].ip(), Some("203.0.113.7"));
    }

    #[tokio::test]
    async fn records_one_action_by_the_system_with_only_the_counts() {
        let user_id = Uuid::now_v7();
        let store = Store::with(
            vec![request_record(
                None,
                CallerKind::User(user_id),
                minutes_ago(1),
            )],
            Vec::new(),
        );

        store.anonymize(Purged::User { user_id }).await;

        let actions = store.subjects.actions();
        assert_eq!(actions.len(), 1);
        let action = &actions[0];
        let replacement = store.subjects.subjects()[0].replacement_id().unwrap();
        assert_eq!(action.action, "audit.records.anonymize");
        assert_eq!(action.actor, CallerKind::System);
        assert_eq!(action.company_id, None);
        assert_eq!(action.entity, "user");
        assert_eq!(action.entity_id, replacement);
        assert_eq!(action.before, None);
        assert_eq!(
            action.after,
            Some(json!({ "request_records": 1, "change_records": 0 }))
        );
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert!(
            !serde_json::to_string(action)
                .unwrap()
                .contains(&user_id.to_string())
        );
    }

    #[tokio::test]
    async fn the_action_of_a_partner_purge_belongs_to_the_partners_company() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Store::with(Vec::new(), Vec::new());

        store
            .anonymize(Purged::Partner {
                partner_id,
                company_id,
            })
            .await;

        let action = &store.subjects.actions()[0];
        assert_eq!(action.company_id, Some(company_id));
        assert_eq!(action.entity, "partner");
        assert_ne!(action.entity_id, partner_id);
        assert_eq!(action.actor, CallerKind::System);
    }

    #[tokio::test]
    async fn the_action_of_a_company_purge_names_the_company() {
        let company_id = Uuid::now_v7();
        let store = Store::with(Vec::new(), Vec::new());

        store.anonymize(Purged::Company { company_id }).await;

        let action = &store.subjects.actions()[0];
        assert_eq!(action.entity, "company");
        assert_eq!(action.entity_id, company_id);
        assert_eq!(action.company_id, None);
    }

    #[tokio::test]
    async fn records_that_arrive_after_the_purge_are_anonymized_too() {
        let user_id = Uuid::now_v7();
        let store = Store::with(Vec::new(), Vec::new());
        store.anonymize(Purged::User { user_id }).await;
        let replacement = store.subjects.subjects()[0].replacement_id();

        let late = store
            .requests
            .register(
                request_record(None, CallerKind::User(user_id), minutes_ago(1)),
                Utc::now(),
                &inbox(),
            )
            .await
            .unwrap()
            .unwrap();

        assert_eq!(late.actor_id(), replacement);
        assert_eq!(late.ip(), None);
    }

    #[tokio::test]
    async fn the_same_event_twice_anonymizes_once() {
        let user_id = Uuid::now_v7();
        let store = Store::with(Vec::new(), Vec::new());
        let entry = inbox();
        let usecase = AnonymizeRecordsUseCase::new(store.subjects.clone());
        let request = || AnonymizeRecordsRequest {
            purged: Purged::User { user_id },
            inbox: entry,
        };

        let first = usecase
            .handle(&Caller::system(None), request())
            .await
            .unwrap();
        let again = usecase
            .handle(&Caller::system(None), request())
            .await
            .unwrap();

        assert!(first.data.is_some());
        assert!(again.data.is_none());
        assert_eq!(store.subjects.actions().len(), 1);
        assert!(store.subjects.inbox_has(&entry));
    }

    #[tokio::test]
    async fn only_the_system_anonymizes() {
        let store = Store::with(Vec::new(), Vec::new());

        assert!(matches!(
            AnonymizeRecordsUseCase::new(store.subjects.clone())
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    AnonymizeRecordsRequest {
                        purged: Purged::User {
                            user_id: Uuid::now_v7()
                        },
                        inbox: inbox(),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert!(store.subjects.subjects().is_empty());
    }
}
