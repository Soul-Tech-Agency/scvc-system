use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::owner_exit_repository::{
    OwnerExit, OwnerExitCount, OwnerExitRepository, OwnerExitTotal, OwnerExits,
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
    async fn in_period(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        period: &Period,
        limit: u8,
    ) -> Result<OwnerExits, RepositoryError> {
        let mut newest: Vec<OwnerExit> = self
            .of((company_id, owner_id))
            .into_iter()
            .map(|(_, exit)| exit)
            .filter(|exit| period.contains(exit.occurred_at))
            .collect();
        let mut totals = BTreeMap::<String, i64>::new();
        for exit in newest.iter().filter(|exit| !exit.undone) {
            *totals.entry(exit.product_name.clone()).or_default() += exit.quantity;
        }
        newest.truncate(usize::from(limit));
        Ok(OwnerExits {
            newest,
            totals: totals
                .into_iter()
                .map(|(product_name, quantity)| OwnerExitTotal {
                    product_name,
                    quantity,
                })
                .collect(),
        })
    }

    async fn count(
        &self,
        company_id: Uuid,
        owner_id: Uuid,
        since: DateTime<Utc>,
    ) -> Result<OwnerExitCount, RepositoryError> {
        let mut exits = self.of((company_id, owner_id));
        exits.retain(|(_, exit)| !exit.undone);
        let recent = exits
            .iter()
            .filter(|(registered_at, _)| *registered_at >= since)
            .count();
        Ok(OwnerExitCount {
            recent: i64::try_from(recent).unwrap(),
            standing: i64::try_from(exits.len()).unwrap(),
        })
    }
}
