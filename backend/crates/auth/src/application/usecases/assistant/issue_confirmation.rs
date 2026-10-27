use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::application::usecases::random_secret;
use crate::enterprise::entities::assistant_confirmation::{
    AssistantConfirmation, ConfirmationOwner, ItemInput, MAX_ITEMS, assistant_write_permission,
};

pub const TOO_MANY: &str = "Muitas solicitações do assistente. Tente novamente em instantes.";

pub fn owner_of(actor: &Actor) -> Result<ConfirmationOwner, UseCaseError> {
    let connection_id = actor
        .caller()
        .assistant_connection_id()
        .ok_or(UseCaseError::NotFound("route"))?;
    Ok(ConfirmationOwner {
        user_id: actor.caller().require_user()?,
        company_id: actor.company_id(),
        connection_id,
    })
}

pub struct IssueConfirmationRequest {
    pub tool: String,
    pub items: Vec<ItemInput>,
}

pub struct IssuedConfirmation {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub batch_sha256: String,
    pub item_sha256: Vec<String>,
}

pub struct IssueConfirmationResponse {
    pub data: IssuedConfirmation,
}

pub struct IssueConfirmationUseCase {
    confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
}

impl IssueConfirmationUseCase {
    pub fn new(confirmation_repository: Arc<dyn AssistantConfirmationRepository>) -> Self {
        Self {
            confirmation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: IssueConfirmationRequest,
    ) -> Result<IssueConfirmationResponse, UseCaseError> {
        let owner = owner_of(actor)?;
        for item in &request.items {
            if let Some(permission) = assistant_write_permission(&item.method, &item.path) {
                actor.require(permission)?;
            }
        }
        if request.items.len() > MAX_ITEMS {
            return Err(UseCaseError::RateLimited {
                code: "too_many_requests",
                message: TOO_MANY.to_string(),
            });
        }
        let (token, confirmation) = AssistantConfirmation::issue(
            owner,
            &request.tool,
            &request.items,
            &random_secret()?,
            Utc::now(),
        )?;
        self.confirmation_repository.register(&confirmation).await?;
        Ok(IssueConfirmationResponse {
            data: IssuedConfirmation {
                token,
                expires_at: confirmation.expires_at,
                batch_sha256: confirmation.batch_sha256,
                item_sha256: confirmation
                    .items
                    .into_iter()
                    .map(|item| item.item_sha256)
                    .collect(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_confirmation_repository::FakeAssistantConfirmationRepository;
    use crate::application::usecases::fixtures::{owner, restricted};
    use crate::enterprise::entities::assistant_confirmation::ItemState;

    fn item() -> ItemInput {
        ItemInput {
            method: "POST".to_string(),
            path: "/partners".to_string(),
            body: json!({ "name": "Ana" }),
        }
    }

    fn request(count: usize) -> IssueConfirmationRequest {
        IssueConfirmationRequest {
            tool: "party_preview_partners".to_string(),
            items: vec![item(); count],
        }
    }

    #[tokio::test]
    async fn stores_the_batch_bound_to_the_member_company_and_connection() {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let connection_id = Uuid::now_v7();
        let actor = restricted(Uuid::now_v7(), &["partner:create"])
            .with_assistant_connection(connection_id);

        let issued = IssueConfirmationUseCase::new(repository.clone())
            .handle(&actor, request(2))
            .await
            .unwrap()
            .data;

        assert!(issued.token.starts_with("scc_"));
        assert_eq!(issued.item_sha256.len(), 2);
        let stored = repository.confirmations.lock().unwrap()[0].clone();
        assert_eq!(
            stored.owner,
            ConfirmationOwner {
                user_id: actor.user_id().unwrap(),
                company_id: actor.company_id(),
                connection_id,
            }
        );
        assert_eq!(stored.batch_sha256, issued.batch_sha256);
        assert!(
            stored
                .items
                .iter()
                .all(|item| item.state == ItemState::Pending)
        );
    }

    #[tokio::test]
    async fn a_batch_over_one_hundred_items_is_refused_whole() {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let actor = restricted(Uuid::now_v7(), &["partner:create"])
            .with_assistant_connection(Uuid::now_v7());

        let error = IssueConfirmationUseCase::new(repository.clone())
            .handle(&actor, request(101))
            .await
            .err()
            .unwrap();

        assert!(matches!(
            error,
            UseCaseError::RateLimited {
                code: "too_many_requests",
                ..
            }
        ));
        assert!(repository.confirmations.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_item_needs_its_write_permission_in_the_connection_s_scope() {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let actor = restricted(Uuid::now_v7(), &["partner:read", "title:create"])
            .with_assistant_connection(Uuid::now_v7());

        let error = IssueConfirmationUseCase::new(repository.clone())
            .handle(&actor, request(1))
            .await
            .err()
            .unwrap();

        assert!(matches!(error, UseCaseError::Forbidden("partner:create")));
        assert!(repository.confirmations.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_an_assistant_caller_gets_a_confirmation() {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());

        let error = IssueConfirmationUseCase::new(repository.clone())
            .handle(&owner(Uuid::now_v7()), request(1))
            .await
            .err()
            .unwrap();

        assert!(matches!(error, UseCaseError::NotFound("route")));
        assert!(repository.confirmations.lock().unwrap().is_empty());
    }
}
