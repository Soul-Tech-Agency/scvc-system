use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::{InboxEntry, RequestHandled};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::request_record::{RequestRecord, RequestRecordFields};

pub struct RegisterRequestRecordRequest {
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub handled: RequestHandled,
    pub inbox: InboxEntry,
}

pub struct RegisterRequestRecordResponse {
    pub data: Option<RequestRecord>,
}

pub struct RegisterRequestRecordUseCase {
    request_record_repository: Arc<dyn RequestRecordRepository>,
}

impl RegisterRequestRecordUseCase {
    pub fn new(request_record_repository: Arc<dyn RequestRecordRepository>) -> Self {
        Self {
            request_record_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RegisterRequestRecordRequest,
    ) -> Result<RegisterRequestRecordResponse, UseCaseError> {
        require_system(caller)?;
        let handled = request.handled;

        let record = RequestRecord::new(RequestRecordFields {
            id: request.event_id,
            request_id: handled.request_id,
            company_id: handled.company_id,
            actor: handled.actor,
            method: handled.method,
            route: handled.route,
            params: handled.params,
            status: i16::try_from(handled.status).unwrap_or(i16::MAX),
            duration_ms: i32::try_from(handled.duration_ms).unwrap_or(i32::MAX),
            ip: handled.ip,
            user_agent: handled.user_agent,
            assistant_connection_id: handled.assistant_connection_id,
            occurred_at: request.occurred_at,
        })?;

        let data = self
            .request_record_repository
            .register(record, Utc::now(), &request.inbox)
            .await?;

        Ok(RegisterRequestRecordResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;
    use crate::application::usecases::fixtures::inbox;
    use crate::enterprise::value_objects::actor_kind::ActorKind;
    use crate::enterprise::value_objects::purged_subject::PurgedSubject;

    fn handled(actor: CallerKind) -> RequestHandled {
        RequestHandled {
            request_id: Uuid::now_v7(),
            actor,
            company_id: Some(Uuid::now_v7()),
            method: "GET".to_string(),
            route: "/partners/{id}".to_string(),
            params: json!({ "path": { "id": "7" }, "query": { "search": "[anonymized]" } }),
            status: 200,
            duration_ms: 42,
            ip: Some("203.0.113.7".to_string()),
            user_agent: Some("Mozilla/5.0".to_string()),
            assistant_connection_id: None,
        }
    }

    fn request(handled: RequestHandled, inbox: InboxEntry) -> RegisterRequestRecordRequest {
        RegisterRequestRecordRequest {
            event_id: Uuid::now_v7(),
            occurred_at: Utc::now(),
            handled,
            inbox,
        }
    }

    #[tokio::test]
    async fn keeps_the_assistant_connection_the_request_carries() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let connection_id = Uuid::now_v7();
        let mut event = handled(CallerKind::User(Uuid::now_v7()));
        event.assistant_connection_id = Some(connection_id);

        RegisterRequestRecordUseCase::new(repository.clone())
            .handle(
                &Caller::system(Some(event.request_id)),
                request(event, inbox()),
            )
            .await
            .unwrap();

        assert_eq!(
            repository.all()[0].assistant_connection_id(),
            Some(connection_id)
        );
    }

    #[tokio::test]
    async fn registers_the_request_with_the_event_id_and_time() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let user_id = Uuid::now_v7();
        let event = handled(CallerKind::User(user_id));
        let request = request(event.clone(), inbox());
        let (event_id, occurred_at, entry) = (request.event_id, request.occurred_at, request.inbox);

        RegisterRequestRecordUseCase::new(repository.clone())
            .handle(&Caller::system(Some(event.request_id)), request)
            .await
            .unwrap();

        let records = repository.all();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.id(), event_id);
        assert_eq!(record.occurred_at(), occurred_at);
        assert_eq!(record.request_id(), event.request_id);
        assert_eq!(record.company_id(), event.company_id);
        assert_eq!(record.actor_kind(), ActorKind::User);
        assert_eq!(record.actor_id(), Some(user_id));
        assert_eq!(record.method(), "GET");
        assert_eq!(record.route(), "/partners/{id}");
        assert_eq!(record.params(), &event.params);
        assert_eq!(record.status(), 200);
        assert_eq!(record.duration_ms(), 42);
        assert_eq!(record.ip(), Some("203.0.113.7"));
        assert_eq!(record.user_agent(), Some("Mozilla/5.0"));
        assert!(repository.inbox_has(&entry));
    }

    #[tokio::test]
    async fn the_same_event_twice_creates_one_record() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let usecase = RegisterRequestRecordUseCase::new(repository.clone());
        let event = handled(CallerKind::Anonymous);
        let first = request(event.clone(), inbox());
        let again = RegisterRequestRecordRequest {
            event_id: first.event_id,
            occurred_at: first.occurred_at,
            handled: event,
            inbox: first.inbox,
        };

        let registered = usecase.handle(&Caller::system(None), first).await.unwrap();
        let repeated = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(registered.data.is_some());
        assert!(repeated.data.is_none());
        assert_eq!(repository.all().len(), 1);
    }

    #[tokio::test]
    async fn a_request_of_a_user_already_purged_arrives_anonymized() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let user_id = Uuid::now_v7();
        let purged = PurgedSubject::user(user_id);
        repository.anonymize(&purged, Utc::now());

        let response = RegisterRequestRecordUseCase::new(repository)
            .handle(
                &Caller::system(None),
                request(handled(CallerKind::User(user_id)), inbox()),
            )
            .await
            .unwrap();

        let record = response.data.unwrap();
        assert_eq!(record.actor_id(), purged.replacement_id());
        assert_eq!(record.ip(), None);
        assert_eq!(record.user_agent(), None);
        assert!(record.anonymized_at().is_some());
    }

    #[tokio::test]
    async fn a_duration_too_long_for_the_column_is_kept_at_its_largest_value() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let mut event = handled(CallerKind::Anonymous);
        event.duration_ms = u64::MAX;

        let record = RegisterRequestRecordUseCase::new(repository)
            .handle(&Caller::system(None), request(event, inbox()))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(record.duration_ms(), i32::MAX);
    }

    #[tokio::test]
    async fn only_the_system_registers_a_request() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let usecase = RegisterRequestRecordUseCase::new(repository.clone());

        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
        ] {
            assert!(matches!(
                usecase
                    .handle(
                        &Caller::new(None, kind),
                        request(handled(CallerKind::Anonymous), inbox())
                    )
                    .await,
                Err(UseCaseError::Forbidden("system"))
            ));
        }
        assert!(repository.all().is_empty());
    }

    #[tokio::test]
    async fn an_event_that_breaks_an_invariant_registers_nothing() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let mut event = handled(CallerKind::Anonymous);
        event.status = 0;

        let result = RegisterRequestRecordUseCase::new(repository.clone())
            .handle(&Caller::system(None), request(event, inbox()))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
        assert!(repository.all().is_empty());
    }
}
