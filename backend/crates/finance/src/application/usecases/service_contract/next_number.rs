use chrono::Datelike;
use shared_kernel::{Actor, UseCaseError};

use super::CREATE;
use crate::application::usecases::Repositories;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub struct NextServiceContractNumberRequest;

pub struct NextServiceContractNumberResponse {
    pub data: ContractNumber,
}

pub struct NextServiceContractNumberUseCase {
    repositories: Repositories,
}

impl NextServiceContractNumberUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: NextServiceContractNumberRequest,
    ) -> Result<NextServiceContractNumberResponse, UseCaseError> {
        actor.require(CREATE)?;
        let year = today().year();
        let highest = self
            .repositories
            .service_contracts
            .highest_sequence(actor.company_id(), year)
            .await?;
        Ok(NextServiceContractNumberResponse {
            data: ContractNumber::following(highest, year),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, registered, request, registered_with, year,
    };
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    async fn suggestion(kit: &Kit) -> String {
        NextServiceContractNumberUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["service_contract:create"]),
                NextServiceContractNumberRequest,
            )
            .await
            .unwrap()
            .data
            .as_str()
            .to_string()
    }

    #[tokio::test]
    async fn suggests_after_the_highest_service_number_removed_ones_included_and_writes_nothing() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.numbered(sale, &format!("007/{}", year()));
        assert_eq!(suggestion(&kit).await, format!("001/{}", year()));
        registered(&kit).await;
        registered(&kit).await;
        kit.store.seed(|state| state.service_contracts[0].remove());
        let commits = kit.store.commits();

        assert_eq!(suggestion(&kit).await, format!("003/{}", year()));
        let mut typed = request(&kit);
        typed.number = Some(format!("007/{}", year()));
        registered_with(&kit, typed).await;
        assert_eq!(suggestion(&kit).await, format!("008/{}", year()));
        assert_eq!(kit.store.commits(), commits + 1);
    }

    #[tokio::test]
    async fn needs_service_contract_create() {
        let kit = Kit::new();

        assert_eq!(
            code_of(
                NextServiceContractNumberUseCase::new(kit.repositories.clone())
                    .handle(
                        &kit.member(&["contract:create", "service_contract:update"]),
                        NextServiceContractNumberRequest
                    )
                    .await
            ),
            "forbidden:service_contract:create"
        );
    }
}
