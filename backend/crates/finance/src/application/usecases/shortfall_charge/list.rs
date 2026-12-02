use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{READ, ShortfallChargeView, views};
use crate::application::repositories::traits::service_contract_repository::ShortfallChargeFilter;
use crate::application::usecases::{Labels, Ports, Repositories, page, parse};

pub struct ListShortfallChargesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<String>,
    pub service_contract_id: Option<Uuid>,
    pub partner_id: Option<Uuid>,
}

pub struct ListShortfallChargesResponse {
    pub data: Vec<ShortfallChargeView>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListShortfallChargesUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListShortfallChargesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListShortfallChargesRequest,
    ) -> Result<ListShortfallChargesResponse, UseCaseError> {
        actor.require(READ)?;
        let page = page(request.page, request.per_page)?;
        let filter = ShortfallChargeFilter {
            status: parse(request.status.as_deref())?,
            service_contract_id: request.service_contract_id,
            partner_id: request.partner_id,
        };
        let found = self
            .repositories
            .service_contracts
            .list_shortfall_charges(actor.company_id(), &filter, &page)
            .await?;
        let (data, labels) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            found.items,
            false,
        )
        .await?;
        Ok(ListShortfallChargesResponse {
            data,
            meta: PageMeta::new(&page, found.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::application::usecases::shortfall_charge::tests::{pending, pending_on};
    use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

    fn request() -> ListShortfallChargesRequest {
        ListShortfallChargesRequest {
            page: None,
            per_page: None,
            status: None,
            service_contract_id: None,
            partner_id: None,
        }
    }

    #[tokio::test]
    async fn lists_newest_first_by_status_and_contract_without_reductions() {
        let kit = Kit::new();
        let contract = Uuid::now_v7();
        let older = pending_on(&kit, contract, sacks(10), Some(200));
        let newer = pending_on(&kit, contract, sacks(5), None);
        let elsewhere = pending(&kit, sacks(3), None);
        kit.store.seed(|state| {
            let dismissed = state
                .shortfall_charges
                .iter_mut()
                .find(|charge| charge.id() == elsewhere.id())
                .unwrap();
            dismissed
                .dismiss("Acordo", None, chrono::Utc::now())
                .unwrap();
        });
        let usecase = ListShortfallChargesUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let of_contract = usecase
            .handle(
                &kit.member(&[READ]),
                ListShortfallChargesRequest {
                    service_contract_id: Some(contract),
                    ..request()
                },
            )
            .await
            .unwrap();
        let pending_only = usecase
            .handle(
                &kit.owner(),
                ListShortfallChargesRequest {
                    status: Some("pending".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let bad = usecase
            .handle(
                &kit.owner(),
                ListShortfallChargesRequest {
                    status: Some("open".to_string()),
                    ..request()
                },
            )
            .await;

        let ids: Vec<Uuid> = of_contract
            .data
            .iter()
            .map(|view| view.charge.id())
            .collect();
        assert_eq!(ids, [newer.id(), older.id()]);
        assert_eq!(of_contract.meta.total, 2);
        assert!(
            of_contract
                .data
                .iter()
                .all(|view| view.reductions.is_none() && view.proposed_due_on.is_some())
        );
        assert_eq!(pending_only.meta.total, 2);
        assert!(
            pending_only
                .data
                .iter()
                .all(|view| view.charge.status() == ShortfallChargeStatus::Pending)
        );
        assert!(matches!(
            bad,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
    }
}
