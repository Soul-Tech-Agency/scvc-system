use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{CREATE, StatementView, audited, changed, compute, total_of};
use crate::application::repositories::traits::service_contract_repository::{
    CONTRACT_VERSION, LINKS_CHANGED, ServiceContractTouch,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{GeneratedTitle, describe, generated};
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::service_contract::tickets::{check_count, unique_ids};
use crate::application::usecases::service_contract::{closed, find_contract, named};
use crate::application::usecases::{Ports, Repositories, invalid, product_name};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::{ServiceStatement, ServiceStatementDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RegisterServiceStatementRequest {
    pub service_contract_id: Uuid,
    pub contract_version: i64,
    pub ticket_ids: Vec<Uuid>,
    pub issued_on: NaiveDate,
    pub category_id: Uuid,
    pub total: i64,
}

pub struct RegisterServiceStatementResponse {
    pub data: StatementView,
}

pub struct RegisterServiceStatementUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub fn receivable(
    contract: &ServiceContract,
    statement: &ServiceStatement,
    product_name: Option<&str>,
) -> Result<Option<Title>, UseCaseError> {
    if statement.total() <= 0 {
        return Ok(None);
    }
    Ok(Some(generated(GeneratedTitle {
        company_id: statement.company_id(),
        kind: TitleKind::Receivable,
        partner_id: contract.partner_id(),
        description: &describe("Prestação de serviço", product_name, statement.issued_on()),
        category_id: statement.category_id(),
        origin: TitleOrigin::ServiceStatement(statement.id()),
        installments: vec![InstallmentDraft {
            due_on: contract.payment().due_date(statement.issued_on()),
            amount: statement.total(),
        }],
    })?))
}

impl RegisterServiceStatementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    async fn check_category(&self, company_id: Uuid, id: Uuid) -> Result<(), UseCaseError> {
        let category = self
            .repositories
            .categories
            .find(company_id, id)
            .await?
            .filter(|category| !category.is_removed())
            .ok_or(UseCaseError::NotFound("category"))?;
        TitleKind::Receivable.check_category(category.kind())?;
        Ok(())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterServiceStatementRequest,
    ) -> Result<RegisterServiceStatementResponse, UseCaseError> {
        actor.require(CREATE)?;
        check_count(&request.ticket_ids)?;
        let ids = unique_ids(&request.ticket_ids);
        let company_id = actor.company_id();
        let contract =
            find_contract(&self.repositories, company_id, request.service_contract_id).await?;
        if !contract.is_open() {
            return Err(closed());
        }
        if contract.version() != request.contract_version {
            return Err(changed());
        }
        if request.issued_on > today() {
            return Err(invalid(
                "issued_on",
                "A data da medição não pode ser no futuro.",
            ));
        }
        self.check_category(company_id, request.category_id).await?;
        let computed = compute(&self.repositories, &self.ports, &contract, &ids).await?;
        if let Some(flag) = computed.flags.first() {
            let index = request
                .ticket_ids
                .iter()
                .position(|id| *id == flag.ticket_id)
                .unwrap_or(0);
            return Err(flag.refusal.error(index));
        }
        if total_of(&computed.items)? != request.total {
            return Err(changed());
        }
        let statement = ServiceStatement::new(ServiceStatementDraft {
            company_id,
            service_contract_id: contract.id(),
            issued_on: request.issued_on,
            category_id: request.category_id,
            items: computed.items,
        })?;
        let name = product_name(&self.ports, company_id, contract.product_id()).await?;
        let title = receivable(&contract, &statement, name.as_deref())?;
        let mut changes = Changes::audited(audited(
            actor,
            "finance.service_statement.register",
            contract.partner_id(),
            None,
            &statement,
            title.as_ref().map(Title::id),
        ));
        changes.service.touched.push(ServiceContractTouch {
            id: contract.id(),
            company_id,
            version: contract.version(),
            open_only: true,
        });
        changes
            .service
            .statements
            .push(Stored::New(statement.clone()));
        if let Some(title) = &title {
            changes.titles.push(Stored::New(title.clone()));
            changes.periods.extend(due_months(title));
        }
        changes
            .periods
            .push(PeriodTouch::month(company_id, statement.issued_on()));
        match self.repositories.unit_of_work.commit(changes).await {
            Ok(_) => {}
            Err(error) if named(&error, CONTRACT_VERSION) => {
                return Err(
                    match self
                        .repositories
                        .service_contracts
                        .find(company_id, contract.id())
                        .await?
                    {
                        None => UseCaseError::NotFound("service_contract"),
                        Some(found) if !found.is_open() => closed(),
                        Some(_) => changed(),
                    },
                );
            }
            Err(error) if named(&error, LINKS_CHANGED) => return Err(changed()),
            Err(error) => return Err(error.into()),
        }
        Ok(RegisterServiceStatementResponse {
            data: StatementView {
                statement,
                partner_id: contract.partner_id(),
                title,
                title_not_charged: 0,
                title_encontro: 0,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::service_contract::fixtures::{
        code_of, linked, registered, registered_with, request, stored, ticket, ticket_at,
    };
    use crate::application::usecases::service_contract::update::{
        UpdateServiceContractRequest, UpdateServiceContractUseCase,
    };
    use crate::application::usecases::service_statement::fixtures::{confirm_request, confirmed};

    fn usecase(kit: &Kit) -> RegisterServiceStatementUseCase {
        RegisterServiceStatementUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    #[tokio::test]
    async fn a_statement_dated_or_due_in_a_closed_month_is_not_registered() {
        for closed in ["2026-11-01", "2026-12-01"] {
            let kit = Kit::new();
            let contract = registered(&kit).await;
            let ticket = ticket(&kit);
            linked(&kit, &contract, &ticket);
            let request = confirm_request(&kit, &contract, &[ticket.id]).await;
            kit.store.close_month(kit.company_id, date(closed));

            assert!(matches!(
                usecase(&kit).handle(&kit.owner(), request).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
            assert!(kit.store.titles().is_empty());
        }
    }

    #[tokio::test]
    async fn confirms_the_preview_freezing_items_billing_links_and_creating_the_receivable() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let (first, second) = (ticket(&kit), ticket(&kit));
        linked(&kit, &contract, &first);
        linked(&kit, &contract, &second);
        let request = confirm_request(&kit, &contract, &[first.id, second.id]).await;
        let total = request.total;

        let view = usecase(&kit)
            .handle(&kit.member(&["service_statement:create"]), request)
            .await
            .unwrap()
            .data;

        assert_eq!(view.statement.total(), total);
        assert_eq!(view.statement.items().len(), 4);
        assert_eq!(view.statement.items()[0].scale_code, first.scale_code);
        let state = kit.store.state();
        assert!(
            state
                .service_links
                .iter()
                .all(|link| link.statement_id() == Some(view.statement.id()))
        );
        let title = state
            .titles
            .iter()
            .find(|title| title.origin() == TitleOrigin::ServiceStatement(view.statement.id()))
            .unwrap();
        assert_eq!(title.kind(), TitleKind::Receivable);
        assert_eq!(title.partner_id(), Some(kit.producer));
        assert_eq!(title.amount(), total);
        assert_eq!(
            title.description(),
            "Prestação de serviço de Soja em 20/11/2026"
        );
        assert_eq!(title.installments()[0].due_on(), date("2026-12-20"));
        let action = state.actions.last().unwrap();
        assert_eq!(action.action, "finance.service_statement.register");
        assert_eq!(
            action.after.as_ref().unwrap()["title_id"],
            serde_json::json!(title.id())
        );
        assert_eq!(state.service_contracts[0].version(), contract.version() + 1);
    }

    #[tokio::test]
    async fn on_delivery_falls_due_on_the_issue_date_and_a_zero_total_has_no_title() {
        let kit = Kit::new();
        let mut on_delivery = request(&kit);
        on_delivery.payment_modality = "on_delivery".to_string();
        on_delivery.payment_term_days = None;
        on_delivery.lines =
            vec![crate::application::usecases::service_contract::fixtures::drying_line()];
        let contract = registered_with(&kit, on_delivery).await;
        let wet = ticket(&kit);
        let dry = ticket_at(&kit, "2026-11-10T15:00:00Z".parse().unwrap(), &["13"]);
        linked(&kit, &contract, &wet);
        linked(&kit, &contract, &dry);

        confirmed(&kit, &contract, &[wet.id]).await;
        let zero = confirmed(&kit, &contract, &[dry.id]).await;

        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].installments()[0].due_on(), date("2026-11-20"));
        assert_eq!(zero.total(), 0);
    }

    #[tokio::test]
    async fn a_price_change_after_the_preview_is_statement_changed_and_bills_nothing() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let request = confirm_request(&kit, &contract, &[ticket.id]).await;
        let mut cheaper = crate::application::usecases::service_contract::fixtures::cleaning_line();
        cheaper.price = 100;
        UpdateServiceContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateServiceContractRequest {
                    id: contract.id(),
                    version: contract.version(),
                    lines: Some(vec![cheaper]),
                    ..UpdateServiceContractRequest::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(
            code_of(usecase(&kit).handle(&kit.owner(), request).await),
            "statement_changed"
        );
        assert!(kit.store.state().service_statements.is_empty());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_different_total_is_statement_changed_after_the_tickets() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let mut request = confirm_request(&kit, &contract, &[ticket.id]).await;
        request.total += 1;

        assert_eq!(
            code_of(usecase(&kit).handle(&kit.owner(), request).await),
            "statement_changed"
        );
    }

    #[tokio::test]
    async fn a_refused_ticket_answers_its_code_at_its_place_before_the_total() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let good = ticket(&kit);
        linked(&kit, &contract, &good);
        let dry = ticket_at(&kit, "2026-11-10T15:00:00Z".parse().unwrap(), &[]);
        linked(&kit, &contract, &dry);
        let mut request = confirm_request(&kit, &contract, &[good.id]).await;
        request.ticket_ids = vec![good.id, dry.id];
        request.total = 1;
        let usecase = usecase(&kit);

        assert_eq!(
            code_of(usecase.handle(&kit.owner(), request).await),
            "ticket_without_moisture@1"
        );
        let mut foreign = confirm_request(&kit, &contract, &[good.id]).await;
        foreign.ticket_ids = vec![ticket(&other).id];
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), foreign).await),
            "ticket_not_linkable@0"
        );
    }

    #[tokio::test]
    async fn a_ticket_is_billed_once() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let first = confirm_request(&kit, &contract, &[ticket.id]).await;
        let mut second = confirm_request(&kit, &contract, &[ticket.id]).await;
        usecase(&kit).handle(&kit.owner(), first).await.unwrap();
        second.contract_version = stored(&kit, contract.id()).version();

        assert_eq!(
            code_of(usecase(&kit).handle(&kit.owner(), second).await),
            "ticket_billed@0"
        );
    }

    #[tokio::test]
    async fn the_contract_category_and_date_are_checked() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = registered(&kit).await;
        let ticket = ticket(&kit);
        linked(&kit, &contract, &ticket);
        let base = confirm_request(&kit, &contract, &[ticket.id]).await;
        let usecase = usecase(&kit);

        let future = RegisterServiceStatementRequest {
            issued_on: today() + chrono::Duration::days(1),
            ..confirm_request(&kit, &contract, &[ticket.id]).await
        };
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), future).await),
            "invalid:issued_on"
        );
        let expense = RegisterServiceStatementRequest {
            category_id: kit.expense().id(),
            ..confirm_request(&kit, &contract, &[ticket.id]).await
        };
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), expense).await),
            "category_kind_mismatch"
        );
        let foreign_category = RegisterServiceStatementRequest {
            category_id: other.income().id(),
            ..confirm_request(&kit, &contract, &[ticket.id]).await
        };
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), foreign_category).await),
            "not_found:category"
        );
        assert_eq!(
            code_of(
                usecase
                    .handle(
                        &kit.member(&["service_statement:read", "service_contract:update"]),
                        base
                    )
                    .await
            ),
            "forbidden:service_statement:create"
        );
        kit.store.seed(|state| state.service_contracts[0].close());
        let closed_request = RegisterServiceStatementRequest {
            contract_version: contract.version(),
            ..RegisterServiceStatementRequest {
                service_contract_id: contract.id(),
                contract_version: 0,
                ticket_ids: vec![ticket.id],
                issued_on: date("2026-11-20"),
                category_id: kit.income().id(),
                total: 0,
            }
        };
        assert_eq!(
            code_of(usecase.handle(&kit.owner(), closed_request).await),
            "service_contract_closed"
        );
    }
}
