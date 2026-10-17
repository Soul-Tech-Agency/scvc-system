use chrono::Datelike;
use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub struct NextContractNumberRequest {
    pub kind: String,
}

pub struct NextContractNumberResponse {
    pub data: ContractNumber,
}

pub struct NextContractNumberUseCase {
    repositories: Repositories,
}

impl NextContractNumberUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: NextContractNumberRequest,
    ) -> Result<NextContractNumberResponse, UseCaseError> {
        actor.require("contract:create")?;

        let kind = request.kind.parse::<ContractKind>()?;
        let year = today().year();
        let highest = self
            .repositories
            .contracts
            .highest_sequence(actor.company_id(), kind, year)
            .await?;

        Ok(NextContractNumberResponse {
            data: ContractNumber::following(highest, year),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn numbered(year: i32, sequence: u32) -> String {
        format!("{sequence:03}/{year}")
    }

    fn seeded(kit: &Kit, kind: ContractKind, number: Option<&str>) -> Contract {
        let contract = kit.contract(
            kind,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        match number {
            Some(number) => kit.numbered(contract, number),
            None => contract,
        }
    }

    async fn suggestion(kit: &Kit, kind: &str) -> String {
        NextContractNumberUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["contract:create"]),
                NextContractNumberRequest {
                    kind: kind.to_string(),
                },
            )
            .await
            .unwrap()
            .data
            .as_str()
            .to_string()
    }

    #[tokio::test]
    async fn each_kind_follows_its_own_highest_number_of_the_year() {
        let kit = Kit::new();
        let year = today().year();
        for sequence in 1..=4 {
            seeded(&kit, ContractKind::Sale, Some(&numbered(year, sequence)));
        }
        seeded(&kit, ContractKind::Purchase, Some(&numbered(year, 11)));
        seeded(&kit, ContractKind::Purchase, Some(&numbered(year, 3)));

        assert_eq!(suggestion(&kit, "sale").await, numbered(year, 5));
        assert_eq!(suggestion(&kit, "purchase").await, numbered(year, 12));
    }

    #[tokio::test]
    async fn starts_at_one_and_ignores_other_years_other_formats_and_other_companies() {
        let kit = Kit::new();
        let other = Kit::new();
        let year = today().year();
        seeded(&kit, ContractKind::Sale, Some(&numbered(year - 1, 40)));
        seeded(&kit, ContractKind::Sale, Some("CT-7781"));
        seeded(&kit, ContractKind::Sale, Some(&format!("12/{year}")));
        seeded(&kit, ContractKind::Sale, None);
        seeded(&other, ContractKind::Sale, Some(&numbered(year, 9)));

        assert_eq!(suggestion(&kit, "sale").await, numbered(year, 1));
    }

    #[tokio::test]
    async fn a_removed_contracts_number_still_counts() {
        let kit = Kit::new();
        let year = today().year();
        let mut removed = seeded(&kit, ContractKind::Sale, Some(&numbered(year, 4)));
        removed.remove();
        kit.store.seed(|state| {
            state.contracts.retain(|stored| stored.id() != removed.id());
            state.contracts.push(removed.clone());
        });

        assert_eq!(suggestion(&kit, "sale").await, numbered(year, 5));
    }

    #[tokio::test]
    async fn a_number_typed_on_an_older_contract_moves_the_sequence() {
        let kit = Kit::new();
        let year = today().year();
        let legacy = seeded(&kit, ContractKind::Purchase, None);
        kit.numbered(legacy, &numbered(year, 3));

        assert_eq!(suggestion(&kit, "purchase").await, numbered(year, 4));
    }

    #[tokio::test]
    async fn ignores_the_contracts_of_other_companies_in_the_same_store() {
        let kit = Kit::new();
        let year = today().year();
        seeded(&kit, ContractKind::Sale, Some(&numbered(year, 2)));
        kit.contract_of_another_company(ContractKind::Sale, Some(&numbered(year, 90)));
        kit.contract_of_another_company(ContractKind::Purchase, Some(&numbered(year, 50)));

        assert_eq!(suggestion(&kit, "sale").await, numbered(year, 3));
        assert_eq!(suggestion(&kit, "purchase").await, numbered(year, 1));
    }

    #[tokio::test]
    async fn the_suggestion_is_read_only_and_the_owner_may_ask() {
        let kit = Kit::new();
        let year = today().year();

        let response = NextContractNumberUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                NextContractNumberRequest {
                    kind: "sale".to_string(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.as_str(), numbered(year, 1));
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.actions().is_empty());
        assert!(kit.store.events().is_empty());
    }

    #[tokio::test]
    async fn the_sequence_keeps_counting_past_a_thousand() {
        let kit = Kit::new();
        let year = today().year();
        seeded(&kit, ContractKind::Sale, Some(&numbered(year, 999)));
        seeded(&kit, ContractKind::Sale, Some(&format!("1000/{year}")));
        seeded(&kit, ContractKind::Sale, Some(&format!("1005/{year}")));

        assert_eq!(suggestion(&kit, "sale").await, format!("1006/{year}"));
    }

    #[tokio::test]
    async fn rejects_an_unknown_kind_and_needs_contract_create() {
        let kit = Kit::new();
        let usecase = NextContractNumberUseCase::new(kit.repositories.clone());
        let request = |kind: &str| NextContractNumberRequest {
            kind: kind.to_string(),
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), request("barter")).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "kind",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["contract:read"]), request("sale"))
                .await,
            Err(UseCaseError::Forbidden("contract:create"))
        ));
    }
}
