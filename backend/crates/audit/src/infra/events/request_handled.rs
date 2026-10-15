use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, RequestHandled};

use crate::application::usecases::request_record::register::{
    RegisterRequestRecordRequest, RegisterRequestRecordUseCase,
};

pub struct RequestHandledSubscriber {
    usecase: RegisterRequestRecordUseCase,
}

impl RequestHandledSubscriber {
    pub fn new(usecase: RegisterRequestRecordUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for RequestHandledSubscriber {
    fn name(&self) -> &'static str {
        "audit.RequestHandled"
    }

    fn event_type(&self) -> &'static str {
        RequestHandled::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let handled: RequestHandled = event.decode()?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                RegisterRequestRecordRequest {
                    event_id: event.id,
                    occurred_at: event.occurred_at,
                    handled,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            registered = response.data.is_some(),
            "RequestHandled handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;

    fn envelope(actor: CallerKind) -> EventEnvelope {
        let request_id = Uuid::now_v7();
        EventEnvelope::new(
            &Caller::system(Some(request_id)),
            &RequestHandled {
                request_id,
                actor,
                company_id: Some(Uuid::now_v7()),
                method: "GET".to_string(),
                route: "/partners".to_string(),
                params: json!({ "path": {}, "query": {} }),
                status: 200,
                duration_ms: 3,
                ip: None,
                user_agent: None,
            },
        )
    }

    #[tokio::test]
    async fn registers_the_request_once_under_the_event_id() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let subscriber =
            RequestHandledSubscriber::new(RegisterRequestRecordUseCase::new(repository.clone()));
        let event = envelope(CallerKind::Anonymous);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let records = repository.all();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id(), event.id);
        assert_eq!(records[0].occurred_at(), event.occurred_at);
        assert!(repository.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.RequestHandled",
        }));
    }

    #[tokio::test]
    async fn a_payload_of_another_shape_is_an_error() {
        let repository = Arc::new(FakeRequestRecordRepository::default());
        let subscriber =
            RequestHandledSubscriber::new(RegisterRequestRecordUseCase::new(repository.clone()));
        let mut event = envelope(CallerKind::Anonymous);
        event.payload = json!({ "user_id": Uuid::now_v7() });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(repository.all().is_empty());
    }
}
