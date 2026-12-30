use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, ContractReopening, Stored};
use crate::application::usecases::commercial::title_of;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::value_objects::reopen_reason::ReopenReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct ReopenContractRequest {
    pub id: Uuid,
    pub reason: String,
}

pub struct ReopenContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct ReopenContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReopenContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenContractRequest,
    ) -> Result<ReopenContractResponse, UseCaseError> {
        actor.require_owner()?;
        let by = actor.caller().require_user()?;
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("owner"));
        }
        let reason = ReopenReason::parse(&request.reason)?;
        let company_id = actor.company_id();
        let stored = self
            .repositories
            .contracts
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let mut contract = stored.clone();

        if stored.closed_at().is_some() {
            let title = title_of(
                &self.repositories,
                company_id,
                TitleOrigin::ContractShortfall(stored.id()),
            )
            .await?;
            if title.as_ref().is_some_and(|title| title.has_settlements()) {
                return Err(rule(
                    "contract_shortfall_paid",
                    "A cobrança da diferença já tem pagamento ou baixa. Estorne antes de reabrir o contrato.",
                ));
            }
            contract.reopen();
            let bill_months = title.as_ref().map(due_months).unwrap_or_default();
            let mut before = contract_json(&stored);
            if let Some(title) = &title {
                before["shortfall_title_id"] = json!(title.id());
            }
            let mut after = contract_json(&contract);
            after["reopen_reason"] = json!(reason.as_str());
            let action =
                ActionPerformed::new(actor, "finance.contract.reopen", "contract", contract.id())
                    .before(before)
                    .after(after)
                    .personal_fields(["/notes", "/reopen_reason"])
                    .subject_ids([contract.partner_id()]);
            let mut changes = Changes::audited(action);
            if let Some(mut title) = title {
                title.remove();
                changes.titles.push(Stored::Changed(title));
            }
            changes.reopenings.push(ContractReopening {
                contract: contract.clone(),
                by,
                reason: reason.as_str().to_string(),
            });
            changes.periods.extend(bill_months);
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let mut data = view(&self.repositories, company_id, contract).await?;
        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            company_id,
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(ReopenContractResponse { data, labels })
    }
}
