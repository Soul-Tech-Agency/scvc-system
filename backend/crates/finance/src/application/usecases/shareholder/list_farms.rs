use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::farm_debts::TITLE_READ;
use super::farm_owners::{FarmOwner, farm_owners};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::usecases::period_close::require_owner_user;
use crate::application::usecases::{Ports, Repositories};

pub struct ListShareholderFarmsRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderFarm {
    pub farm: FarmOwner,
    pub linked_by_name: Option<String>,
}

pub struct ListShareholderFarmsResponse {
    pub data: Vec<ShareholderFarm>,
}

pub struct ListShareholderFarmsUseCase {
    repositories: Repositories,
    ports: Ports,
    owners: Arc<dyn OwnerDirectory>,
}

pub(super) async fn named_farms(
    repositories: &Repositories,
    ports: &Ports,
    owners: &dyn OwnerDirectory,
    company_id: Uuid,
    farm_ids: &[Uuid],
) -> Result<Vec<ShareholderFarm>, UseCaseError> {
    let farms = farm_owners(repositories, ports, owners, company_id, farm_ids).await?;
    let linked_by: Vec<Uuid> = farms
        .iter()
        .filter_map(|farm| farm.choice.as_ref().map(|choice| choice.linked_by))
        .collect();
    let names = ports.members.names(company_id, &linked_by).await?;
    Ok(farms
        .into_iter()
        .map(|farm| ShareholderFarm {
            linked_by_name: farm
                .choice
                .as_ref()
                .and_then(|choice| names.get(&choice.linked_by).cloned()),
            farm,
        })
        .collect())
}

impl ListShareholderFarmsUseCase {
    pub fn new(repositories: Repositories, ports: Ports, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            ports,
            owners,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListShareholderFarmsRequest,
    ) -> Result<ListShareholderFarmsResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let open = self.owners.companies_open_to(user_id, TITLE_READ).await?;
        Ok(ListShareholderFarmsResponse {
            data: named_farms(
                &self.repositories,
                &self.ports,
                self.owners.as_ref(),
                actor.company_id(),
                &open,
            )
            .await?,
        })
    }
}
