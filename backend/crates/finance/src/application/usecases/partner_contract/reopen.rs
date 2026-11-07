use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    PartnerContractView, UPDATE, changed, check_version, find_contract, require_member, view_one,
};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct ReopenPartnerContractRequest {
    pub id: Uuid,
    pub version: i64,
}

pub struct ReopenPartnerContractResponse {
    pub data: PartnerContractView,
    pub labels: Labels,
}

pub struct ReopenPartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReopenPartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenPartnerContractRequest,
    ) -> Result<ReopenPartnerContractResponse, UseCaseError> {
        require_member(actor, UPDATE)?;

        let stored = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        check_version(&stored, request.version)?;
        let mut contract = stored.clone();
        contract.reopen();
        if contract != stored {
            self.repositories
                .unit_of_work
                .commit(changed(
                    actor,
                    "finance.partner_contract.reopen",
                    &stored,
                    &contract,
                ))
                .await?;
        }
        let current = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) =
            view_one(&self.repositories, &self.ports, actor.company_id(), current).await?;
        Ok(ReopenPartnerContractResponse { data, labels })
    }
}
