use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, ConnectionOwner,
};
use crate::application::usecases::require_system;

pub struct PurgeConnectionsRequest {
    pub owner: ConnectionOwner,
    pub action: &'static str,
    pub inbox: InboxEntry,
}

pub struct PurgeConnectionsResponse {
    pub data: i64,
}

pub struct PurgeConnectionsUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl PurgeConnectionsUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeConnectionsRequest,
    ) -> Result<PurgeConnectionsResponse, UseCaseError> {
        require_system(caller)?;
        let count = self
            .assistant_repository
            .count_connections(request.owner)
            .await?;
        if count == 0 {
            self.assistant_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeConnectionsResponse { data: 0 });
        }

        let (entity, entity_id, company_id) = match request.owner {
            ConnectionOwner::Company(id) => ("company", id, Some(id)),
            ConnectionOwner::User(id) => ("user", id, None),
        };
        let action = ActionPerformed {
            company_id,
            ..ActionPerformed::new(caller, request.action, entity, entity_id)
                .after(json!({ "assistant_connections": count }))
        };
        let purged = self
            .assistant_repository
            .purge_connections(request.owner, &action, &request.inbox)
            .await?;
        Ok(PurgeConnectionsResponse {
            data: if purged { count } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, token, user_caller};
    use crate::enterprise::entities::assistant_connection::TokenKind;

    fn request(owner: ConnectionOwner) -> PurgeConnectionsRequest {
        PurgeConnectionsRequest {
            owner,
            action: "auth.user_purged",
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.assistant.UserPurged",
            },
        }
    }

    #[tokio::test]
    async fn deletes_the_users_connections_and_their_tokens() {
        let user_id = Uuid::now_v7();
        let (mine, other) = (
            connection(user_id, Uuid::now_v7()),
            connection(Uuid::now_v7(), Uuid::now_v7()),
        );
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![mine.clone(), other.clone()],
            vec![
                token(&mine, TokenKind::Access).1,
                token(&other, TokenKind::Access).1,
            ],
        ));

        let purged = PurgeConnectionsUseCase::new(repository.clone())
            .handle(
                &Caller::system(None),
                request(ConnectionOwner::User(user_id)),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged, 1);
        assert_eq!(repository.connections(), std::slice::from_ref(&other));
        assert!(
            repository
                .tokens()
                .iter()
                .all(|stored| stored.connection_id == other.id)
        );
        assert_eq!(
            repository.actions()[0].after,
            Some(json!({ "assistant_connections": 1 }))
        );
    }

    #[tokio::test]
    async fn without_connections_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeAssistantRepository::default());
        let request = request(ConnectionOwner::Company(Uuid::now_v7()));
        let inbox = request.inbox;

        PurgeConnectionsUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(repository.inbox_contains(&inbox));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        assert!(matches!(
            PurgeConnectionsUseCase::new(Arc::new(FakeAssistantRepository::default()))
                .handle(
                    &user_caller(Uuid::now_v7()),
                    request(ConnectionOwner::User(Uuid::now_v7()))
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
