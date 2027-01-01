use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::farm_debts::TITLE_READ;
use super::list_farms::{ShareholderFarm, named_farms};
use super::{READ, is_current_shareholder};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::shareholder_repository::FarmChoiceChange;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::period_close::require_owner_user;
use crate::application::usecases::{Ports, Repositories, rule};

pub const NOT_ON_THE_LIST: &str = "Escolha alguém que está na lista de sócios.";

pub struct SetShareholderFarmRequest {
    pub farm_company_id: Uuid,
    /// `None` goes back to the CPF.
    pub partner_id: Option<Uuid>,
    /// The choice the owner saw.
    pub current_partner_id: Option<Uuid>,
}

pub struct SetShareholderFarmResponse {
    pub data: ShareholderFarm,
}

pub struct SetShareholderFarmUseCase {
    repositories: Repositories,
    ports: Ports,
    owners: Arc<dyn OwnerDirectory>,
}

impl SetShareholderFarmUseCase {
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
        request: SetShareholderFarmRequest,
    ) -> Result<SetShareholderFarmResponse, UseCaseError> {
        let user_id = require_owner_user(actor)?;
        let company_id = actor.company_id();
        let farm_company_id = request.farm_company_id;
        if !self
            .owners
            .allows(farm_company_id, user_id, TITLE_READ)
            .await?
        {
            return Err(UseCaseError::Forbidden(TITLE_READ));
        }
        let found = self.read(company_id, farm_company_id).await?;
        if let Some(partner_id) = request.partner_id
            && !is_current_shareholder(&self.repositories, &self.ports, company_id, partner_id)
                .await?
        {
            return Err(rule("not_a_shareholder", NOT_ON_THE_LIST));
        }
        let stored = found
            .farm
            .choice
            .as_ref()
            .map(|choice| choice.shareholder.partner_id);
        if stored == request.partner_id {
            return Ok(SetShareholderFarmResponse { data: found });
        }
        if stored != request.current_partner_id {
            return Err(RepositoryError::Conflict("finance.shareholder_farms".to_string()).into());
        }

        let record = |partner_id: Option<Uuid>| json!({ "farm_name": found.farm.farm_name, "partner_id": partner_id });
        let mut changes = Changes::audited(
            ActionPerformed::new(actor, "finance.settings.set_farm", "settings", company_id)
                .before(record(stored))
                .after(record(request.partner_id))
                .personal_fields(["/farm_name", "/partner_id"])
                .subject_ids([stored, request.partner_id].into_iter().flatten())
                .read_permission(READ),
        );
        changes.shareholder.farm_choices.push(FarmChoiceChange {
            company_id,
            farm_company_id,
            seen: stored,
            partner_id: request.partner_id,
            linked_by: user_id,
            linked_at: Utc::now(),
        });
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(SetShareholderFarmResponse {
            data: self.read(company_id, farm_company_id).await?,
        })
    }

    async fn read(
        &self,
        company_id: Uuid,
        farm_company_id: Uuid,
    ) -> Result<ShareholderFarm, UseCaseError> {
        named_farms(
            &self.repositories,
            &self.ports,
            self.owners.as_ref(),
            company_id,
            &[farm_company_id],
        )
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("company"))
    }
}
