use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};

use super::claim_confirmed_item::ItemRun;
use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::enterprise::entities::assistant_confirmation::{ItemState, answer_summary};

pub struct FinishConfirmedItemRequest {
    pub run: ItemRun,
    pub status: u16,
    pub response: Value,
}

pub struct FinishConfirmedItemResponse;

pub struct FinishConfirmedItemUseCase {
    confirmation_repository: Arc<dyn AssistantConfirmationRepository>,
}

impl FinishConfirmedItemUseCase {
    pub fn new(confirmation_repository: Arc<dyn AssistantConfirmationRepository>) -> Self {
        Self {
            confirmation_repository,
        }
    }

    pub async fn handle(
        &self,
        _actor: &Actor,
        request: FinishConfirmedItemRequest,
    ) -> Result<FinishConfirmedItemResponse, UseCaseError> {
        let FinishConfirmedItemRequest {
            run,
            status,
            response,
        } = request;
        let response = answer_summary(&response);
        let state = match status {
            200..=299 => ItemState::Done { status, response },
            400..=499 => ItemState::Failed { status, response },
            _ => return Ok(FinishConfirmedItemResponse),
        };
        self.confirmation_repository
            .finish_item(run.confirmation_id, run.index, &state, Utc::now())
            .await?;
        Ok(FinishConfirmedItemResponse)
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_confirmation_repository::FakeAssistantConfirmationRepository;
    use crate::application::usecases::fixtures::{restricted, secret};
    use crate::enterprise::entities::assistant_confirmation::{
        AssistantConfirmation, ConfirmationOwner, ItemInput,
    };

    async fn running() -> (Arc<FakeAssistantConfirmationRepository>, ItemRun) {
        let repository = Arc::new(FakeAssistantConfirmationRepository::default());
        let owner = ConfirmationOwner {
            user_id: Uuid::now_v7(),
            company_id: Uuid::now_v7(),
            connection_id: Uuid::now_v7(),
        };
        let item = ItemInput {
            method: "POST".to_string(),
            path: "/titles".to_string(),
            body: json!({}),
            summary: None,
        };
        let (_, mut confirmation) =
            AssistantConfirmation::issue(owner, "tool", &[item], false, &secret(1), Utc::now())
                .unwrap();
        confirmation.items[0].state = ItemState::Running {
            started_at: DateTime::UNIX_EPOCH,
        };
        let run = ItemRun {
            confirmation_id: confirmation.id,
            index: 0,
        };
        repository.register(&confirmation).await.unwrap();
        (repository, run)
    }

    async fn finish(
        repository: &Arc<FakeAssistantConfirmationRepository>,
        run: ItemRun,
        status: u16,
    ) {
        FinishConfirmedItemUseCase::new(repository.clone())
            .handle(
                &restricted(Uuid::now_v7(), &[]),
                FinishConfirmedItemRequest {
                    run,
                    status,
                    response: json!({
                        "data": { "id": "a1", "name": "Ana", "document": "390.533.447-05" },
                        "error": { "code": "invalid", "message": "Inválido.", "field": "name" }
                    }),
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_success_is_done_and_a_refusal_is_failed_with_only_a_summary_of_its_answer() {
        for (status, state) in [(201, "done"), (422, "failed")] {
            let (repository, run) = running().await;
            finish(&repository, run, status).await;
            let stored = repository.state(run.confirmation_id, 0);
            assert_eq!(stored.as_str(), state);
            assert!(matches!(
                stored,
                ItemState::Done { response, .. } | ItemState::Failed { response, .. }
                    if response == json!({
                        "data": { "id": "a1" },
                        "error": { "code": "invalid", "message": "Inválido." }
                    })
            ));
        }
    }

    #[tokio::test]
    async fn a_server_failure_leaves_the_item_unconfirmed() {
        let (repository, run) = running().await;
        finish(&repository, run, 500).await;
        assert_eq!(repository.state(run.confirmation_id, 0).as_str(), "running");
    }
}
