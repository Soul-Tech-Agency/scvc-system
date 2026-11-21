use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::RequestHandled;
use shared_kernel::{Caller, CallerKind, DomainError, UseCaseError};
use uuid::Uuid;

use super::super::{MAX_REGISTER_ATTEMPTS, purged_while_registering, require_system};
use crate::application::repositories::traits::purged_subject_repository::PurgedSubjectRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::application::repositories::traits::{LateCheck, RegisterOutcome};
use crate::enterprise::entities::{RequestRecord, RequestRecordFields};
use crate::enterprise::value_objects::ActorKind;

pub(crate) struct RegisterRequestRecordRequest {
    pub(crate) id: Uuid,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) actor: CallerKind,
    pub(crate) event: RequestHandled,
}

pub(crate) struct RegisterRequestRecordResponse {
    pub(crate) data: RequestRecord,
    pub(crate) registered: bool,
}

pub(crate) struct RegisterRequestRecordUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
    purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
}

impl RegisterRequestRecordUseCase {
    pub(crate) fn new(
        request_record_repository: Arc<dyn RequestRecordRepository>,
        purged_subject_repository: Arc<dyn PurgedSubjectRepository>,
    ) -> Self {
        Self {
            request_record_repository,
            purged_subject_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: RegisterRequestRecordRequest,
    ) -> Result<RegisterRequestRecordResponse, UseCaseError> {
        require_system(caller)?;

        let (actor_kind, actor_id) = ActorKind::of(&request.actor);
        let event = request.event;
        let status = i16::try_from(event.status)
            .map_err(|_| DomainError::invalid("status", "Status HTTP inválido."))?;
        let record = RequestRecord::new(RequestRecordFields {
            id: request.id,
            request_id: event.request_id,
            company_id: event.company_id,
            actor_kind,
            actor_id,
            method: event.method,
            route: event.route,
            params: event.params,
            status,
            duration_ms: i32::try_from(event.duration_ms).unwrap_or(i32::MAX),
            ip: event.ip,
            user_agent: event.user_agent,
            occurred_at: request.occurred_at,
            anonymized_at: None,
        })?;
        let ids = record.checked_ids();

        for _ in 0..MAX_REGISTER_ATTEMPTS {
            let purged = self.purged_subject_repository.find(&ids).await?;
            let mut candidate = record.clone();
            candidate.apply_purged(&purged, Utc::now());
            let outcome = self
                .request_record_repository
                .register(
                    &candidate,
                    LateCheck {
                        ids: &ids,
                        purged: purged.len(),
                    },
                )
                .await?;
            match outcome {
                RegisterOutcome::Inserted | RegisterOutcome::Duplicate => {
                    return Ok(RegisterRequestRecordResponse {
                        data: candidate,
                        registered: outcome == RegisterOutcome::Inserted,
                    });
                }
                RegisterOutcome::Stale => continue,
            }
        }
        Err(purged_while_registering())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::RepositoryError;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::{is_forbidden, user_caller};
    use crate::enterprise::entities::PurgedSubject;
    use crate::enterprise::value_objects::SubjectKind;

    fn request(actor: CallerKind) -> RegisterRequestRecordRequest {
        RegisterRequestRecordRequest {
            id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            actor,
            event: RequestHandled {
                request_id: Uuid::now_v7(),
                actor,
                company_id: Some(Uuid::now_v7()),
                method: "GET".into(),
                route: "/partners".into(),
                params: json!({ "search": "[anonymized]" }),
                status: 200,
                duration_ms: 8,
                ip: Some("10.0.0.1".into()),
                user_agent: Some("Firefox".into()),
            },
        }
    }

    fn usecase(fake: &Arc<FakeAudit>) -> RegisterRequestRecordUseCase {
        RegisterRequestRecordUseCase::new(fake.clone(), fake.clone())
    }

    #[tokio::test]
    async fn registers_the_request_with_the_events_id_and_time() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let request = request(CallerKind::User(user_id));
        let id = request.id;

        let response = usecase(&fake)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(response.registered);
        let state = fake.state();
        let stored = &state.requests[0];
        assert_eq!(stored.id(), id);
        assert_eq!(stored.actor_kind(), ActorKind::User);
        assert_eq!(stored.actor_id(), Some(user_id));
        assert_eq!(stored.ip(), Some("10.0.0.1"));
        assert!(state.actions.is_empty());
    }

    #[tokio::test]
    async fn the_same_event_twice_registers_once() {
        let fake = FakeAudit::new();
        let first = request(CallerKind::Anonymous);
        let again = RegisterRequestRecordRequest {
            id: first.id,
            occurred_at: first.occurred_at,
            actor: first.actor,
            event: first.event.clone(),
        };

        usecase(&fake)
            .handle(&Caller::system(None), first)
            .await
            .unwrap();
        let response = usecase(&fake)
            .handle(&Caller::system(None), again)
            .await
            .unwrap();

        assert!(!response.registered);
        assert_eq!(fake.state().requests.len(), 1);
    }

    #[tokio::test]
    async fn a_late_request_of_a_purged_user_arrives_anonymized() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::User, user_id, Utc::now()).unwrap();
        fake.state().purged.push(subject.clone());

        usecase(&fake)
            .handle(&Caller::system(None), request(CallerKind::User(user_id)))
            .await
            .unwrap();

        let state = fake.state();
        let stored = &state.requests[0];
        assert_eq!(stored.actor_id(), subject.replacement_id());
        assert!(stored.ip().is_none());
        assert!(stored.user_agent().is_none());
        assert!(stored.anonymized_at().is_some());
    }

    #[tokio::test]
    async fn a_purge_that_lands_during_the_check_is_applied_on_the_retry() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let subject = PurgedSubject::new(SubjectKind::User, user_id, Utc::now()).unwrap();
        fake.state().purge_between_check_and_insert = Some(subject.clone());

        usecase(&fake)
            .handle(&Caller::system(None), request(CallerKind::User(user_id)))
            .await
            .unwrap();

        assert_eq!(
            fake.state().requests[0].actor_id(),
            subject.replacement_id()
        );
    }

    #[tokio::test]
    async fn gives_up_after_three_stale_checks_so_the_event_is_retried() {
        let fake = FakeAudit::new();
        fake.state().stale = 3;

        let result = usecase(&fake)
            .handle(&Caller::system(None), request(CallerKind::Anonymous))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(fake.state().requests.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_status_out_of_range() {
        let fake = FakeAudit::new();
        let mut request = request(CallerKind::Anonymous);
        request.event.status = 1000;

        assert!(
            usecase(&fake)
                .handle(&Caller::system(None), request)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn caps_a_huge_duration() {
        let fake = FakeAudit::new();
        let mut request = request(CallerKind::Anonymous);
        request.event.duration_ms = u64::MAX;

        usecase(&fake)
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert_eq!(fake.state().requests[0].duration_ms(), i32::MAX);
    }

    #[tokio::test]
    async fn only_the_system_registers() {
        let fake = FakeAudit::new();

        let result = usecase(&fake)
            .handle(&user_caller(), request(CallerKind::Anonymous))
            .await;

        assert!(is_forbidden(&result));
    }
}
