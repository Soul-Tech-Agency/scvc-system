use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{contract_json, detail_label_ids};
use crate::application::repositories::traits::unit_of_work::{
    Changes, ContractTolerance, TolerancePercent,
};
use crate::application::usecases::{Labels, Ports, Repositories, invalid, load_labels, rule};
use crate::enterprise::entities::partner_contract::Stamp;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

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
            let short = data
                .figures
                .missing
                .or(data.figures.missing_value)
                .unwrap_or(0);
            if request.tolerated && short <= 0 {
                return Err(rule(
                    "contract_nothing_missing",
                    "Não falta nada neste contrato.",
                ));
            }
            let stamp = request.tolerated.then(|| Stamp { at: Utc::now(), by });
            let contract = &data.contract;
            let record = |stamp: Option<Stamp>, accepted: Option<i64>| {
                let mut record = contract_json(contract);
                record["tolerated_at"] = json!(stamp.map(|stamp| stamp.at));
                record["tolerated_by"] = json!(stamp.map(|stamp| stamp.by));
                record["tolerated_missing"] = json!(accepted);
                record
            };
            let people = self
                .repositories
                .contracts
                .people(company_id, &[contract.id()])
                .await?;
            let name = if request.tolerated {
                "finance.contract.tolerate"
            } else {
                "finance.contract.tolerance_remove"
            };
            let action = ActionPerformed::new(actor, name, "contract", contract.id())
                .before(record(data.tolerated, None))
                .after(record(stamp, stamp.map(|_| short)))
                .personal_fields(["/notes"])
                .subject_ids(people);
            let mut changes = Changes::audited(action);
            changes.tolerances.push(ContractTolerance {
                company_id,
                contract_id: contract.id(),
                tolerated: stamp.map(|stamp| (stamp, short)),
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

pub const PERCENT_RANGE: &str =
    "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";

pub struct SetTolerancePercentRequest {
    pub id: Uuid,
    /// A decimal such as "0.50"; none takes it off.
    pub percent: Option<String>,
}

pub struct SetTolerancePercentUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl SetTolerancePercentUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetTolerancePercentRequest,
    ) -> Result<TolerateContractResponse, UseCaseError> {
        actor.require("contract:update")?;
        let company_id = actor.company_id();
        let hundredths = match request.percent.as_deref() {
            Some(text) => Some(
                WithholdingRate::parse(text)
                    .map_err(|_| invalid("percent", PERCENT_RANGE))?
                    .hundredths(),
            ),
            None => None,
        };
        let contract = self
            .repositories
            .contracts
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let data = view(&self.repositories, company_id, contract.clone()).await?;

        if data.tolerance_percent != hundredths {
            let record = |percent: Option<i32>| {
                let mut record = contract_json(&contract);
                record["tolerance_hundredths"] = json!(percent);
                record
            };
            let people = self
                .repositories
                .contracts
                .people(company_id, &[contract.id()])
                .await?;
            let action = ActionPerformed::new(
                actor,
                "finance.contract.tolerance_percent",
                "contract",
                contract.id(),
            )
            .before(record(data.tolerance_percent))
            .after(record(hundredths))
            .personal_fields(["/notes"])
            .subject_ids(people);
            let mut changes = Changes::audited(action);
            changes.tolerance_percents.push(TolerancePercent {
                company_id,
                contract_id: contract.id(),
                hundredths,
            });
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
    async fn warns_again_when_more_is_missing_than_was_accepted() {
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
        let ask = TolerateContractRequest {
            id: contract.id(),
            tolerated: true,
        };
        let tolerated = usecase.handle(&kit.owner(), ask).await.unwrap().data;

        kit.store.seed(|state| {
            state.tolerances.get_mut(&contract.id()).unwrap().1 = sacks(500);
        });
        let grown = view(
            &kit.repositories,
            kit.company_id,
            tolerated.contract.clone(),
        )
        .await
        .unwrap();

        assert!(tolerated.tolerated.is_some());
        assert_eq!(grown.figures.missing, Some(sacks(1_000)));
        assert!(grown.tolerated.is_none());
    }

    #[tokio::test]
    async fn a_shortage_within_the_percentage_needs_no_warning() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = SetTolerancePercentUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let set = |percent: Option<&str>| SetTolerancePercentRequest {
            id: contract.id(),
            percent: percent.map(str::to_string),
        };

        let all = usecase
            .handle(&kit.owner(), set(Some("100")))
            .await
            .unwrap()
            .data;
        let small = usecase
            .handle(&kit.owner(), set(Some("99.99")))
            .await
            .unwrap()
            .data;
        let none = usecase.handle(&kit.owner(), set(None)).await.unwrap().data;

        assert!(all.within_tolerance);
        assert!(!small.within_tolerance);
        assert_eq!(none.tolerance_percent, None);
        assert!(usecase.handle(&kit.owner(), set(Some("0"))).await.is_err());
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
