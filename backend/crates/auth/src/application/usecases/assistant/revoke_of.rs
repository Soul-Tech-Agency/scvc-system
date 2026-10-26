use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::revoke;
use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, ConnectionOwner,
};
use crate::application::usecases::require_system;

fn subject(owner: ConnectionOwner) -> (&'static str, Uuid, Option<Uuid>) {
    match owner {
        ConnectionOwner::Company(id) => ("company", id, Some(id)),
        ConnectionOwner::User(id) => ("user", id, None),
    }
}

pub struct RevokeConnectionsRequest {
    pub owner: ConnectionOwner,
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
        let ids = self
            .assistant_repository
            .active_connection_ids(request.owner)
            .await?;
        if ids.is_empty() {
            self.assistant_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(RevokeConnectionsResponse { data: ids });
        }

        let (entity, entity_id, company_id) = subject(request.owner);
        let action = ActionPerformed {
            company_id,
            ..ActionPerformed::new(caller, request.action, entity, entity_id)
                .after(json!({ "assistant_connections": ids.len() }))
        };
        let revoked = self
            .assistant_repository
            .revoke_connections(request.owner, Utc::now(), &action, &request.inbox)
            .await?;
        Ok(RevokeConnectionsResponse {
            data: if revoked { ids } else { Vec::new() },
        })
    }
}

pub struct RevokeConnectionRequest {
    pub connection_id: Uuid,
    pub company_id: Uuid,
}

pub struct RevokeConnectionResponse {
    pub data: bool,
}

pub struct RevokeConnectionUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl RevokeConnectionUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RevokeConnectionRequest,
    ) -> Result<RevokeConnectionResponse, UseCaseError> {
        require_system(caller)?;
        let Some(connection) = self
            .assistant_repository
            .find_connection(request.company_id, request.connection_id)
            .await?
        else {
            return Ok(RevokeConnectionResponse { data: false });
        };
        revoke(
            self.assistant_repository.as_ref(),
            caller,
            &connection,
            "membership_lost",
            Utc::now(),
        )
        .await?;
        Ok(RevokeConnectionResponse { data: true })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, user_caller};

    fn request(owner: ConnectionOwner) -> RevokeConnectionsRequest {
        RevokeConnectionsRequest {
            owner,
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
        let first_delivery = request(ConnectionOwner::Company(company_id));
        let again = RevokeConnectionsRequest {
            inbox: first_delivery.inbox,
            ..request(ConnectionOwner::Company(company_id))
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
                request(ConnectionOwner::User(user_id)),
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
        let request = request(ConnectionOwner::Company(Uuid::now_v7()));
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
                    request(ConnectionOwner::Company(Uuid::now_v7()))
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn the_system_revokes_one_connection_of_a_former_member() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        let usecase = RevokeConnectionUseCase::new(repository.clone());
        let request = || RevokeConnectionRequest {
            connection_id: stored.id,
            company_id: stored.company_id,
        };

        assert!(
            usecase
                .handle(&Caller::system(None), request())
                .await
                .unwrap()
                .data
        );
        assert!(
            !usecase
                .handle(&Caller::system(None), request())
                .await
                .unwrap()
                .data
        );
        assert!(
            repository
                .connection(stored.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert!(matches!(
            usecase
                .handle(&user_caller(stored.user_id), request())
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
