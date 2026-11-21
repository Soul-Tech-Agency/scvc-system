use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{SettlementFilter, SettlementRepository};
use crate::enterprise::entities::Settlement;

pub(crate) struct ListSettlementsRequest {
    pub(crate) title_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) from: Option<NaiveDate>,
    pub(crate) to: Option<NaiveDate>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListSettlementsResponse {
    pub(crate) data: Vec<Settlement>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListSettlementsUseCase {
    settlement_repository: Arc<dyn SettlementRepository>,
}

impl ListSettlementsUseCase {
    pub(crate) fn new(settlement_repository: Arc<dyn SettlementRepository>) -> Self {
        Self {
            settlement_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListSettlementsRequest,
    ) -> Result<ListSettlementsResponse, UseCaseError> {
        actor.require("settlement:read")?;

        let filter = SettlementFilter {
            title_id: request.title_id,
            account_id: request.account_id,
            from: request.from,
            to: request.to,
        };
        let page = self
            .settlement_repository
            .list(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListSettlementsResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::owner;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::value_objects::CashDirection;

    #[tokio::test]
    async fn filters_by_title() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let title_id = Uuid::now_v7();
        fake.add_settlement(
            Settlement::new(
                company_id,
                title_id,
                CashDirection::In,
                1,
                Uuid::now_v7(),
                10,
                0,
                0,
                date("2026-02-01"),
                Utc::now(),
            )
            .unwrap(),
        );
        fake.add_settlement(
            Settlement::new(
                company_id,
                Uuid::now_v7(),
                CashDirection::Out,
                1,
                Uuid::now_v7(),
                10,
                0,
                0,
                date("2026-02-02"),
                Utc::now(),
            )
            .unwrap(),
        );

        let response = ListSettlementsUseCase::new(fake)
            .handle(
                &owner(company_id),
                ListSettlementsRequest {
                    title_id: Some(title_id),
                    account_id: None,
                    from: None,
                    to: None,
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 1);
        assert_eq!(response.data[0].title_id(), title_id);
    }
}
