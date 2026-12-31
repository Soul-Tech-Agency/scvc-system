use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::settlement_repository::SettlementFilter;
use crate::application::usecases::{Labels, Ports, Repositories, hides_pay, load_labels, page};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListSettlementsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub title_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub struct ListSettlementsResponse {
    pub data: Vec<Settlement>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListSettlementsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListSettlementsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSettlementsRequest,
    ) -> Result<ListSettlementsResponse, UseCaseError> {
        actor.require("settlement:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = SettlementFilter {
            title_id: request.title_id,
            account_id: request.account_id,
            period: DatePeriod::new(request.from, request.to)?,
            hide_pay: hides_pay(actor),
        };

        let settlements = self
            .repositories
            .settlements
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(settlements.items.iter()),
        )
        .await?;

        Ok(ListSettlementsResponse {
            meta: PageMeta::new(&page, settlements.total),
            data: settlements.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[tokio::test]
    async fn lists_the_settlements_of_a_title() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let other = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let register = RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        for title_id in [title.id(), other.id()] {
            register
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id,
                        version: None,
                        installment_number: 1,
                        account_id: account.id(),
                        amount: 100,
                        interest: 0,
                        discount: 0,
                        settled_on: date("2026-04-10"),
                    },
                )
                .await
                .unwrap();
        }

        let response = ListSettlementsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["settlement:read"]),
                ListSettlementsRequest {
                    page: None,
                    per_page: None,
                    title_id: Some(title.id()),
                    account_id: None,
                    from: None,
                    to: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
        assert_eq!(response.data[0].title_id(), title.id());
    }

    #[tokio::test]
    async fn requires_settlement_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListSettlementsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&[]),
                    ListSettlementsRequest {
                        page: None,
                        per_page: None,
                        title_id: None,
                        account_id: None,
                        from: None,
                        to: None,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("settlement:read"))
        ));
    }
}
