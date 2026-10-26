use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::assistant_connection::AssistantConnection;

pub struct RemoveConnectionRequest {
    pub id: Uuid,
}

pub struct RemoveConnectionResponse {
    pub data: AssistantConnection,
}

pub struct RemoveConnectionUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl RemoveConnectionUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveConnectionRequest,
    ) -> Result<RemoveConnectionResponse, UseCaseError> {
        let user_id = actor.caller().require_user()?;
        let mut connection = self
            .assistant_repository
            .find_connection(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("assistant_connection"))?;
        if connection.user_id != user_id {
            actor.require_owner()?;
        }

        let now = Utc::now();
        let action = ActionPerformed::new(
            actor,
            "auth.assistant_connection.remove",
            "assistant_connection",
            connection.id,
        )
        .after(json!({ "client_id": connection.client_id, "user_id": connection.user_id }))
        .subject_ids([connection.user_id]);
        if !self
            .assistant_repository
            .revoke_connection(connection.id, now, &action)
            .await?
        {
            return Err(conflict(
                "conflict",
                "Esse assistente já tinha sido revogado.",
            ));
        }
        connection.revoked_at = Some(now);
        Ok(RemoveConnectionResponse { data: connection })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, integration};

    fn member(user_id: Uuid, company_id: Uuid, owner: bool) -> Actor {
        Actor::user(None, user_id, company_id, owner, BTreeSet::new())
    }

    fn setup(
        stored: &AssistantConnection,
    ) -> (Arc<FakeAssistantRepository>, RemoveConnectionUseCase) {
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![stored.clone()],
            vec![],
        ));
        (repository.clone(), RemoveConnectionUseCase::new(repository))
    }

    #[tokio::test]
    async fn a_member_revokes_his_own_connection() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (repository, usecase) = setup(&stored);

        let removed = usecase
            .handle(
                &member(stored.user_id, stored.company_id, false),
                RemoveConnectionRequest { id: stored.id },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.revoked_at.is_some());
        assert!(
            repository
                .connection(stored.id)
                .unwrap()
                .revoked_at
                .is_some()
        );
        assert_eq!(
            repository.actions()[0].action,
            "auth.assistant_connection.remove"
        );
    }

    #[tokio::test]
    async fn the_owner_revokes_another_members_connection() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (repository, usecase) = setup(&stored);

        usecase
            .handle(
                &member(Uuid::now_v7(), stored.company_id, true),
                RemoveConnectionRequest { id: stored.id },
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
    async fn another_member_cannot_revoke_it() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (repository, usecase) = setup(&stored);

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), stored.company_id, false),
                    RemoveConnectionRequest { id: stored.id },
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &integration(stored.company_id, &[]),
                    RemoveConnectionRequest { id: stored.id },
                )
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
        assert!(
            repository
                .connection(stored.id)
                .unwrap()
                .revoked_at
                .is_none()
        );
    }

    #[tokio::test]
    async fn another_companys_or_a_revoked_connection_is_not_found() {
        let stored = connection(Uuid::now_v7(), Uuid::now_v7());
        let (_, usecase) = setup(&stored);
        let owner_elsewhere = member(stored.user_id, Uuid::now_v7(), true);
        let owner = member(stored.user_id, stored.company_id, true);
        usecase
            .handle(&owner, RemoveConnectionRequest { id: stored.id })
            .await
            .unwrap();

        for actor in [owner_elsewhere, owner] {
            assert!(matches!(
                usecase
                    .handle(&actor, RemoveConnectionRequest { id: stored.id })
                    .await,
                Err(UseCaseError::NotFound("assistant_connection"))
            ));
        }
    }
}
