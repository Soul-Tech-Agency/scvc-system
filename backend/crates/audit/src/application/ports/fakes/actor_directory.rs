use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;

#[derive(Default)]
pub struct FakeActorDirectory {
    users: HashMap<Uuid, String>,
    keys: HashMap<(Uuid, Uuid), String>,
    calls: Mutex<Vec<Vec<Uuid>>>,
}

impl FakeActorDirectory {
    pub fn with_user(mut self, user_id: Uuid, name: &str) -> Self {
        self.users.insert(user_id, name.to_string());
        self
    }

    pub fn with_key(mut self, company_id: Uuid, key_id: Uuid, name: &str) -> Self {
        self.keys.insert((company_id, key_id), name.to_string());
        self
    }

    pub fn calls(&self) -> Vec<Vec<Uuid>> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ActorDirectory for FakeActorDirectory {
    async fn user_names(&self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.calls.lock().unwrap().push(ids.to_vec());
        Ok(ids
            .iter()
            .filter_map(|id| self.users.get(id).map(|name| (*id, name.clone())))
            .collect())
    }

    async fn integration_key_names(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.calls.lock().unwrap().push(ids.to_vec());
        Ok(ids
            .iter()
            .filter_map(|id| {
                self.keys
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .collect())
    }
}
