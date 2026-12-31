use shared_kernel::{Actor, Page, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{BROKER_DEBIT_ACTIVE, authorize, with_labels};
use crate::application::repositories::traits::commission_repository::{
    BrokerDebitFilter, BrokerDebitLine,
};
use crate::application::usecases::{Labels, Ports, Repositories, page, parse};

/// Asks for the confirmed debits a person has to check: no status of its own.
const TO_CHECK: &str = "to_check";

#[derive(Default)]
pub struct ListBrokerDebitsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub status: Option<String>,
    pub broker_id: Option<Uuid>,
}

pub struct ListBrokerDebitsResponse {
    pub data: Vec<BrokerDebitLine>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListBrokerDebitsUseCase {
    repositories: Repositories,
    ports: Ports,
    active: bool,
}

impl ListBrokerDebitsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            active: BROKER_DEBIT_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBrokerDebitsRequest,
    ) -> Result<ListBrokerDebitsResponse, UseCaseError> {
        authorize(actor)?;
        let page = page(request.page, request.per_page)?;
        let status = request.status.as_deref();
        let to_check = status == Some(TO_CHECK);
        let filter = BrokerDebitFilter {
            proposal_id: None,
            broker_id: request.broker_id,
            status: parse(status.filter(|_| !to_check))?,
            to_check,
        };
        let mut listed = if self.active {
            self.repositories
                .commissions
                .list_broker_debits(actor.company_id(), &filter, &page)
                .await?
        } else {
            Page {
                items: Vec::new(),
                total: 0,
            }
        };
        let labels = with_labels(&self.repositories, &self.ports, actor, &mut listed.items).await?;
        Ok(ListBrokerDebitsResponse {
            data: listed.items,
            meta: PageMeta::new(&page, listed.total),
            labels,
        })
    }
}

#[cfg(test)]
impl ListBrokerDebitsUseCase {
    /// Lets the tests read the debits while a release has them off.
    pub fn showing_debits(mut self) -> Self {
        self.active = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::broker_debit_tests::{confirmed, decided, overpaid};
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::value_objects::broker_debit::{BrokerDebitEventKind, BrokerDebitStatus};
    use crate::enterprise::value_objects::reversal_reason::ReversalReason;

    async fn list(
        kit: &Kit,
        actor: &Actor,
        request: ListBrokerDebitsRequest,
    ) -> Result<ListBrokerDebitsResponse, UseCaseError> {
        ListBrokerDebitsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .showing_debits()
            .handle(actor, request)
            .await
    }

    /// How many debits each status finds.
    async fn found(kit: &Kit) -> [i64; 5] {
        let mut totals = [0; 5];
        let statuses = ["waiting", "confirmed", "declined", "canceled", TO_CHECK];
        for (total, status) in totals.iter_mut().zip(statuses) {
            let request = ListBrokerDebitsRequest {
                status: Some(status.to_string()),
                ..ListBrokerDebitsRequest::default()
            };
            *total = list(kit, &kit.owner(), request).await.unwrap().meta.total;
        }
        totals
    }

    #[tokio::test]
    async fn a_debit_says_which_load_it_came_from_and_what_was_paid_of_it() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        let reads = kit.member(&["commission:read", "title:read"]);

        let listed = list(kit, &reads, ListBrokerDebitsRequest::default())
            .await
            .unwrap();

        assert_eq!(listed.meta.total, 1);
        let debit = &listed.data[0];
        assert_eq!(debit.status, BrokerDebitStatus::Waiting);
        assert_eq!(debit.undone_reason, ReversalReason::SaleCanceled);
        assert_eq!(debit.quantity, sacks(400));
        assert_eq!(
            (debit.commission_amount, debit.proposed_amount),
            (4_000, 4_000)
        );
        assert_eq!(debit.contract_id, sold.contract.id());
        assert!(debit.events.is_empty());
        assert!(listed.labels.contract(debit.contract_id).is_some());
        assert_eq!(
            listed.labels.partner(debit.broker_id),
            Some("Valdemar Corretor")
        );
    }

    #[tokio::test]
    async fn each_status_finds_the_debits_as_their_last_answer_left_them() {
        let (sold, paid) = overpaid(&[10_000]).await;
        assert_eq!(found(&sold.kit).await, [1, 0, 0, 0, 0]);
        sold.reverse(&paid[0]).await.unwrap();
        assert_eq!(found(&sold.kit).await, [0, 0, 0, 1, 0]);

        let (sold, _) = overpaid(&[10_000]).await;
        decided(&sold, 0, BrokerDebitEventKind::Declined);
        assert_eq!(found(&sold.kit).await, [0, 0, 1, 0, 0]);

        let (sold, paid) = overpaid(&[10_000]).await;
        let bill = confirmed(&sold, &[4_000]);
        assert_eq!(found(&sold.kit).await, [0, 1, 0, 0, 0]);
        sold.settle(bill.id(), 1_000, Vec::new()).await;
        sold.reverse(&paid[0]).await.unwrap();
        assert_eq!(found(&sold.kit).await, [0, 1, 0, 0, 1]);
    }

    #[tokio::test]
    async fn filters_by_broker_and_refuses_an_unknown_status() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        for (broker_id, total) in [(kit.broker, 1), (kit.buyer, 0)] {
            let request = ListBrokerDebitsRequest {
                broker_id: Some(broker_id),
                ..ListBrokerDebitsRequest::default()
            };
            let listed = list(kit, &kit.owner(), request).await.unwrap();
            assert_eq!(listed.meta.total, total);
        }

        let request = ListBrokerDebitsRequest {
            status: Some("paid".to_string()),
            ..ListBrokerDebitsRequest::default()
        };
        assert!(matches!(
            list(kit, &kit.owner(), request).await.err(),
            Some(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_user_who_reads_commissions_and_titles_sees_the_debits_of_his_company() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;
        let key = Actor::integration(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            kit.company_id,
            ["commission:read", "title:read"].map(str::to_string).into(),
        );
        for (actor, lacks) in [
            (kit.member(&["commission:read"]), "title:read"),
            (kit.member(&["title:read"]), "commission:read"),
            (key, "user"),
        ] {
            let result = list(kit, &actor, ListBrokerDebitsRequest::default()).await;
            assert!(matches!(
                result.err(),
                Some(UseCaseError::Forbidden(permission)) if permission == lacks
            ));
        }

        let another = Kit::new().owner();
        let listed = list(kit, &another, ListBrokerDebitsRequest::default())
            .await
            .unwrap();
        assert_eq!(listed.meta.total, 0);
    }

    #[tokio::test]
    async fn while_off_the_list_is_empty() {
        let (sold, _) = overpaid(&[10_000]).await;
        let kit = &sold.kit;

        let listed = ListBrokerDebitsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), ListBrokerDebitsRequest::default())
            .await
            .unwrap();

        assert!(listed.data.is_empty());
        assert_eq!(listed.meta.total, 0);
    }
}
