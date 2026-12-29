use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, ContractTolerance};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::partner_contract::Stamp;

pub struct TolerateContractRequest {
    pub id: Uuid,
    pub tolerated: bool,
}

pub struct TolerateContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct TolerateContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl TolerateContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TolerateContractRequest,
    ) -> Result<TolerateContractResponse, UseCaseError> {
        actor.require("contract:update")?;
        let by = actor.caller().require_user()?;
        let company_id = actor.company_id();
        let contract = self
            .repositories
            .contracts
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let mut data = view(&self.repositories, company_id, contract).await?;

        if data.tolerated.is_some() != request.tolerated {
            let figures = &data.figures;
            if request.tolerated
                && figures.missing.unwrap_or(0) <= 0
                && figures.missing_value.unwrap_or(0) <= 0
            {
                return Err(rule(
                    "contract_nothing_missing",
                    "Não falta nada neste contrato.",
                ));
            }
            let stamp = request.tolerated.then(|| Stamp { at: Utc::now(), by });
            let contract = &data.contract;
            let record = |stamp: Option<Stamp>| {
                let mut record = contract_json(contract);
                record["tolerated_at"] = json!(stamp.map(|stamp| stamp.at));
                record["tolerated_by"] = json!(stamp.map(|stamp| stamp.by));
                record
            };
            let name = if request.tolerated {
                "finance.contract.tolerate"
            } else {
                "finance.contract.tolerance_remove"
            };
            let action = ActionPerformed::new(actor, name, "contract", contract.id())
                .before(record(data.tolerated))
                .after(record(stamp))
                .personal_fields(["/notes"])
                .subject_ids([contract.partner_id()]);
            let mut changes = Changes::audited(action);
            changes.tolerances.push(ContractTolerance {
                company_id,
                contract_id: contract.id(),
                stamp,
            });
            self.repositories.unit_of_work.commit(changes).await?;
            data.tolerated = stamp;
        }

        owe(&self.repositories, actor, std::slice::from_mut(&mut data)).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            company_id,
            detail_label_ids(actor, &data),
        )
        .await?;
        Ok(TolerateContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn tolerates_and_takes_it_back_changing_no_figure() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = TolerateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let ask = |tolerated| TolerateContractRequest {
            id: contract.id(),
            tolerated,
        };

        let tolerated = usecase.handle(&kit.owner(), ask(true)).await.unwrap().data;
        usecase.handle(&kit.owner(), ask(true)).await.unwrap();
        let back = usecase.handle(&kit.owner(), ask(false)).await.unwrap().data;

        assert!(tolerated.tolerated.is_some());
        assert!(back.tolerated.is_none());
        assert_eq!(tolerated.figures, back.figures);
        assert_eq!(back.figures.missing, Some(sacks(1_000)));
        assert_eq!(
            kit.store.action_names(),
            [
                "finance.contract.tolerate",
                "finance.contract.tolerance_remove"
            ]
        );
    }

    #[tokio::test]
    async fn requires_contract_update() {
        let kit = Kit::new();

        assert!(matches!(
            TolerateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract:read"]),
                    TolerateContractRequest {
                        id: Uuid::now_v7(),
                        tolerated: true
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("contract:update"))
        ));
    }
}
