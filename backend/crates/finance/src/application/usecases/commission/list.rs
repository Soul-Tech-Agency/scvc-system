use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{CommissionView, views};
use crate::application::repositories::traits::commission_repository::{
    CommissionFilter, CommissionTotals,
};
use crate::application::usecases::{Labels, Ports, Repositories, page, parse};
use crate::enterprise::value_objects::period::DatePeriod;

pub struct ListCommissionsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub broker_id: Option<Uuid>,
    pub contract_id: Option<Uuid>,
    pub brokerage_id: Option<Uuid>,
    pub status: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
}

pub struct ListCommissionsResponse {
    pub data: Vec<CommissionView>,
    pub meta: PageMeta,
    pub totals: CommissionTotals,
    pub labels: Labels,
}

pub struct ListCommissionsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListCommissionsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCommissionsRequest,
    ) -> Result<ListCommissionsResponse, UseCaseError> {
        actor.require("commission:read")?;
        let page = page(request.page, request.per_page)?;
        let filter = CommissionFilter {
            broker_id: request.broker_id,
            contract_id: request.contract_id,
            brokerage_id: request.brokerage_id,
            status: parse(request.status.as_deref())?,
            period: DatePeriod::new(request.from, request.to)?,
        };

        let listed = self
            .repositories
            .commissions
            .list(actor.company_id(), &filter, &page)
            .await?;
        let (data, labels) = views(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            listed.items,
        )
        .await?;

        Ok(ListCommissionsResponse {
            meta: PageMeta::new(&page, listed.total),
            totals: listed.totals,
            data,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::commission::scenario::build;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
    use crate::enterprise::value_objects::commission_status::CommissionStatus;

    fn request() -> ListCommissionsRequest {
        ListCommissionsRequest {
            page: None,
            per_page: None,
            broker_id: None,
            contract_id: None,
            brokerage_id: None,
            status: None,
            from: None,
            to: None,
        }
    }

    async fn list(kit: &Kit, request: ListCommissionsRequest) -> ListCommissionsResponse {
        ListCommissionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["commission:read"]), request)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn a_commission_of_a_sale_allocation_names_its_sale() {
        let kit = Kit::new();
        let scenario = build(&kit).await;

        let listed = list(&kit, request()).await;

        for delivery in &scenario.deliveries {
            let sale_id = kit
                .store
                .state()
                .sales
                .iter()
                .find(|sale| sale.whole_allocation_id() == Some(*delivery))
                .map(|sale| sale.id());
            assert!(sale_id.is_some());
            assert_eq!(listed.labels.sale_of_allocation(*delivery), sale_id);
        }
    }

    #[tokio::test]
    async fn lists_the_commissions_latest_first_with_their_contract_delivery_and_brokerage() {
        let kit = Kit::new();
        let scenario = build(&kit).await;

        let listed = list(&kit, request()).await;

        let origins: Vec<CommissionOrigin> = listed
            .data
            .iter()
            .map(|view| view.commission.origin())
            .collect();
        assert_eq!(
            origins,
            [
                CommissionOrigin::SaleAllocation(scenario.deliveries[2]),
                CommissionOrigin::SaleAllocation(scenario.deliveries[1]),
                CommissionOrigin::SaleAllocation(scenario.deliveries[0]),
            ]
        );
        let latest = &listed.data[2];
        assert_eq!(latest.brokerage.id(), scenario.dated.id());
        assert_eq!(latest.commission.earned_on(), date("2026-03-10"));
        assert_eq!(latest.commission.value(), Some(5_000));
        let contract = listed.labels.contract(scenario.contract.id()).unwrap();
        assert_eq!(contract.number().unwrap().as_str(), "004/2026");
        assert_eq!(
            listed.labels.partner(kit.buyer),
            Some("Cerealista Boa Safra")
        );
        assert_eq!(listed.labels.partner(kit.broker), Some("Valdemar Corretor"));
        assert_eq!(listed.labels.product(kit.soybean.id).unwrap().name, "Soja");
        assert_eq!(listed.labels.harvest(kit.harvest.id), Some("Soja 2025/26"));
        assert_eq!(
            listed
                .labels
                .title_of(scenario.dated.id())
                .unwrap()
                .amount(),
            10_000
        );
        assert!(listed.labels.title_of(scenario.undated.id()).is_none());
        assert_eq!(listed.meta.total, 3);
    }

    #[tokio::test]
    async fn the_totals_split_what_waits_for_a_date_what_is_open_and_what_was_paid() {
        let kit = Kit::new();
        build(&kit).await;

        let totals = list(&kit, request()).await.totals;

        assert_eq!(
            totals,
            CommissionTotals {
                earned: 15_000,
                without_due_date: 5_000,
                open: 4_000,
                settled: 6_000,
                settled_by_encontro: 0,
            }
        );
    }

    #[tokio::test]
    async fn the_payments_count_against_the_oldest_commissions_first() {
        let kit = Kit::new();
        build(&kit).await;

        let older = list(
            &kit,
            ListCommissionsRequest {
                to: Some(date("2026-03-10")),
                ..request()
            },
        )
        .await;
        let newer = list(
            &kit,
            ListCommissionsRequest {
                from: Some(date("2026-03-11")),
                to: Some(date("2026-03-31")),
                ..request()
            },
        )
        .await;

        assert_eq!((older.totals.settled, older.totals.open), (5_000, 0));
        assert_eq!((newer.totals.settled, newer.totals.open), (1_000, 4_000));
    }

    #[tokio::test]
    async fn filters_by_broker_contract_brokerage_status_and_period() {
        let kit = Kit::new();
        let scenario = build(&kit).await;

        let by_contract = list(
            &kit,
            ListCommissionsRequest {
                contract_id: Some(scenario.other_contract.id()),
                ..request()
            },
        )
        .await;
        let by_brokerage = list(
            &kit,
            ListCommissionsRequest {
                brokerage_id: Some(scenario.dated.id()),
                ..request()
            },
        )
        .await;
        let by_broker = list(
            &kit,
            ListCommissionsRequest {
                broker_id: Some(kit.broker),
                ..request()
            },
        )
        .await;
        let by_other_broker = list(
            &kit,
            ListCommissionsRequest {
                broker_id: Some(kit.buyer),
                ..request()
            },
        )
        .await;
        let canceled = list(
            &kit,
            ListCommissionsRequest {
                status: Some("canceled".to_string()),
                ..request()
            },
        )
        .await;
        let april = list(
            &kit,
            ListCommissionsRequest {
                from: Some(date("2026-04-01")),
                to: Some(date("2026-04-30")),
                ..request()
            },
        )
        .await;

        assert_eq!(by_contract.meta.total, 1);
        assert_eq!(by_brokerage.meta.total, 2);
        assert_eq!(by_broker.meta.total, 3);
        assert_eq!(by_other_broker.meta.total, 0);
        assert_eq!(canceled.meta.total, 0);
        assert_eq!(april.meta.total, 1);
        assert_eq!(april.data[0].commission.status(), CommissionStatus::Earned);
    }

    #[tokio::test]
    async fn an_unknown_status_or_a_backwards_period_is_invalid() {
        let kit = Kit::new();
        let usecase = ListCommissionsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (request, wanted) in [
            (
                ListCommissionsRequest {
                    status: Some("paid".to_string()),
                    ..request()
                },
                "status",
            ),
            (
                ListCommissionsRequest {
                    from: Some(date("2026-04-01")),
                    to: Some(date("2026-03-01")),
                    ..request()
                },
                "to",
            ),
        ] {
            match usecase.handle(&kit.owner(), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, wanted)
                }
                other => panic!("expected invalid, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn another_companys_commissions_are_never_listed() {
        let kit = Kit::new();
        build(&kit).await;
        let other = Kit::new();

        let listed = ListCommissionsUseCase::new(kit.repositories.clone(), other.ports.clone())
            .handle(&other.owner(), request())
            .await
            .unwrap();

        assert_eq!(listed.meta.total, 0);
        assert_eq!(listed.totals, CommissionTotals::default());
    }

    #[tokio::test]
    async fn listing_commissions_needs_commission_read() {
        let kit = Kit::new();

        let result = ListCommissionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract:read", "sale:read", "purchase:read"]),
                request(),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("commission:read"))
        ));
    }

    #[tokio::test]
    async fn pages_the_list_while_the_totals_cover_the_whole_filtered_set() {
        let kit = Kit::new();
        let scenario = build(&kit).await;

        let first = list(
            &kit,
            ListCommissionsRequest {
                per_page: Some(2),
                ..request()
            },
        )
        .await;
        let second = list(
            &kit,
            ListCommissionsRequest {
                page: Some(2),
                per_page: Some(2),
                ..request()
            },
        )
        .await;

        assert_eq!(first.data.len(), 2);
        assert_eq!(second.data.len(), 1);
        assert_eq!((first.meta.page, first.meta.per_page), (1, 2));
        assert_eq!((second.meta.page, second.meta.total), (2, 3));
        assert_eq!(first.totals, second.totals);
        assert_eq!(first.totals.earned, 15_000);
        assert_eq!(
            second.data[0].commission.origin(),
            CommissionOrigin::SaleAllocation(scenario.deliveries[0])
        );
    }

    #[tokio::test]
    async fn a_page_out_of_bounds_is_invalid() {
        let kit = Kit::new();
        let usecase = ListCommissionsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for (page, per_page, wanted) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            let result = usecase
                .handle(
                    &kit.owner(),
                    ListCommissionsRequest {
                        page,
                        per_page,
                        ..request()
                    },
                )
                .await;

            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => {
                    assert_eq!(field, wanted)
                }
                other => panic!("expected invalid, got {:?}", other.err()),
            }
        }
    }
}
