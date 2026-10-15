use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListWithdrawalsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub producer_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub ticket_id: Option<Uuid>,
    pub movement_id: Option<Uuid>,
}

pub struct ListWithdrawalsResponse {
    pub data: Vec<Withdrawal>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListWithdrawalsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListWithdrawalsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListWithdrawalsRequest,
    ) -> Result<ListWithdrawalsResponse, UseCaseError> {
        actor.require("withdrawal:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = WithdrawalFilter {
            producer_id: request.producer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            ticket_id: request.ticket_id,
            movement_id: request.movement_id,
        };

        let withdrawals = self
            .repositories
            .withdrawals
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(withdrawals.items.iter()),
        )
        .await?;

        Ok(ListWithdrawalsResponse {
            meta: PageMeta::new(&page, withdrawals.total),
            data: withdrawals.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;

    fn request() -> ListWithdrawalsRequest {
        ListWithdrawalsRequest {
            page: None,
            per_page: Some(1),
            producer_id: None,
            product_id: None,
            harvest_id: None,
            status: None,
            from: None,
            to: None,
            ticket_id: None,
            movement_id: None,
        }
    }

    #[tokio::test]
    async fn counts_the_pending_withdrawals() {
        let kit = Kit::new();
        kit.withdrawal(300, "2026-03-10T15:00:00Z");
        kit.withdrawal(100, "2026-03-11T15:00:00Z");

        let pending = ListWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["withdrawal:read"]),
                ListWithdrawalsRequest {
                    status: Some("pending".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(pending.meta.total, 2);
        assert_eq!(pending.data.len(), 1);
    }

    #[tokio::test]
    async fn requires_withdrawal_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&[]), request())
                .await,
            Err(UseCaseError::Forbidden("withdrawal:read"))
        ));
    }
}
