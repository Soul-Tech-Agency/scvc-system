use chrono::Datelike;
use shared_kernel::{Actor, UseCaseError};

use super::{CREATE, require_member};
use crate::application::usecases::Repositories;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub struct NextPartnerContractNumberRequest;

pub struct NextPartnerContractNumberResponse {
    pub data: ContractNumber,
}

pub struct NextPartnerContractNumberUseCase {
    repositories: Repositories,
}

impl NextPartnerContractNumberUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: NextPartnerContractNumberRequest,
    ) -> Result<NextPartnerContractNumberResponse, UseCaseError> {
        require_member(actor, CREATE)?;

        let year = today().year();
        let highest = self
            .repositories
            .partner_contracts
            .highest_sequence(actor.company_id(), year)
            .await?;
        Ok(NextPartnerContractNumberResponse {
            data: ContractNumber::following(highest, year),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::fixtures::{ready, registered, year};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    async fn suggestion(kit: &Kit) -> String {
        NextPartnerContractNumberUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["partner_contract:create"]),
                NextPartnerContractNumberRequest,
            )
            .await
            .unwrap()
            .data
            .as_str()
            .to_string()
    }

    #[tokio::test]
    async fn follows_only_partner_contracts_and_counts_removed_ones() {
        let kit = ready();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.numbered(sale, &format!("004/{}", year()));

        assert_eq!(suggestion(&kit).await, format!("001/{}", year()));
        let contract = registered(&kit).await;
        kit.store.seed(|state| {
            for stored in &mut state.partner_contracts {
                if stored.id() == contract.id() {
                    stored.remove(uuid::Uuid::now_v7());
                }
            }
        });
        assert_eq!(suggestion(&kit).await, format!("002/{}", year()));
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn needs_partner_contract_create() {
        let kit = Kit::new();

        assert!(matches!(
            NextPartnerContractNumberUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["contract:create", "partner_contract:update"]),
                    NextPartnerContractNumberRequest
                )
                .await,
            Err(UseCaseError::Forbidden("partner_contract:create"))
        ));
    }
}
