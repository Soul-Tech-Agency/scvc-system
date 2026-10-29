use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, ConnectionOwner, ConnectionsEnd,
};
use crate::application::usecases::require_system;

fn subject(owner: ConnectionOwner) -> (&'static str, Uuid, Option<Uuid>) {
    match owner {
        ConnectionOwner::Company(id) => ("company", id, Some(id)),
        ConnectionOwner::User(id) => ("user", id, None),
    }
}

pub struct RevokeConnectionsRequest {
    pub end: ConnectionsEnd,
    pub action: &'static str,
    pub inbox: InboxEntry,
}

pub struct RevokeConnectionsResponse {
    pub data: Vec<Uuid>,
}

pub struct RevokeConnectionsUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl RevokeConnectionsUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RevokeConnectionsRequest,
    ) -> Result<RevokeConnectionsResponse, UseCaseError> {
        require_system(caller)?;
        let owner = request.end.owner();
        let ids = self
            .assistant_repository
            .active_connection_ids(owner)
            .await?;
        if ids.is_empty() {
            self.assistant_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(RevokeConnectionsResponse { data: ids });
        }

        let (entity, entity_id, company_id) = subject(owner);
        let action = ActionPerformed {
            company_id,
            ..ActionPerformed::new(caller, request.action, entity, entity_id)
                .after(json!({ "assistant_connections": ids.len() }))
        };
        let revoked = self
            .assistant_repository
            .revoke_connections(request.end, Utc::now(), &action, &request.inbox)
            .await?;
        Ok(RevokeConnectionsResponse {
            data: if revoked { ids } else { Vec::new() },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, user_caller};
    use crate::enterprise::entities::assistant_connection::CompanyRemovalReason;

    fn request(end: ConnectionsEnd) -> RevokeConnectionsRequest {
        RevokeConnectionsRequest {
            end,
            action: "auth.company_assistant_disabled",
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.assistant.CompanyAssistantDisabled",
            },
        }
    }

    #[tokio::test]
    async fn revokes_every_connection_of_the_company_once() {
        let company_id = Uuid::now_v7();
        let (first, second, foreign) = (
            connection(Uuid::now_v7(), company_id),
            connection(Uuid::now_v7(), company_id),
            connection(Uuid::now_v7(), Uuid::now_v7()),
        );
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![first.clone(), second.clone(), foreign.clone()],
            vec![],
        ));
        let usecase = RevokeConnectionsUseCase::new(repository.clone());
        let first_delivery = request(ConnectionsEnd::CompanyLeft(
            company_id,
            CompanyRemovalReason::CompanyDisabled,
        ));
        let again = RevokeConnectionsRequest {
            inbox: first_delivery.inbox,
            ..request(ConnectionsEnd::CompanyLeft(
                company_id,
                CompanyRemovalReason::CompanyDisabled,
            ))
        };

        let revoked = usecase
            .handle(&Caller::system(None), first_delivery)
            .await
            .unwrap()
            .data;
        usecase.handle(&Caller::system(None), again).await.unwrap();

        assert_eq!(revoked.len(), 2);
        assert!(
            repository
                .connection(first.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert!(
            repository
                .connection(second.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert!(
            repository
                .connection(foreign.id)
                .unwrap()
                .revoked_at
                .is_none()
        );
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.company_assistant_disabled");
        assert_eq!(
            actions[0].after,
            Some(json!({ "assistant_connections": 2 }))
        );
    }

    #[tokio::test]
    async fn revokes_every_connection_of_a_user() {
        let user_id = Uuid::now_v7();
        let stored = connection(user_id, Uuid::now_v7());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));

        RevokeConnectionsUseCase::new(repository.clone())
            .handle(
                &Caller::system(None),
                request(ConnectionsEnd::UserRemoved(user_id)),
            )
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
    async fn without_connections_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeAssistantRepository::default());
        let request = request(ConnectionsEnd::CompanyLeft(
            Uuid::now_v7(),
            CompanyRemovalReason::CompanyDisabled,
        ));
        let inbox = request.inbox;

        RevokeConnectionsUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(repository.inbox_contains(&inbox));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_revokes() {
        let usecase = RevokeConnectionsUseCase::new(Arc::new(FakeAssistantRepository::default()));

        assert!(matches!(
            usecase
                .handle(
                    &user_caller(Uuid::now_v7()),
                    request(ConnectionsEnd::CompanyLeft(
                        Uuid::now_v7(),
                        CompanyRemovalReason::CompanyDisabled
                    ))
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
