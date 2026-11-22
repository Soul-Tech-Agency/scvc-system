use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::actor_directory::ActorDirectory;

type DirectoryCall = (Vec<Uuid>, Vec<Uuid>, Uuid);

#[derive(Default)]
pub(crate) struct FakeActorDirectory {
    users: Mutex<HashMap<(Uuid, Uuid), String>>,
    keys: Mutex<HashMap<(Uuid, Uuid), String>>,
    calls: Mutex<Vec<DirectoryCall>>,
}

impl FakeActorDirectory {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn add_user(&self, company_id: Uuid, user_id: Uuid, name: &str) {
        self.users
            .lock()
            .unwrap()
            .insert((company_id, user_id), name.to_string());
    }

    pub(crate) fn add_key(&self, company_id: Uuid, key_id: Uuid, name: &str) {
        self.keys
            .lock()
            .unwrap()
            .insert((company_id, key_id), name.to_string());
    }

    pub(crate) fn calls(&self) -> Vec<DirectoryCall> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ActorDirectory for FakeActorDirectory {
    async fn names(
        &self,
        company_id: Uuid,
        user_ids: &[Uuid],
        key_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        self.calls
            .lock()
            .unwrap()
            .push((user_ids.to_vec(), key_ids.to_vec(), company_id));
        let users = self.users.lock().unwrap();
        let keys = self.keys.lock().unwrap();
        Ok(user_ids
            .iter()
            .filter_map(|id| {
                users
                    .get(&(company_id, *id))
                    .map(|name| (*id, name.clone()))
            })
            .chain(
                key_ids
                    .iter()
                    .filter_map(|id| keys.get(&(company_id, *id)).map(|name| (*id, name.clone()))),
            )
            .collect())
    }
}
