use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, PartnerPurged};

use crate::application::usecases::anonymize_records::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase, Purged,
};

pub struct PartnerPurgedSubscriber {
    usecase: AnonymizeRecordsUseCase,
}

impl PartnerPurgedSubscriber {
    pub fn new(usecase: AnonymizeRecordsUseCase) -> Self {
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
        let payload: PartnerPurged = event
            .decode()
            .map_err(|_| "could not decode the PartnerPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                AnonymizeRecordsRequest {
                    purged: Purged::Partner {
                        partner_id: payload.partner_id,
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
            "PartnerPurged handled"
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
    use crate::application::usecases::fixtures::change_record_fields;
    use crate::enterprise::entities::change_record::{ANONYMIZED, ChangeRecord};

    #[tokio::test]
    async fn anonymizes_the_changes_about_the_purged_partner_in_its_company() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let mut fields = change_record_fields(Some(company_id), CallerKind::System, Utc::now());
        fields.subject_ids = vec![partner_id];
        let changes = Arc::new(FakeChangeRecordRepository::with(vec![
            ChangeRecord::new(fields).unwrap(),
        ]));
        let subjects = Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            changes.clone(),
        ));
        let subscriber =
            PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));

        subscriber
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &PartnerPurged {
                    partner_id,
                    company_id,
                },
            ))
            .await
            .unwrap();

        assert_eq!(changes.all()[0].after().unwrap()["name"], ANONYMIZED);
        assert_eq!(subjects.actions()[0].company_id, Some(company_id));
    }

    fn subjects() -> Arc<FakePurgedSubjectRepository> {
        Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            Arc::new(FakeChangeRecordRepository::default()),
        ))
    }

    #[tokio::test]
    async fn the_same_event_twice_anonymizes_once() {
        let subjects = subjects();
        let subscriber =
            PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(subjects.actions().len(), 1);
        assert!(subjects.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.PartnerPurged",
        }));
    }

    #[tokio::test]
    async fn a_payload_of_another_shape_is_an_error_and_anonymizes_nothing() {
        let subjects = subjects();
        let subscriber =
            PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "user_id": Uuid::now_v7() });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(subjects.subjects().is_empty());
        assert!(subjects.actions().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let subjects = subjects();
        let subscriber =
            PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &PartnerPurged {
                partner_id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
            },
        );
        event.payload["partner_id"] = serde_json::json!(52998224725_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("52998224725"), "{error}");
        assert!(subjects.actions().is_empty());
    }
}
