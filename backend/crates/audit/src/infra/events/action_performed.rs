use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, EventSubscriber};

use crate::application::usecases::change_record::register::{
    RegisterChangeRecordRequest, RegisterChangeRecordUseCase,
};

pub(crate) struct ActionPerformedSubscriber {
    usecase: RegisterChangeRecordUseCase,
}

impl ActionPerformedSubscriber {
    pub(crate) fn new(usecase: RegisterChangeRecordUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ActionPerformedSubscriber {
    fn name(&self) -> &'static str {
        "audit.ActionPerformed"
    }

    fn event_type(&self) -> &'static str {
        ActionPerformed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<ActionPerformed>()
            .map_err(|_| "invalid ActionPerformed payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                RegisterChangeRecordRequest {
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
            "ActionPerformed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::Actor;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::application::usecases::support::owner;
    use crate::enterprise::value_objects::ActorKind;

    fn subscriber(fake: &std::sync::Arc<FakeAudit>) -> ActionPerformedSubscriber {
        ActionPerformedSubscriber::new(RegisterChangeRecordUseCase::new(fake.clone(), fake.clone()))
    }

    fn event(actor: &Actor) -> EventEnvelope {
        ActionPerformed::new(actor, "party.partner.register", "partner", Uuid::now_v7())
            .after(json!({ "name": "Ana" }))
            .personal_fields(["/name"])
            .envelope()
    }

    #[tokio::test]
    async fn registers_the_change_once_per_event() {
        let fake = FakeAudit::new();
        let actor = owner(Uuid::now_v7());
        let event = event(&actor);
        let subscriber = subscriber(&fake);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let state = fake.state();
        assert_eq!(state.changes.len(), 1);
        let stored = &state.changes[0];
        assert_eq!(stored.id(), event.id);
        assert_eq!(stored.company_id(), Some(actor.company_id()));
        assert_eq!(stored.actor_kind(), ActorKind::User);
        assert_eq!(stored.actor_id(), actor.user_id());
        assert_eq!(stored.personal_fields(), &["/name".to_string()]);
        assert!(state.actions.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let fake = FakeAudit::new();
        let mut event = event(&owner(Uuid::now_v7()));
        event.payload = json!({ "action": 1 });

        assert!(subscriber(&fake).handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_to_action_performed_with_a_stable_name() {
        let subscriber = subscriber(&FakeAudit::new());

        assert_eq!(subscriber.name(), "audit.ActionPerformed");
        assert_eq!(subscriber.event_type(), "ActionPerformed");
    }
}
