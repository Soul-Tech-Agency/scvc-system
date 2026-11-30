use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{LinkView, READ, changed_after_billing, find_contract, service_tickets};
use crate::application::usecases::{Ports, Repositories, page};

pub struct ListServiceTicketLinksRequest {
    pub service_contract_id: Uuid,
    pub billed: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListServiceTicketLinksResponse {
    pub data: Vec<LinkView>,
    pub meta: PageMeta,
}

pub struct ListServiceTicketLinksUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListServiceTicketLinksUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListServiceTicketLinksRequest,
    ) -> Result<ListServiceTicketLinksResponse, UseCaseError> {
        actor.require(READ)?;
        let page = page(request.page, request.per_page)?;
        let company_id = actor.company_id();
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        let found = self
            .repositories
            .service_contracts
            .links(company_id, contract.id(), request.billed, &page)
            .await?;
        let ids: Vec<Uuid> = found.items.iter().map(|link| link.ticket_id()).collect();
        let tickets = service_tickets(&self.ports, company_id, &ids).await?;
        let statements = if found.items.iter().any(|link| link.is_billed()) {
            self.repositories
                .service_contracts
                .confirmed_statements(company_id, &[contract.id()])
                .await?
        } else {
            Vec::new()
        };
        let data = found
            .items
            .into_iter()
            .map(|link| {
                let billed_grams = link.statement_id().and_then(|statement_id| {
                    statements
                        .iter()
                        .find(|statement| statement.id() == statement_id)?
                        .items()
                        .iter()
                        .find(|item| item.ticket_id == link.ticket_id())
                        .map(|item| item.basis_weight_grams)
                });
                let ticket = tickets.get(&link.ticket_id()).cloned();
                LinkView {
                    changed_after_billing: billed_grams.is_some_and(|grams| {
                        changed_after_billing(&contract, ticket.as_ref(), grams)
                    }),
                    ticket,
                    link,
                }
            })
            .collect();
        Ok(ListServiceTicketLinksResponse {
            data,
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, ticket,
    };
    use crate::application::usecases::service_statement::fixtures::confirmed;

    fn usecase(kit: &Kit) -> ListServiceTicketLinksUseCase {
        ListServiceTicketLinksUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn request(contract_id: Uuid, billed: Option<bool>) -> ListServiceTicketLinksRequest {
        ListServiceTicketLinksRequest {
            service_contract_id: contract_id,
            billed,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_the_links_with_their_tickets_filtered_by_billed_and_flags_changed_billed_ones() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (billed, free) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &billed);
        linked(&kit, &contract, &free);
        confirmed(&kit, &contract, &[billed.id]).await;
        kit.tickets.forget_service(billed.id);
        kit.tickets.forget_service(free.id);
        let usecase = usecase(&kit);

        let all = usecase
            .handle(
                &kit.member(&["service_contract:read"]),
                request(contract.id(), None),
            )
            .await
            .unwrap();
        let only_billed = usecase
            .handle(&kit.owner(), request(contract.id(), Some(true)))
            .await
            .unwrap();
        let unbilled = usecase
            .handle(&kit.owner(), request(contract.id(), Some(false)))
            .await
            .unwrap();

        assert_eq!(all.meta.total, 2);
        assert_eq!(only_billed.data.len(), 1);
        assert!(only_billed.data[0].changed_after_billing);
        assert_eq!(unbilled.data.len(), 1);
        assert!(!unbilled.data[0].changed_after_billing);
        assert!(unbilled.data[0].ticket.is_none());
    }

    #[tokio::test]
    async fn needs_service_contract_read_and_the_companys_contract() {
        let kit = Kit::new();
        let other = Kit::new();
        let foreign = registered(&other).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.member(&["ticket:read"]), request(foreign.id(), None))
                    .await
            ),
            "forbidden:service_contract:read"
        );
        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(&kit.owner(), request(foreign.id(), None))
                    .await
            ),
            "not_found:service_contract"
        );
    }
}
