use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::super::require_system;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::enterprise::entities::PurgedSubject;
use crate::enterprise::value_objects::SubjectKind;

pub(crate) const BATCH_SIZE: i64 = 500;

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
            )?)
            .await?;

        let mut request_records = 0;
        if subject.kind() == SubjectKind::User {
            loop {
                let mut batch = self
                    .request_record_repository
                    .anonymizable(subject.subject_id(), BATCH_SIZE)
                    .await?;
                if batch.is_empty() {
                    break;
                }
                let now = Utc::now();
                for record in &mut batch {
                    record.anonymize(&subject, now);
                }
                let saved = self
                    .request_record_repository
                    .save_anonymized(&subject, &batch)
                    .await?;
                if saved == 0 {
                    return Err(no_progress());
                }
                request_records += saved;
            }
        }

        let mut change_records = 0;
        loop {
            let saved = self
                .change_record_repository
                .anonymize_batch(&subject, BATCH_SIZE, Utc::now())
                .await?;
            if saved == 0 {
                break;
            }
            change_records += saved;
        }

        let replacement_id = subject.replacement_id().ok_or_else(no_progress)?;
        let action = ActionPerformed::new(
            caller,
            "audit.records.anonymize",
            "purged_subject",
            replacement_id,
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

fn no_progress() -> UseCaseError {
    RepositoryError::Unexpected("anonymization made no progress".into()).into()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::change_record::tests::record_about;
    use crate::enterprise::entities::request_record::tests::record_by;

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
    async fn a_purged_user_is_anonymized_everywhere_with_one_replacement() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        fake.state()
            .requests
            .extend([record_by(user_id), record_by(user_id), record_by(other)]);
        fake.state().changes.extend([
            record_about(&[user_id], other),
            record_about(&[], user_id),
            record_about(&[other], other),
        ]);

        let response = usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        let replacement = response.data.unwrap().replacement_id().unwrap();
        assert_eq!(response.request_records, 2);
        assert_eq!(response.change_records, 2);
        let state = fake.state();
        assert!(
            state.requests[..2]
                .iter()
                .all(|record| { record.actor_id() == Some(replacement) && record.ip().is_none() })
        );
        assert_eq!(state.requests[2].actor_id(), Some(other));
        assert_eq!(state.changes[0].subject_ids(), &[replacement]);
        assert_eq!(
            state.changes[0].before(),
            Some(
                &json!({ "name": "[anonymized]", "phone": "[anonymized]", "types": ["producer"] })
            )
        );
        assert_eq!(state.changes[1].actor_id(), Some(replacement));
        assert_eq!(state.changes[2].subject_ids(), &[other]);
        assert!(state.changes[2].anonymized_at().is_none());
    }

    #[tokio::test]
    async fn records_the_subject_the_inbox_and_one_action_with_counts_only() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        fake.state().requests.push(record_by(user_id));

        usecase(&fake)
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
        assert_eq!(action.entity_id, state.purged[0].replacement_id().unwrap());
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
    async fn a_redelivery_after_a_crash_reuses_the_replacement_and_resumes() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let stored = PurgedSubject::new(SubjectKind::User, user_id, Utc::now()).unwrap();
        fake.state().purged.push(stored.clone());
        fake.state().requests.push(record_by(user_id));

        usecase(&fake)
            .handle(
                &Caller::system(None),
                request(SubjectKind::User, user_id, Uuid::now_v7()),
            )
            .await
            .unwrap();

        let state = fake.state();
        assert_eq!(state.purged.len(), 1);
        assert_eq!(state.requests[0].actor_id(), stored.replacement_id());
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
