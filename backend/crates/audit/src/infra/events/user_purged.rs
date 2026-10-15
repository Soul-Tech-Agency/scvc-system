use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserPurged};

use crate::application::usecases::anonymize_records::{
    AnonymizeRecordsRequest, AnonymizeRecordsUseCase, Purged,
};

pub struct UserPurgedSubscriber {
    usecase: AnonymizeRecordsUseCase,
}

impl UserPurgedSubscriber {
    pub fn new(usecase: AnonymizeRecordsUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "audit.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserPurged = event
            .decode()
            .map_err(|_| "could not decode the UserPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                AnonymizeRecordsRequest {
                    purged: Purged::User {
                        user_id: payload.user_id,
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
            request_records = response.data.map(|counts| counts.request_records),
            change_records = response.data.map(|counts| counts.change_records),
            "UserPurged handled"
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
    use crate::application::usecases::fixtures::request_record;

    #[tokio::test]
    async fn anonymizes_the_records_of_the_purged_user_once() {
        let user_id = Uuid::now_v7();
        let requests = Arc::new(FakeRequestRecordRepository::with(vec![request_record(
            None,
            CallerKind::User(user_id),
            Utc::now(),
        )]));
        let subjects = Arc::new(FakePurgedSubjectRepository::new(
            requests.clone(),
            Arc::new(FakeChangeRecordRepository::default()),
        ));
        let subscriber = UserPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let event = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_ne!(requests.all()[0].actor_id(), Some(user_id));
        assert_eq!(subjects.actions().len(), 1);
        assert!(subjects.inbox_has(&InboxEntry {
            event_id: event.id,
            subscriber: "audit.UserPurged",
        }));
    }

    #[tokio::test]
    async fn a_payload_of_another_shape_is_an_error_and_anonymizes_nothing() {
        let subjects = Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            Arc::new(FakeChangeRecordRepository::default()),
        ));
        let subscriber = UserPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload = serde_json::json!({ "partner_id": Uuid::now_v7() });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(subjects.subjects().is_empty());
        assert!(subjects.actions().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let subjects = Arc::new(FakePurgedSubjectRepository::new(
            Arc::new(FakeRequestRecordRepository::default()),
            Arc::new(FakeChangeRecordRepository::default()),
        ));
        let subscriber = UserPurgedSubscriber::new(AnonymizeRecordsUseCase::new(subjects.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload["user_id"] = serde_json::json!(52998224725_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("52998224725"), "{error}");
        assert!(subjects.actions().is_empty());
    }
}
