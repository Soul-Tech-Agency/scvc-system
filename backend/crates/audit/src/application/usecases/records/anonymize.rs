use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, DomainError, UseCaseError};
use uuid::Uuid;

use super::super::require_system;
use super::{anonymize_changes, anonymize_requests, clear_sign_in_requests};
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

pub(crate) struct AnonymizeRecordsRequest {
    pub(crate) kind: SubjectKind,
    pub(crate) subject_id: Uuid,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct AnonymizeRecordsResponse {
    pub(crate) data: Option<PurgedSubject>,
    pub(crate) request_records: u64,
    pub(crate) change_records: u64,
}

pub(crate) struct AnonymizeRecordsUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    change_record_repository: Arc<dyn ChangeRecordRepository>,
    purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
}

impl AnonymizeRecordsUseCase {
    pub(crate) fn new(
        request_record_repository: Arc<dyn RequestRecordRepository>,
        change_record_repository: Arc<dyn ChangeRecordRepository>,
        purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
    ) -> Self {
        Self {
            request_record_repository,
            change_record_repository,
            purged_subject_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: AnonymizeRecordsRequest,
    ) -> Result<AnonymizeRecordsResponse, UseCaseError> {
        require_system(caller)?;
        if request.kind == SubjectKind::Company {
            return Err(
                DomainError::invalid("kind", "Só usuários e parceiros são anonimizados.").into(),
            );
        }
        if self
            .purged_subject_repository
            .processed(&request.inbox)
            .await?
        {
            return Ok(AnonymizeRecordsResponse {
                data: None,
                request_records: 0,
                change_records: 0,
            });
        }

        let subject = self
            .purged_subject_repository
            .record(&PurgedSubject::new(
                request.kind,
                request.subject_id,
                Utc::now(),
            ))
            .await?;

        let mut request_records = 0;
        if subject.kind() == SubjectKind::User {
            request_records +=
                anonymize_requests(self.request_record_repository.as_ref(), &subject)
                    .await?
                    .records;
            request_records += clear_sign_in_requests(
                self.request_record_repository.as_ref(),
                subject.subject_id(),
            )
            .await?
            .records;
        }

        let change_records = anonymize_changes(self.change_record_repository.as_ref(), &subject)
            .await?
            .records;

        let action = ActionPerformed::new(
            caller,
            "audit.records.anonymize",
            "purged_subject",
            Uuid::now_v7(),
        )
        .after(json!({
            "kind": subject.kind().as_str(),
            "request_records": request_records,
            "change_records": change_records,
        }));
        self.purged_subject_repository
            .finish(&request.inbox, &action)
            .await?;

        Ok(AnonymizeRecordsResponse {
            data: Some(subject),
            request_records,
            change_records,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::change_record::tests::{change_fields_of, record_about};
    use crate::enterprise::entities::request_record::tests::{fields, record_by};
    use crate::enterprise::entities::{ChangeRecord, ChangeRecordFields, RequestRecord};
    use crate::enterprise::value_objects::ActorKind;

    fn usecase(fake: &Arc<FakeAudit>) -> AnonymizeRecordsUseCase {
        AnonymizeRecordsUseCase::new(fake.clone(), fake.clone(), fake.clone())
    }

    fn request(kind: SubjectKind, subject_id: Uuid, event_id: Uuid) -> AnonymizeRecordsRequest {
        AnonymizeRecordsRequest {
            kind,
            subject_id,
            inbox: InboxEntry {
                event_id,
                subscriber: "audit.UserPurged",
            },
        }
    }

    #[tokio::test]
    async fn a_batch_that_rewrites_nothing_does_not_stop_the_event() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let stuck_change = record_about(&[user_id], Uuid::now_v7());
        let stuck_request = record_by(user_id);
        fake.state()
            .stuck
            .extend([stuck_change.id(), stuck_request.id()]);
        fake.state().changes.push(stuck_change.clone());
        fake.state().requests.push(stuck_request.clone());
        let event_id = Uuid::now_v7();

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, event_id),
            )
            .await
            .unwrap();

        assert_eq!(response.request_records, 0);
        assert_eq!(response.change_records, 0);
        let state = fake.state();
        assert_eq!(state.changes[0], stuck_change);
        assert_eq!(state.requests[0], stuck_request);
        assert!(state.inbox.contains(&(event_id, "audit.UserPurged")));
        assert_eq!(state.actions.len(), 1);
    }

    #[tokio::test]
    async fn every_record_of_a_purged_user_gets_its_own_new_id() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        fake.state()
            .requests
            .extend([record_by(user_id), record_by(user_id), record_by(other)]);
        fake.state().changes.extend([
            record_about(&[user_id], other),
            record_about(&[], user_id),
            record_about(&[user_id], user_id),
            record_about(&[other], other),
        ]);

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.request_records, 2);
        assert_eq!(response.change_records, 3);
        let state = fake.state();
        assert!(
            state.requests[..2]
                .iter()
                .all(|record| { record.actor_id() != Some(user_id) && record.ip().is_none() })
        );
        assert_ne!(state.requests[0].actor_id(), state.requests[1].actor_id());
        assert_eq!(state.requests[2].actor_id(), Some(other));
        assert_eq!(
            state.changes[0].before(),
            Some(
                &json!({ "name": "[anonymized]", "phone": "[anonymized]", "types": ["producer"] })
            )
        );
        let first = state.changes[0].subject_ids()[0];
        let second = state.changes[1].actor_id().unwrap();
        let third = state.changes[2].actor_id().unwrap();
        assert_eq!(state.changes[2].subject_ids(), &[third]);
        let mut ids = vec![
            first,
            second,
            third,
            state.requests[0].actor_id().unwrap(),
            state.requests[1].actor_id().unwrap(),
        ];
        assert!(!ids.contains(&user_id));
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 5);
        assert_eq!(state.changes[3].subject_ids(), &[other]);
        assert!(state.changes[3].anonymized_at().is_none());
    }

    #[tokio::test]
    async fn records_the_subject_the_inbox_and_one_action_with_counts_only() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        fake.state().requests.push(record_by(user_id));

        let response = usecase(&fake)
            .handle(
                &Caller::system(Some(Uuid::now_v7())),
                request(SubjectKind::User, user_id, event_id),
            )
            .await
            .unwrap();

        let state = fake.state();
        assert_eq!(state.purged.len(), 1);
        assert_eq!(state.purged[0].subject_id(), user_id);
        assert!(state.inbox.contains(&(event_id, "audit.UserPurged")));
        assert_eq!(state.actions.len(), 1);
        let action = &state.actions[0];
        assert_eq!(action.action, "audit.records.anonymize");
        assert_eq!(action.actor, CallerKind::System);
        assert_ne!(action.entity_id, user_id);
        assert!(response.data.is_some());
        assert_eq!(
            action.after,
            Some(json!({ "kind": "user", "request_records": 1, "change_records": 0 }))
        );
        assert!(action.personal_fields.is_empty());
        assert!(action.subject_ids.is_empty());
        assert!(
            !action
                .after
                .as_ref()
                .unwrap()
                .to_string()
                .contains(&user_id.to_string())
        );
    }

    #[tokio::test]
    async fn a_purged_partner_is_anonymized_only_as_a_subject() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        fake.state().requests.push(record_by(partner_id));
        fake.state()
            .changes
            .push(record_about(&[partner_id], Uuid::now_v7()));

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::Partner, partner_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.request_records, 0);
        assert_eq!(response.change_records, 1);
        assert_eq!(fake.state().requests[0].actor_id(), Some(partner_id));
    }

    #[tokio::test]
    async fn a_partner_purge_never_matches_an_actor_with_the_same_id() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        fake.state().changes.push(record_about(&[], partner_id));

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::Partner, partner_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.change_records, 0);
        assert_eq!(fake.state().changes[0].actor_id(), Some(partner_id));
    }

    #[tokio::test]
    async fn works_in_batches_of_five_hundred() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        fake.state()
            .requests
            .extend((0..1001).map(|_| record_by(user_id)));

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.request_records, 1001);
        assert!(
            fake.state()
                .requests
                .iter()
                .all(|record| record.actor_id() != Some(user_id))
        );
    }

    #[tokio::test]
    async fn a_redelivery_after_a_crash_keeps_the_subject_and_resumes() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let stored = PurgedSubject::new(SubjectKind::User, user_id, Utc::now());
        fake.state().purged.push(stored.clone());
        fake.state().requests.push(record_by(user_id));

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        let state = fake.state();
        assert_eq!(state.purged, vec![stored]);
        assert!(response.data.is_some());
        assert_ne!(state.requests[0].actor_id(), Some(user_id));
        assert!(state.requests[0].ip().is_none());
    }

    #[tokio::test]
    async fn the_sign_up_and_login_requests_of_the_user_lose_ip_and_browser() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let sign_up = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let unrelated = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let mut change = record_about(&[user_id], Uuid::now_v7());
        change = ChangeRecord::restore(ChangeRecordFields {
            request_id: Some(sign_up.request_id()),
            ..change_fields_of(&change)
        })
        .unwrap();
        fake.state()
            .requests
            .extend([sign_up.clone(), unrelated.clone()]);
        fake.state().changes.push(change);

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.request_records, 1);
        let state = fake.state();
        assert!(state.requests[0].ip().is_none());
        assert!(state.requests[0].user_agent().is_none());
        assert!(state.requests[0].anonymized_at().is_some());
        assert_eq!(state.requests[1].ip(), unrelated.ip());
    }

    #[tokio::test]
    async fn a_partner_purge_leaves_anonymous_requests_alone() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        let request_record = RequestRecord::new(fields(ActorKind::Anonymous, None)).unwrap();
        let change = record_about(&[partner_id], Uuid::now_v7());
        let change = ChangeRecord::restore(ChangeRecordFields {
            request_id: Some(request_record.request_id()),
            ..change_fields_of(&change)
        })
        .unwrap();
        fake.state().requests.push(request_record.clone());
        fake.state().changes.push(change);

        usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::Partner, partner_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(fake.state().requests[0].ip(), request_record.ip());
    }

    #[tokio::test]
    async fn an_event_already_processed_writes_nothing() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        let usecase = usecase(&fake);
        usecase
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, event_id),
            )
            .await
            .unwrap();
        fake.state().requests.push(record_by(user_id));

        let response = usecase
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, event_id),
            )
            .await
            .unwrap();

        assert!(response.data.is_none());
        let state = fake.state();
        assert_eq!(state.actions.len(), 1);
        assert_eq!(state.requests[0].actor_id(), Some(user_id));
    }

    #[tokio::test]
    async fn a_company_is_not_anonymized_here() {
        let result = usecase(&FakeAudit::new())
            .handle(
                &Caller::system(None),
                request(SubjectKind::Company, Uuid::now_v7(), Uuid::now_v7()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
    }

    #[tokio::test]
    async fn only_the_system_anonymizes() {
        let result = usecase(&FakeAudit::new())
            .handle(
                &user_caller(),
                request(SubjectKind::User, Uuid::now_v7(), Uuid::now_v7()),
            )
            .await;

        assert!(is_forbidden(&result));
    }
}
