use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitRepository,
};
use crate::enterprise::value_objects::period::Period;

type Owner = (Uuid, Uuid);

/// The exits of each company's owner, each with the moment it was registered.
#[derive(Default)]
pub struct FakeOwnerExitRepository {
    exits: HashMap<Owner, Vec<(DateTime<Utc>, OwnerExit)>>,
    asked: Mutex<Vec<Owner>>,
}

impl FakeOwnerExitRepository {
    pub fn with(mut self, owner: Owner, registered_at: DateTime<Utc>, exit: OwnerExit) -> Self {
        self.exits
            .entry(owner)
            .or_default()
            .push((registered_at, exit));
        self
    }

    /// Every company and owner read, by the list or by the count.
    pub fn asked(&self) -> Vec<Owner> {
        self.asked.lock().unwrap().clone()
    }

    fn of(&self, owner: Owner) -> Vec<(DateTime<Utc>, OwnerExit)> {
        self.asked.lock().unwrap().push(owner);
        self.exits.get(&owner).cloned().unwrap_or_default()
    }
}

#[async_trait]
impl OwnerExitRepository for FakeOwnerExitRepository {
    async fn list(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<Vec<OwnerExit>, RepositoryError> {
        Ok(self
            .of((company_id, owner_id))
            .into_iter()
            .map(|(_, exit)| exit)
            .filter(|exit| period.contains(exit.occurred_at))
            .take(usize::from(limit))
            .collect())
    }

    async fn count_since(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<i64, RepositoryError> {
        let count = self
            .of((company_id, owner_id))
            .iter()
            .filter(|(registered_at, exit)| *registered_at >= since && !exit.undone)
            .count();
        Ok(i64::try_from(count).unwrap())
    }
}
