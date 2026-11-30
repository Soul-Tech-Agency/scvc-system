use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{READ, StatementView, views};
use crate::application::usecases::{Ports, Repositories};

pub struct GetServiceStatementRequest {
    pub id: Uuid,
}

pub struct GetServiceStatementResponse {
    pub data: StatementView,
}

pub struct GetServiceStatementUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetServiceStatementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetServiceStatementRequest,
    ) -> Result<GetServiceStatementResponse, UseCaseError> {
        actor.require(READ)?;
        let statement = self
            .repositories
            .service_contracts
            .statement(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("service_statement"))?;
        let (mut found, _) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            vec![statement],
        )
        .await?;
        let data = found
            .pop()
            .ok_or(UseCaseError::NotFound("service_statement"))?;
        Ok(GetServiceStatementResponse { data })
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

    fn usecase(kit: &Kit) -> GetServiceStatementUseCase {
        GetServiceStatementUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn shows_the_statement_with_its_receivable_and_what_was_received_without_title_read() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let statement = confirmed(&kit, &contract, &[ticket.id]).await;
        let title = kit.store.titles().pop().unwrap();
        kit.pay(&title, 5_000);

        let view = usecase(&kit)
            .handle(
                &kit.member(&["service_statement:read"]),
                GetServiceStatementRequest { id: statement.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.partner_id, kit.producer);
        assert_eq!(
            view.title.as_ref().map(|title| title.id()),
            Some(title.id())
        );
        assert_eq!(view.received_amount(), 5_000);
    }

    #[tokio::test]
    async fn needs_service_statement_read_and_hides_another_companys() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&other).await;
        let ticket = ticket(&other);
        linked(&other, &contract, &ticket);
        let foreign = confirmed(&other, &contract, &[ticket.id]).await;

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_contract:read", "title:read"]),
                        GetServiceStatementRequest { id: foreign.id() }
                    )
                    .await
            ),
            "forbidden:service_statement:read"
        );
        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        GetServiceStatementRequest { id: foreign.id() }
                    )
                    .await
            ),
            "not_found:service_statement"
        );
    }
}
