use async_trait::async_trait;
use shared_kernel::Caller;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, UserConfirmed};

use crate::application::usecases::user::confirm::{ConfirmUserRequest, ConfirmUserUseCase};

pub struct UserConfirmedSubscriber {
    usecase: ConfirmUserUseCase,
}

impl UserConfirmedSubscriber {
    pub fn new(usecase: ConfirmUserUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for UserConfirmedSubscriber {
    fn name(&self) -> &'static str {
        "party.UserConfirmed"
    }

    fn event_type(&self) -> &'static str {
        UserConfirmed::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: UserConfirmed = event
            .decode()
            .map_err(|_| "could not decode the UserConfirmed payload")?;

        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                ConfirmUserRequest {
                    user_id: payload.user_id,
                    confirmed_at: event.occurred_at,
                    channel: payload.channel,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            confirmed = response.data.is_some(),
            "UserConfirmed handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::user_repository::FakeUserRepository;
    use crate::application::usecases::fixtures::unconfirmed_user;

    #[tokio::test]
    async fn confirms_the_user_at_the_time_of_the_event() {
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let event = EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &UserConfirmed {
                user_id: user.id(),
                channel: None,
            },
        );

        subscriber.handle(&event).await.unwrap();

        assert_eq!(
            repository.stored(user.id()).unwrap().confirmed_at(),
            Some(event.occurred_at)
        );
        assert_eq!(
            repository.inbox(),
            [InboxEntry {
                event_id: event.id,
                subscriber: "party.UserConfirmed"
            }]
        );
    }

    #[tokio::test]
    async fn handles_only_user_confirmed() {
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(Arc::new(
            FakeUserRepository::default(),
        )));

        assert_eq!(subscriber.event_type(), "UserConfirmed");
        assert_eq!(subscriber.name(), "party.UserConfirmed");
    }

    #[tokio::test]
    async fn a_payload_that_cannot_be_decoded_fails_so_the_event_is_retried() {
        let repository = Arc::new(FakeUserRepository::default());
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
                channel: None,
            },
        );
        event.payload = serde_json::json!({ "user": "not an id" });

        assert!(subscriber.handle(&event).await.is_err());
        assert!(repository.inbox().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeUserRepository::default());
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
                channel: None,
            },
        );
        event.payload["user_id"] = serde_json::json!(52998224725_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("52998224725"), "{error}");
        assert!(repository.inbox().is_empty());
    }

    #[tokio::test]
    async fn an_event_for_an_unknown_user_succeeds_and_is_recorded() {
        let repository = Arc::new(FakeUserRepository::default());
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: Uuid::now_v7(),
                channel: None,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(repository.inbox().len(), 1);
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_old_payload_without_the_channel_confirms_and_leaves_the_email_unproven() {
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: user.id(),
                channel: None,
            },
        );
        event.payload = serde_json::json!({ "user_id": user.id() });

        subscriber.handle(&event).await.unwrap();

        let stored = repository.stored(user.id()).unwrap();
        assert!(stored.is_confirmed());
        assert_eq!(stored.email_proven_at(), None);
    }

    #[tokio::test]
    async fn ac15_an_email_channel_payload_proves_the_email() {
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: user.id(),
                channel: None,
            },
        );
        event.payload = serde_json::json!({ "user_id": user.id(), "channel": "email" });

        subscriber.handle(&event).await.unwrap();

        assert_eq!(
            repository.stored(user.id()).unwrap().email_proven_at(),
            Some(event.occurred_at)
        );
    }

    #[tokio::test]
    async fn the_same_inbox_entry_twice_changes_nothing_the_second_time() {
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let repository = Arc::new(FakeUserRepository::with(vec![user.clone()]));
        let subscriber = UserConfirmedSubscriber::new(ConfirmUserUseCase::new(repository.clone()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: user.id(),
                channel: None,
            },
        );

        subscriber.handle(&event).await.unwrap();
        let after_first = repository.stored(user.id()).unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(repository.stored(user.id()).unwrap(), after_first);
        assert_eq!(repository.actions().len(), 1);
        assert_eq!(repository.inbox().len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn delivering_the_event_twice_confirms_once_in_the_database(pool: sqlx::PgPool) {
        crate::infra::database::testing::migrate(&pool).await;
        let user = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        let subscribers = super::super::subscribers(
            pool.clone(),
            std::sync::Arc::new(
                crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory(true),
            ),
            crate::application::usecases::fixtures::no_files(),
        );
        let repository =
            crate::infra::database::user_repository::PgUserRepository::new(pool.clone());
        let action = shared_kernel::events::ActionPerformed::new(
            &Caller::system(None),
            "party.user.register",
            "user",
            user.id(),
        );
        crate::application::repositories::traits::user_repository::UserRepository::register(
            &repository,
            &user,
            &action,
            &[],
        )
        .await
        .unwrap();
        let first = EventEnvelope::new(
            &Caller::system(None),
            &UserConfirmed {
                user_id: user.id(),
                channel: None,
            },
        );
        let mut later = first.clone();
        later.occurred_at += chrono::Duration::hours(1);

        for _ in 0..2 {
            subscribers[0].handle(&first).await.unwrap();
        }
        subscribers[0].handle(&later).await.unwrap();

        let confirmed_at_the_event_time: Option<bool> =
            sqlx::query_scalar("SELECT confirmed_at = $2 FROM party.users WHERE id = $1")
                .bind(user.id())
                .bind(first.occurred_at)
                .fetch_one(&pool)
                .await
                .unwrap();
        let confirmations: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE payload->'payload'->>'action' = 'party.user.confirm'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let inbox: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM party.inbox WHERE subscriber = 'party.UserConfirmed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(confirmed_at_the_event_time, Some(true));
        assert_eq!(confirmations, 1);
        assert_eq!(inbox, 1);
    }
}
