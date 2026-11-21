use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPurged};

use crate::application::usecases::records::anonymize::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase,
};
use crate::enterprise::value_objects::SubjectKind;

pub(crate) struct PartnerPurgedSubscriber {
    usecase: AnonymizeRecordsUseCase,
}

impl PartnerPurgedSubscriber {
    pub(crate) fn new(usecase: AnonymizeRecordsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PartnerPurgedSubscriber {
    fn name(&self) -> &'static str {
        "audit.PartnerPurged"
    }

    fn event_type(&self) -> &'static str {
        PartnerPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload = event
            .decode::<PartnerPurged>()
            .map_err(|_| "invalid PartnerPurged payload")?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                AnonymizeRecordsRequest {
                    kind: SubjectKind::Partner,
                    subject_id: payload.partner_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            processed = response.data.is_some(),
            change_records = response.change_records,
            "PartnerPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeAudit;
    use crate::enterprise::entities::change_record::tests::record_about;

    fn subscriber(fake: &std::sync::Arc<FakeAudit>) -> PartnerPurgedSubscriber {
        PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(
            fake.clone(),
            fake.clone(),
            fake.clone(),
        ))
    }

    #[tokio::test]
    async fn anonymizes_the_partners_records_once_per_event() {
        let fake = FakeAudit::new();
        let partner_id = Uuid::now_v7();
        fake.state()
            .changes
            .push(record_about(&[partner_id], Uuid::now_v7()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id,
                company_id: Uuid::now_v7(),
            },
        );
        let subscriber = subscriber(&fake);

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        let state = fake.state();
        assert!(!state.changes[0].subject_ids().contains(&partner_id));
        assert_eq!(state.actions.len(), 1);
        assert!(state.inbox.contains(&(event.id, "audit.PartnerPurged")));
    }

    #[tokio::test]
    async fn rejects_a_malformed_payload() {
        let fake = FakeAudit::new();
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = json!({ "partner": "x" });

        assert!(subscriber(&fake).handle(&event).await.is_err());
    }

    #[test]
    fn subscribes_to_partner_purged_with_a_stable_name() {
        let subscriber = subscriber(&FakeAudit::new());

        assert_eq!(subscriber.name(), "audit.PartnerPurged");
        assert_eq!(subscriber.event_type(), "PartnerPurged");
    }
}
