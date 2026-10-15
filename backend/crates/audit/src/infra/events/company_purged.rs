use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::anonymize_records::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase, Purged,
};

pub struct CompanyPurgedSubscriber {
    usecase: AnonymizeRecordsUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: AnonymizeRecordsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "audit.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                AnonymizeRecordsRequest {
                    purged: Purged::Company {
                        company_id: payload.company_id,
                    },
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            change_records = response.data.map(|counts| counts.change_records),
            "CompanyPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Utc;
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::change_record_repository::FakeChangeRecordRepository;
    use crate::application::repositories::fakes::purged_subject_repository::FakePurgedSubjectRepository;
    use crate::application::repositories::fakes::request_record_repository::FakeRequestRecordRepository;
    use crate::application::usecases::fixtures::change_record;

    #[tokio::test]
    async fn clears_the_states_of_the_changes_of_the_purged_company() {
        let company_id = Uuid::now_v7();
        let changes = Arc::new(FakeChangeRecordRepository::with(vec![change_record(
            Some(company_id),
            CallerKind::System,
            Utc::now(),
        )]));
        let subjects = Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            changes.clone(),
        ));
        let subscriber =
            CompanyPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));

        subscriber
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &CompanyPurged { company_id },
            ))
            .await
            .unwrap();

        let record = &changes.all()[0];
        assert_eq!(record.before(), None);
        assert_eq!(record.after(), None);
        assert_eq!(subjects.actions().len(), 1);
    }

    fn subjects() -> Arc<FakePurgedSubjectRepository> {
        Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            Arc::new(FakeChangeRecordRepository::default()),
        ))
    }

    #[tokio::test]
    async fn the_same_event_twice_clears_once() {
        let subjects = subjects();
        let subscriber =
            CompanyPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: Uuid::now_v7(),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(subjects.actions().len(), 1);
        assert!(subjects.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.CompanyPurged",
        }));
    }

    #[tokio::test]
    async fn a_payload_of_another_shape_is_an_error_and_clears_nothing() {
        let subjects = subjects();
        let subscriber =
            CompanyPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "partner_id": Uuid::now_v7() });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(subjects.subjects().is_empty());
        assert!(subjects.actions().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let subjects = subjects();
        let subscriber =
            CompanyPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: Uuid::now_v7(),
            },
        );
        event.payload["company_id"] = serde_json::json!(11222333000181_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("11222333000181"), "{error}");
        assert!(subjects.actions().is_empty());
    }
}
