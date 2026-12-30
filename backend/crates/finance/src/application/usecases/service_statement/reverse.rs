use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{DELETE, StatementView, audited};
use crate::application::repositories::traits::service_contract_repository::ServiceContractTouch;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::service_contract::find_contract;
use crate::enterprise::entities::title::{Title, title_has_settlements};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct ReverseServiceStatementRequest {
    pub id: Uuid,
}

pub struct ReverseServiceStatementResponse {
    pub data: StatementView,
}

pub struct ReverseServiceStatementUseCase {
    repositories: Repositories,
}

impl ReverseServiceStatementUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseServiceStatementRequest,
    ) -> Result<ReverseServiceStatementResponse, UseCaseError> {
        actor.require(DELETE)?;
        let company_id = actor.company_id();
        let stored = self
            .repositories
            .service_contracts
            .statement(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("service_statement"))?;
        let contract =
            find_contract(&self.repositories, company_id, stored.service_contract_id()).await?;
        let mut statement = stored.clone();
        statement.reverse()?;
        let title = self
            .repositories
            .titles
            .by_origins(company_id, &[TitleOrigin::ServiceStatement(stored.id())])
            .await?
            .into_iter()
            .find(|title| !title.is_removed());
        if let Some(settled) = title.as_ref().filter(|title| title.has_settlements()) {
            return Err(
                crate::application::usecases::not_charged::origin_guard::settled_refusal(
                    &self.repositories,
                    company_id,
                    &[settled.id()],
                    title_has_settlements(),
                )
                .await,
            );
        }
        let title_id = title.as_ref().map(Title::id);
        let mut changes = Changes::audited(audited(
            actor,
            "finance.service_statement.reverse",
            contract.partner_id(),
            Some((&stored, title_id)),
            &statement,
            title_id,
        ));
        changes.service.touched.push(ServiceContractTouch {
            id: contract.id(),
            company_id,
            version: contract.version(),
            open_only: false,
        });
        changes
            .periods
            .push(PeriodTouch::month(company_id, stored.issued_on()));
        if let Some(mut title) = title {
            title.remove();
            changes.titles.push(Stored::Changed(title));
        }
        changes
            .service
            .statements
            .push(Stored::Changed(statement.clone()));
        self.repositories.unit_of_work.commit(changes).await?;
        Ok(ReverseServiceStatementResponse {
            data: StatementView {
                statement,
                partner_id: contract.partner_id(),
                title: None,
                title_not_charged: 0,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::service_contract::close::{
        CloseServiceContractRequest, CloseServiceContractUseCase,
    };
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, stored, ticket,
    };
    use crate::application::usecases::service_contract::reopen::{
        ReopenServiceContractRequest, ReopenServiceContractUseCase,
    };
    use crate::application::usecases::service_statement::fixtures::confirmed;

    fn usecase(kit: &Kit) -> ReverseServiceStatementUseCase {
        ReverseServiceStatementUseCase::new(kit.repositories.clone())
    }

    #[tokio::test]
    async fn a_statement_of_a_closed_month_is_not_reversed() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let statement = confirmed(&kit, &contract, &[ticket.id]).await;
        kit.store.close_month(kit.company_id, date("2026-11-01"));

        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    ReverseServiceStatementRequest { id: statement.id() },
                )
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-11-01")
        ));
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn reverses_on_a_closed_contract_removes_the_title_and_frees_the_tickets_to_bill_after_reopen()
     {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let statement = confirmed(&kit, &contract, &[ticket.id]).await;
        CloseServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                CloseServiceContractRequest { id: contract.id() },
            )
            .await
            .unwrap();

        let reversed = usecase(&kit)
            .handle(
                &kit.member(&["service_statement:delete"]),
                ReverseServiceStatementRequest { id: statement.id() },
            )
            .await
            .unwrap()
            .data
            .statement;

        assert!(!reversed.is_confirmed());
        assert!(reversed.reversed_at().is_some());
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.store.state().service_links[0].statement_id().is_none());
        assert_eq!(
            kit.store.actions().pop().unwrap().action,
            "finance.service_statement.reverse"
        );
        let closed = stored(&kit, contract.id());
        ReopenServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ReopenServiceContractRequest {
                    id: closed.id(),
                    version: closed.version(),
                },
            )
            .await
            .unwrap();
        let again = confirmed(&kit, &stored(&kit, contract.id()), &[ticket.id]).await;
        assert_eq!(again.total(), statement.total());
    }

    #[tokio::test]
    async fn a_reversed_statement_and_a_settled_receivable_are_refused() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &first);
        linked(&kit, &contract, &second);
        let reversed = confirmed(&kit, &contract, &[first.id]).await;
        usecase(&kit)
            .handle(
                &kit.owner(),
                ReverseServiceStatementRequest { id: reversed.id() },
            )
            .await
            .unwrap();
        let settled = confirmed(&kit, &stored(&kit, contract.id()), &[second.id]).await;
        let title = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::ServiceStatement(settled.id()))
            .unwrap();
        kit.pay(&title, 100);

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        ReverseServiceStatementRequest { id: reversed.id() }
                    )
                    .await
            ),
            "statement_reversed"
        );
        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        ReverseServiceStatementRequest { id: settled.id() }
                    )
                    .await
            ),
            "title_has_settlements"
        );
    }

    #[tokio::test]
    async fn needs_service_statement_delete() {
        let kit = Kit::new();

        assert_eq!(
            code_of(
                usecase(&kit)
                    .handle(
                        &kit.member(&["service_statement:create", "title:delete"]),
                        ReverseServiceStatementRequest { id: Uuid::now_v7() }
                    )
                    .await
            ),
            "forbidden:service_statement:delete"
        );
    }
}
