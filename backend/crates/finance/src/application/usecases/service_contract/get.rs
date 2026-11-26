use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{READ, ServiceContractView, find_contract, view_one};
use crate::application::usecases::{Labels, Ports, Repositories};

pub struct GetServiceContractRequest {
    pub id: Uuid,
}

pub struct GetServiceContractResponse {
    pub data: ServiceContractView,
    pub labels: Labels,
}

pub struct GetServiceContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetServiceContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetServiceContractRequest,
    ) -> Result<GetServiceContractResponse, UseCaseError> {
        actor.require(READ)?;
        let contract = find_contract(&self.repositories, actor.company_id(), request.id).await?;
        let (data, labels) = view_one(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            contract,
        )
        .await?;
        Ok(GetServiceContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::Decimal;

    use super::*;
    use crate::application::ports::ticket_directory::TicketStockStatus;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, ticket,
    };
    use crate::application::usecases::service_statement::fixtures::confirmed;

    fn usecase(kit: &Kit) -> GetServiceContractUseCase {
        GetServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn answers_the_contract_with_its_figures_from_confirmed_statements_and_received() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let first = ticket(&kit);
        let second = ticket(&kit);
        linked(&kit, &contract, &first);
        linked(&kit, &contract, &second);
        let statement = confirmed(&kit, &contract, &[first.id, second.id]).await;
        let title = kit
            .store
            .titles()
            .into_iter()
            .find(|title| title.origin().id() == Some(statement.id()))
            .unwrap();
        kit.pay(&title, 10_000);

        let response = usecase(&kit)
            .handle(
                &kit.member(&["service_contract:read"]),
                GetServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        let figures = response.data.figures;
        assert_eq!(figures.billed_grams, 60_000_000);
        assert_eq!(figures.billed_amount, statement.total());
        assert_eq!(figures.received, 10_000);
        assert_eq!(figures.open, statement.total() - 10_000);
        assert_eq!(figures.progress, Some(Decimal::ONE));
        assert!(!response.data.signed);
        assert_eq!(response.data.flagged.unwrap().tickets, []);
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
    }

    #[tokio::test]
    async fn a_billed_ticket_changed_in_weighing_is_flagged_with_its_copied_scale_code() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let reverted = ticket(&kit);
        let reweighed = ticket(&kit);
        let removed = ticket(&kit);
        let kept = ticket(&kit);
        for ticket in [&reverted, &reweighed, &removed, &kept] {
            linked(&kit, &contract, ticket);
        }
        let statement = confirmed(
            &kit,
            &contract,
            &[reverted.id, reweighed.id, removed.id, kept.id],
        )
        .await;
        let mut changed = reverted.clone();
        changed.stock_status = TicketStockStatus::Other;
        kit.tickets.set_service(kit.company_id, changed);
        let mut heavier = reweighed.clone();
        heavier.net_weight_kg += 10;
        kit.tickets.set_service(kit.company_id, heavier);
        kit.tickets.forget_service(removed.id);

        let flagged = usecase(&kit)
            .handle(
                &kit.owner(),
                GetServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap()
            .data
            .flagged
            .unwrap();

        let mut ids: Vec<_> = flagged.tickets.iter().map(|flag| flag.ticket_id).collect();
        ids.sort();
        let mut expected = vec![reverted.id, reweighed.id, removed.id];
        expected.sort();
        assert_eq!(ids, expected);
        assert!(
            flagged
                .tickets
                .iter()
                .all(|flag| flag.statement_id == statement.id())
        );
        assert!(
            flagged
                .tickets
                .iter()
                .any(|flag| flag.ticket_id == removed.id && flag.scale_code == removed.scale_code)
        );
        assert!(!flagged.truncated);
    }

    #[tokio::test]
    async fn needs_service_contract_read_and_answers_404_for_another_company_or_removed() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let foreign = registered(&other).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["contract:read"]),
                        GetServiceContractRequest { id: contract.id() }
                    )
                    .await
            ),
            "forbidden:service_contract:read"
        );
        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.owner(), GetServiceContractRequest { id: foreign.id() })
                    .await
            ),
            "not_found:service_contract"
        );
        kit.store.seed(|state| state.service_contracts[0].remove());
        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        GetServiceContractRequest { id: contract.id() }
                    )
                    .await
            ),
            "not_found:service_contract"
        );
    }
}
