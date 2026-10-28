use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, UseCaseError};

use super::revoke;
use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_connection::RevokeReason;
use crate::enterprise::value_objects::secret::SecretHash;

pub struct RevokeTokenRequest {
    pub token: String,
    pub client_id: Option<String>,
}

pub struct RevokeTokenResponse {
    pub data: bool,
}

pub struct RevokeTokenUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl RevokeTokenUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RevokeTokenRequest,
    ) -> Result<RevokeTokenResponse, UseCaseError> {
        let found = self
            .assistant_repository
            .find_token(&SecretHash::of(&request.token))
            .await?
            .filter(|(_, connection)| {
                connection.revoked_at.is_none()
                    && request
                        .client_id
                        .as_deref()
                        .is_none_or(|client_id| client_id == connection.client_id)
            });
        let Some((_, connection)) = found else {
            return Ok(RevokeTokenResponse { data: false });
        };
        revoke(
            self.assistant_repository.as_ref(),
            caller,
            "auth.assistant_connection.revoke",
            &connection,
            RevokeReason::OauthRevoke,
            Utc::now(),
        )
        .await?;
        Ok(RevokeTokenResponse { data: true })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{anonymous, connection, token};
    use crate::enterprise::entities::assistant_connection::TokenKind;

    #[tokio::test]
    async fn revoking_either_token_ends_the_connection() {
        for kind in [TokenKind::Access, TokenKind::Refresh] {
            let connection = connection(Uuid::now_v7(), Uuid::now_v7());
            let (text, stored) = token(&connection, kind);
            let repository = Arc::new(FakeAssistantRepository::with(
                vec![],
                vec![connection.clone()],
                vec![stored],
            ));

            let revoked = RevokeTokenUseCase::new(repository.clone())
                .handle(
                    &anonymous(),
                    RevokeTokenRequest {
                        token: text,
                        client_id: Some(connection.client_id.clone()),
                    },
                )
                .await
                .unwrap()
                .data;

            assert!(revoked);
            assert!(
                repository
                    .connection(connection.id)
                    .unwrap()
                    .revoked_at
                    .is_some()
            );
            assert_eq!(
                repository.actions()[0].company_id,
                Some(connection.companies[0].company_id)
            );
        }
    }

    #[tokio::test]
    async fn an_unknown_token_or_another_client_changes_nothing() {
        let connection = connection(Uuid::now_v7(), Uuid::now_v7());
        let (text, stored) = token(&connection, TokenKind::Access);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![connection.clone()],
            vec![stored],
        ));
        let usecase = RevokeTokenUseCase::new(repository.clone());

        for request in [
            RevokeTokenRequest {
                token: "sca_unknown".to_string(),
                client_id: None,
            },
            RevokeTokenRequest {
                token: text,
                client_id: Some("https://claude.ai/other".to_string()),
            },
        ] {
            assert!(!usecase.handle(&anonymous(), request).await.unwrap().data);
        }
        assert!(
            repository
                .connection(connection.id)
                .unwrap()
                .revoked_at
                .is_none()
        );
    }
}
