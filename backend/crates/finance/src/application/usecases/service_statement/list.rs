use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{READ, StatementView, views};
use crate::application::repositories::traits::service_contract_repository::ServiceStatementFilter;
use crate::application::usecases::{Ports, Repositories, page, parse};

pub struct ListServiceStatementsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub service_contract_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub until: Option<NaiveDate>,
}

pub struct ListServiceStatementsResponse {
    pub data: Vec<StatementView>,
    pub meta: PageMeta,
}

pub struct ListServiceStatementsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListServiceStatementsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListServiceStatementsRequest,
    ) -> Result<ListServiceStatementsResponse, UseCaseError> {
        actor.require(READ)?;
        let page = page(request.page, request.per_page)?;
        let filter = ServiceStatementFilter {
            service_contract_id: request.service_contract_id,
            partner_id: request.partner_id,
            status: parse(request.status.as_deref())?,
            from: request.from,
            until: request.until,
        };
        let found = self
            .repositories
            .service_contracts
            .statements(actor.company_id(), &filter, &page)
            .await?;
        let (data, _) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            found.items,
        )
        .await?;
        Ok(ListServiceStatementsResponse {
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

    fn everything() -> ListServiceStatementsRequest {
        ListServiceStatementsRequest {
            page: None,
            per_page: None,
            service_contract_id: None,
            partner_id: None,
            status: None,
            from: None,
            until: None,
        }
    }

    #[tokio::test]
    async fn lists_the_companys_statements_filtered_by_contract_and_status() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let second_contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &first);
        linked(&kit, &second_contract, &second);
        let statement = confirmed(&kit, &contract, &[first.id]).await;
        confirmed(&kit, &second_contract, &[second.id]).await;
        let foreign_contract = registered(&other).await;
        let foreign = ticket(&other);
        linked(&other, &foreign_contract, &foreign);
        confirmed(&other, &foreign_contract, &[foreign.id]).await;
        let usecase =
            ListServiceStatementsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let all = usecase
            .handle(&kit.member(&["service_statement:read"]), everything())
            .await
            .unwrap();
        let of_contract = usecase
            .handle(
                &kit.owner(),
                ListServiceStatementsRequest {
                    service_contract_id: Some(contract.id()),
                    status: Some("confirmed".to_string()),
                    partner_id: Some(kit.producer),
                    ..everything()
                },
            )
            .await
            .unwrap();
        let reversed = usecase
            .handle(
                &kit.owner(),
                ListServiceStatementsRequest {
                    status: Some("reversed".to_string()),
                    ..everything()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.meta.total, 2);
        assert_eq!(of_contract.data.len(), 1);
        assert_eq!(of_contract.data[0].statement.id(), statement.id());
        assert!(reversed.data.is_empty());
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.owner(),
                        ListServiceStatementsRequest {
                            status: Some("draft".to_string()),
                            ..everything()
                        }
                    )
                    .await
            ),
            "invalid:status"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(&kit.member(&["title:read"]), everything())
                    .await
            ),
            "forbidden:service_statement:read"
        );
    }
}
