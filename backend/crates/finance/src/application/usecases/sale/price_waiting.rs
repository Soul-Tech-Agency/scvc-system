use std::time::{Duration, Instant};

use shared_kernel::{Actor, UseCaseError};

use super::lousa::try_price;
use crate::application::usecases::{Ports, Repositories, require_system};

pub const AT_MOST: usize = 100;
const PAGE: i64 = 100;
const BUDGET: Duration = Duration::from_secs(60);

pub struct PriceWaitingLoadsRequest;

#[derive(Debug)]
pub struct PriceWaitingLoadsResponse {
    /// How many loads were priced.
    pub data: usize,
}

/// Tries again the loads of every company that still wait although a lousa is in effect at their
/// moment, oldest first. Only a priced load takes one of the places, so those that fail every day
/// never keep the others waiting.
pub struct PriceWaitingLoadsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl PriceWaitingLoadsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: PriceWaitingLoadsRequest,
    ) -> Result<PriceWaitingLoadsResponse, UseCaseError> {
        require_system(actor)?;
        let started = Instant::now();
        let mut priced = 0;
        let mut after = None;
        loop {
            let loads = self
                .repositories
                .sales
                .late_for_contract_lousa(after, PAGE)
                .await?;
            if loads.is_empty() {
                return Ok(PriceWaitingLoadsResponse { data: priced });
            }
            for load in loads {
                if priced == AT_MOST || started.elapsed() >= BUDGET {
                    return Ok(PriceWaitingLoadsResponse { data: priced });
                }
                after = Some((load.occurred_at(), load.id()));
                let system = Actor::system(actor.caller().request_id(), load.company_id());
                if try_price(&self.repositories, &self.ports, &system, load).await {
                    priced += 1;
                }
            }
        }
    }
}
