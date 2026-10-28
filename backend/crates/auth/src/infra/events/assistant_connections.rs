use async_trait::async_trait;
use serde::de::DeserializeOwned;
use shared_kernel::Caller;
use shared_kernel::events::{
    CompanyAssistantDisabled, CompanyPurged, CompanyRemoved, Event, EventEnvelope, EventSubscriber,
    InboxEntry, UserPurged, UserRemoved,
};

use crate::application::repositories::traits::assistant_repository::{
    ConnectionOwner, ConnectionsEnd,
};
use crate::application::usecases::assistant::purge_of::{
    PurgeConnectionsRequest, PurgeConnectionsUseCase,
};
use crate::application::usecases::assistant::revoke_of::{
    RevokeConnectionsRequest, RevokeConnectionsUseCase,
};
use crate::enterprise::entities::assistant_connection::CompanyRemovalReason;

type Error = Box<dyn std::error::Error + Send + Sync>;

pub enum Effect {
    Revoke(
        RevokeConnectionsUseCase,
        fn(&EventEnvelope) -> Result<ConnectionsEnd, Error>,
    ),
    Purge(
        PurgeConnectionsUseCase,
        fn(&EventEnvelope) -> Result<ConnectionOwner, Error>,
    ),
}

pub struct AssistantConnectionsSubscriber {
    name: &'static str,
    event_type: &'static str,
    action: &'static str,
    effect: Effect,
}

fn decode<E: Event + DeserializeOwned>(event: &EventEnvelope) -> Result<E, Error> {
    event
        .decode()
        .map_err(|_| format!("could not decode the {} payload", event.event_type).into())
}

impl AssistantConnectionsSubscriber {
    pub fn company_assistant_disabled(usecase: RevokeConnectionsUseCase) -> Self {
        Self {
            name: "auth.assistant.CompanyAssistantDisabled",
            event_type: CompanyAssistantDisabled::TYPE,
            action: "auth.company_assistant_disabled",
            effect: Effect::Revoke(usecase, |event| {
                decode::<CompanyAssistantDisabled>(event).map(|payload| {
                    ConnectionsEnd::CompanyLeft(
                        payload.company_id,
                        CompanyRemovalReason::CompanyDisabled,
                    )
                })
            }),
        }
    }

    pub fn company_removed(usecase: RevokeConnectionsUseCase) -> Self {
        Self {
            name: "auth.assistant.CompanyRemoved",
            event_type: CompanyRemoved::TYPE,
            action: "auth.company_removed",
            effect: Effect::Revoke(usecase, |event| {
                decode::<CompanyRemoved>(event).map(|payload| {
                    ConnectionsEnd::CompanyLeft(
                        payload.company_id,
                        CompanyRemovalReason::CompanyRemoved,
                    )
                })
            }),
        }
    }

    pub fn user_removed(usecase: RevokeConnectionsUseCase) -> Self {
        Self {
            name: "auth.assistant.UserRemoved",
            event_type: UserRemoved::TYPE,
            action: "auth.user_removed",
            effect: Effect::Revoke(usecase, |event| {
                decode::<UserRemoved>(event)
                    .map(|payload| ConnectionsEnd::UserRemoved(payload.user_id))
            }),
        }
    }

    pub fn company_purged(usecase: PurgeConnectionsUseCase) -> Self {
        Self {
            name: "auth.assistant.CompanyPurged",
            event_type: CompanyPurged::TYPE,
            action: "auth.company_purged",
            effect: Effect::Purge(usecase, |event| {
                decode::<CompanyPurged>(event)
                    .map(|payload| ConnectionOwner::Company(payload.company_id))
            }),
        }
    }

    pub fn user_purged(usecase: PurgeConnectionsUseCase) -> Self {
        Self {
            name: "auth.assistant.UserPurged",
            event_type: UserPurged::TYPE,
            action: "auth.user_purged",
            effect: Effect::Purge(usecase, |event| {
                decode::<UserPurged>(event).map(|payload| ConnectionOwner::User(payload.user_id))
            }),
        }
    }
}

#[async_trait]
impl EventSubscriber for AssistantConnectionsSubscriber {
    fn name(&self) -> &'static str {
        self.name
    }

    fn event_type(&self) -> &'static str {
        self.event_type
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Error> {
        let caller = Caller::system(event.request_id);
        let inbox = InboxEntry {
            event_id: event.id,
            subscriber: self.name,
        };
        let changed = match &self.effect {
            Effect::Revoke(usecase, end) => usecase
                .handle(
                    &caller,
                    RevokeConnectionsRequest {
                        end: end(event)?,
                        action: self.action,
                        inbox,
                    },
                )
                .await?
                .data
                .len() as i64,
            Effect::Purge(usecase, owner) => {
                usecase
                    .handle(
                        &caller,
                        PurgeConnectionsRequest {
                            owner: owner(event)?,
                            action: self.action,
                            inbox,
                        },
                    )
                    .await?
                    .data
            }
        };
        tracing::debug!(event_id = %event.id, changed, "{} handled", self.name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::connection;

    #[tokio::test]
    async fn disabling_the_assistant_revokes_the_companys_connections() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        let subscriber = AssistantConnectionsSubscriber::company_assistant_disabled(
            RevokeConnectionsUseCase::new(repository.clone()),
        );
        let event = EventEnvelope::new(
            &Caller::system(None),
            &CompanyAssistantDisabled {
                company_id: stored.companies[0].company_id,
            },
        );

        subscriber.handle(&event).await.unwrap();

        assert!(
            repository
                .connection(stored.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert!(repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.assistant.CompanyAssistantDisabled",
        }));
        assert_eq!(
            repository.actions()[0].action,
            "auth.company_assistant_disabled"
        );
    }

    #[tokio::test]
    async fn a_removed_user_loses_every_connection() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        let subscriber = AssistantConnectionsSubscriber::user_removed(
            RevokeConnectionsUseCase::new(repository.clone()),
        );

        subscriber
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &UserRemoved {
                    user_id: stored.user_id,
                },
            ))
            .await
            .unwrap();

        assert!(
            repository
                .connection(stored.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
    }

    #[tokio::test]
    async fn a_purged_company_has_its_connections_deleted() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        let subscriber = AssistantConnectionsSubscriber::company_purged(
            PurgeConnectionsUseCase::new(repository.clone()),
        );

        subscriber
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &CompanyPurged {
                    company_id: stored.companies[0].company_id,
                },
            ))
            .await
            .unwrap();

        assert!(repository.connections().is_empty());
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeAssistantRepository::default());
        let subscriber = AssistantConnectionsSubscriber::user_purged(PurgeConnectionsUseCase::new(
            repository.clone(),
        ));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &UserPurged {
                user_id: Uuid::now_v7(),
            },
        );
        event.payload["user_id"] = serde_json::json!(11222333000181_i64);

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert!(!error.contains("11222333000181"), "{error}");
        assert!(!repository.inbox_contains(&InboxEntry {
            event_id: event.id,
            subscriber: "auth.assistant.UserPurged",
        }));
    }
}
