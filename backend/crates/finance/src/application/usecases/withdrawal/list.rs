use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
use crate::application::usecases::partner_contract::{READ, require_any};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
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
    pub partner_contract_id: Option<Uuid>,
    pub fee_exemption: Option<FeeExemption>,
    pub shareholder_with_fee: bool,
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
        if request.partner_contract_id.is_some() {
            require_any(actor, &[READ])?;
        }
        let page = page(request.page, request.per_page)?;
        let filter = WithdrawalFilter {
            producer_id: request.producer_id,
            product_id: request.product_id,
            harvest_id: request.harvest_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
            ticket_id: request.ticket_id,
            movement_id: request.movement_id,
            partner_contract_id: request.partner_contract_id,
            fee_exemption: request.fee_exemption,
            shareholder_with_fee: request.shareholder_with_fee,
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
            partner_contract_id: None,
            fee_exemption: None,
            shareholder_with_fee: false,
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

    #[tokio::test]
    async fn the_contract_filter_lists_its_loads_for_partner_contract_read_only() {
        use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

        let kit = ready();
        let contract = registered(&kit).await;
        let linked = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        kit.withdrawal(100, "2026-03-11T15:00:00Z");
        link(&kit, &linked, &contract);
        let usecase = ListWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let by_contract = || ListWithdrawalsRequest {
            partner_contract_id: Some(contract.id()),
            per_page: Some(20),
            ..request()
        };

        let reader = usecase
            .handle(
                &kit.member(&["withdrawal:read", "partner_contract:read"]),
                by_contract(),
            )
            .await
            .unwrap();
        let clerk = usecase
            .handle(
                &kit.member(&[
                    "withdrawal:read",
                    "withdrawal:update",
                    "partner_contract:update",
                ]),
                by_contract(),
            )
            .await;
        let assistant = usecase
            .handle(
                &kit.owner().with_assistant_connection(Uuid::now_v7()),
                by_contract(),
            )
            .await;

        assert_eq!(
            reader.data.iter().map(|w| w.id()).collect::<Vec<_>>(),
            [linked.id()]
        );
        assert!(matches!(clerk.err().unwrap(), UseCaseError::Forbidden(_)));
        assert!(matches!(
            assistant.err().unwrap(),
            UseCaseError::Forbidden(_)
        ));
    }

    #[tokio::test]
    async fn the_labels_say_whether_an_open_contract_of_the_producer_and_product_exists() {
        use crate::application::usecases::partner_contract::fixtures::{ready, registered};

        let kit = ready();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        let before = ListWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request())
            .await
            .unwrap();
        registered(&kit).await;
        let after = ListWithdrawalsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request())
            .await
            .unwrap();

        let (producer, product) = (withdrawal.producer_id(), withdrawal.product_id());
        assert_eq!(
            before.labels.has_open_partner_contract(producer, product),
            Some(false)
        );
        assert_eq!(
            after.labels.has_open_partner_contract(producer, product),
            Some(true)
        );
    }
}
