use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use shared_kernel::events::ActionPerformed;

use crate::application::repositories::traits::assistant_confirmation_repository::AssistantConfirmationRepository;
use crate::enterprise::entities::assistant_confirmation::{
    AssistantConfirmation, ConfirmationOwner, ItemState,
};
use crate::enterprise::value_objects::secret::SecretHash;

#[derive(Default)]
pub struct FakeAssistantConfirmationRepository {
    pub confirmations: Mutex<Vec<AssistantConfirmation>>,
    pub actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeAssistantConfirmationRepository {
    pub fn state(&self, confirmation_id: Uuid, index: i32) -> ItemState {
        self.confirmations
            .lock()
            .unwrap()
            .iter()
            .find(|confirmation| confirmation.id == confirmation_id)
            .and_then(|confirmation| {
                confirmation
                    .items
                    .iter()
                    .find(|item| item.index == index)
                    .map(|item| item.state.clone())
            })
            .unwrap()
    }

    fn update(&self, confirmation_id: Uuid, index: i32, from: &str, to: ItemState) -> bool {
        let mut confirmations = self.confirmations.lock().unwrap();
        let item = confirmations
            .iter_mut()
            .filter(|confirmation| confirmation.id == confirmation_id)
            .flat_map(|confirmation| confirmation.items.iter_mut())
            .find(|item| item.index == index && item.state.as_str() == from);
        match item {
            Some(item) => {
                item.state = to;
                true
            }
            None => false,
        }
    }
}

#[async_trait]
impl AssistantConfirmationRepository for FakeAssistantConfirmationRepository {
    async fn register(&self, confirmation: &AssistantConfirmation) -> Result<(), RepositoryError> {
        self.confirmations
            .lock()
            .unwrap()
            .push(confirmation.clone());
        Ok(())
    }

    async fn find_by_token(
        &self,
        token_hash: &SecretHash,
    ) -> Result<Option<AssistantConfirmation>, RepositoryError> {
        Ok(self
            .confirmations
            .lock()
            .unwrap()
            .iter()
            .find(|confirmation| &confirmation.token_hash == token_hash)
            .cloned())
    }

    async fn is_held_by(
        &self,
        token_hash: &SecretHash,
        owner: ConfirmationOwner,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .confirmations
            .lock()
            .unwrap()
            .iter()
            .any(|confirmation| {
                confirmation.token_hash == *token_hash && confirmation.owner == owner
            }))
    }

    async fn start_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        now: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.update(
            confirmation_id,
            index,
            "pending",
            ItemState::Running { started_at: now },
        ))
    }

    async fn finish_item(
        &self,
        confirmation_id: Uuid,
        index: i32,
        state: &ItemState,
        _now: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        self.update(confirmation_id, index, "running", state.clone());
        Ok(())
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<AssistantConfirmation>, RepositoryError> {
        Ok(self
            .confirmations
            .lock()
            .unwrap()
            .iter()
            .find(|confirmation| confirmation.id == id)
            .cloned())
    }

    async fn client_name(&self, _connection_id: Uuid) -> Result<Option<String>, RepositoryError> {
        Ok(Some("Claude".to_string()))
    }

    async fn decide(
        &self,
        confirmation: &AssistantConfirmation,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut confirmations = self.confirmations.lock().unwrap();
        let Some(stored) = confirmations.iter_mut().find(|stored| {
            stored.id == confirmation.id
                && stored.approval
                    == Some(crate::enterprise::entities::assistant_confirmation::Approval::Required)
        }) else {
            return Ok(false);
        };
        stored.approval = confirmation.approval;
        stored.decided_at = confirmation.decided_at;
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }
}
