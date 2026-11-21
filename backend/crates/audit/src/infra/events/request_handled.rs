use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, RequestHandled};

use crate::application::usecases::request_record::register::{
    RegisterRequestRecordRequest, RegisterRequestRecordUseCase,
};

pub(crate) struct RequestHandledSubscriber {
    usecase: RegisterRequestRecordUseCase,
}

impl RequestHandledSubscriber {
    pub(crate) fn new(usecase: RegisterRequestRecordUseCase) -> Self {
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
        let payload = event
            .decode::<RequestHandled>()
            .map_err(|_| "invalid RequestHandled payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                RegisterRequestRecordRequest {
                    id: event.id,
                    occurred_at: event.occurred_at,
                    actor: event.actor,
                    event: payload,
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            registered = response.registered,
            anonymized = response.data.anonymized_at().is_some(),
            "RequestHandled handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;

    fn subscriber(fake: &std::sync::Arc<FakeAudit>) -> RequestHandledSubscriber {
        RequestHandledSubscriber::new(RegisterRequestRecordUseCase::new(
            fake.clone(),
            fake.clone(),
        ))
    }

    fn event(user_id: Uuid) -> EventEnvelope {
        let caller = Caller::new(Some(Uuid::now_v7()), CallerKind::User(user_id));
        EventEnvelope::new(
            &caller,
            &RequestHandled {
                request_id: caller.request_id().unwrap(),
                actor: *caller.kind(),
                company_id: Some(Uuid::now_v7()),
                method: "GET".into(),
                route: "/partners".into(),
                params: json!({}),
                status: 200,
                duration_ms: 3,
                ip: None,
                user_agent: None,
            },
        )
    }

    #[tokio::test]
    async fn registers_the_record_once_per_event() {
        let fake = FakeAudit::new();
        let user_id = Uuid::now_v7();
        let event = event(user_id);
        let subscriber = subscriber(&fake);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let state = fake.state();
        assert_eq!(state.requests.len(), 1);
        assert_eq!(state.requests[0].id(), event.id);
        assert_eq!(state.requests[0].actor_id(), Some(user_id));
        assert!(state.inbox.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let fake = FakeAudit::new();
        let mut event = event(Uuid::now_v7());
        event.payload = json!({ "route": 1 });

        assert!(subscriber(&fake).handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_to_request_handled_with_a_stable_name() {
        let subscriber = subscriber(&FakeAudit::new());

        assert_eq!(subscriber.name(), "audit.RequestHandled");
        assert_eq!(subscriber.event_type(), "RequestHandled");
    }
}
