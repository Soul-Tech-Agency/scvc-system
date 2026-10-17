use chrono::NaiveDate;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::purchase_request_repository::{
    PurchaseRequestFilter, RequestSearch,
};
use crate::application::usecases::{Labels, Ports, Repositories, labels};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::value_objects::request_number::RequestNumber;
use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;

pub struct ListPurchaseRequestsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub statuses: Vec<String>,
    pub pending_expense: Option<bool>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub requested_by: Option<String>,
    pub product_id: Option<Uuid>,
    pub search: Option<String>,
}

pub struct ListPurchaseRequestsResponse {
    pub data: Vec<PurchaseRequest>,
    pub meta: PageMeta,
    pub labels: Labels,
}

pub struct ListPurchaseRequestsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListPurchaseRequestsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPurchaseRequestsRequest,
    ) -> Result<ListPurchaseRequestsResponse, UseCaseError> {
        actor.require("purchase_request:read")?;

        let page = PageRequest::new(request.page, request.per_page)?;
        let statuses = request
            .statuses
            .iter()
            .map(|status| status.trim().parse::<PurchaseRequestStatus>())
            .collect::<Result<Vec<_>, _>>()?;
        let search = request
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty())
            .map(|search| RequestSearch {
                text: search.to_string(),
                number: RequestNumber::parse(search),
            });
        let filter = PurchaseRequestFilter {
            statuses,
            pending_expense: request.pending_expense,
            from: request.from,
            to: request.to,
            requested_by: request
                .requested_by
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty()),
            product_id: request.product_id,
            search,
        };
        let found = self
            .repositories
            .requests
            .list(actor.company_id(), &filter, &page)
            .await?;
        let labels = labels(&self.ports, actor, &found.items.iter().collect::<Vec<_>>()).await?;
        Ok(ListPurchaseRequestsResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use rust_decimal::Decimal;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, input, pick, year};
    use crate::application::usecases::today;
    use crate::enterprise::entities::purchase_request::{Purchase, RequestInput};
    use crate::enterprise::entities::quote::Quote;

    fn request() -> ListPurchaseRequestsRequest {
        ListPurchaseRequestsRequest {
            page: None,
            per_page: None,
            statuses: Vec::new(),
            pending_expense: None,
            from: None,
            to: None,
            requested_by: None,
            product_id: None,
            search: None,
        }
    }

    fn usecase(kit: &Kit) -> ListPurchaseRequestsUseCase {
        ListPurchaseRequestsUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    async fn numbers(kit: &Kit, request: ListPurchaseRequestsRequest) -> Vec<String> {
        usecase(kit)
            .handle(&kit.owner(), request)
            .await
            .unwrap()
            .data
            .iter()
            .map(|request| request.number().to_string())
            .collect()
    }

    fn seed(kit: &Kit, sequence: i32, change: impl FnOnce(&mut RequestInput)) {
        let mut data = input("Prego 17x21");
        change(&mut data);
        let request = crate::enterprise::entities::purchase_request::PurchaseRequest::new(
            kit.company_id,
            RequestNumber::new(year(), sequence).unwrap(),
            data,
            today(),
            Utc::now(),
        )
        .unwrap();
        kit.seed(&request);
    }

    #[tokio::test]
    async fn the_newest_number_comes_first() {
        let kit = Kit::new();
        seed(&kit, 2, |_| {});
        seed(&kit, 10, |_| {});
        seed(&kit, 1, |_| {});

        assert_eq!(
            numbers(&kit, request()).await,
            [
                format!("010/{}", year()),
                format!("002/{}", year()),
                format!("001/{}", year())
            ]
        );
    }

    #[tokio::test]
    async fn filters_by_one_or_more_statuses() {
        let kit = Kit::new();
        kit.waiting();
        kit.bought();

        let bought = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                statuses: vec!["bought".to_string()],
                ..request()
            },
        )
        .await;
        let both = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                statuses: vec!["bought".to_string(), "waiting".to_string()],
                ..request()
            },
        )
        .await;

        assert_eq!(bought, [format!("012/{}", year())]);
        assert_eq!(both.len(), 2);
    }

    #[tokio::test]
    async fn an_unknown_status_is_invalid() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(
                &kit.owner(),
                ListPurchaseRequestsRequest {
                    statuses: vec!["paid".to_string()],
                    ..request()
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "status",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn filters_the_bought_requests_still_without_an_expense() {
        let kit = Kit::new();
        kit.waiting();
        kit.bought();

        let pending = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                pending_expense: Some(true),
                ..request()
            },
        )
        .await;

        assert_eq!(pending, [format!("012/{}", year())]);
    }

    #[tokio::test]
    async fn filters_by_period_who_asked_and_product() {
        let kit = Kit::new();
        seed(&kit, 1, |data| {
            data.requested_on = Some(today() - Duration::days(10));
        });
        seed(&kit, 2, |data| data.requested_by = Some("Ana".to_string()));
        seed(&kit, 3, |data| data.product_id = Some(kit.oil));

        let period = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                from: Some(today() - Duration::days(11)),
                to: Some(today() - Duration::days(9)),
                ..request()
            },
        )
        .await;
        let asked = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                requested_by: Some("Ana".to_string()),
                ..request()
            },
        )
        .await;
        let product = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                product_id: Some(kit.oil),
                ..request()
            },
        )
        .await;

        assert_eq!(period, [format!("001/{}", year())]);
        assert_eq!(asked, [format!("002/{}", year())]);
        assert_eq!(product, [format!("003/{}", year())]);
    }

    #[tokio::test]
    async fn searches_the_item_without_case_or_accents_and_the_number() {
        let kit = Kit::new();
        seed(&kit, 12, |data| data.item = Some("Óleo 15W40".to_string()));
        seed(&kit, 13, |data| data.quantity = Some(Decimal::ONE));

        let by_item = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                search: Some("oleo".to_string()),
                ..request()
            },
        )
        .await;
        let by_number = numbers(
            &kit,
            ListPurchaseRequestsRequest {
                search: Some(format!("12/{}", year())),
                ..request()
            },
        )
        .await;

        assert_eq!(by_item, [format!("012/{}", year())]);
        assert_eq!(by_number, [format!("012/{}", year())]);
    }

    #[tokio::test]
    async fn lists_only_the_companys_requests() {
        let kit = Kit::new();
        let other = Kit::new();
        other.waiting();

        let response = usecase(&kit).handle(&kit.owner(), request()).await.unwrap();

        assert!(response.data.is_empty());
        assert_eq!(response.meta.total, 0);
    }

    #[tokio::test]
    async fn embeds_the_product_names() {
        let kit = Kit::new();
        let mut request_with_product = kit.new_request(5, "Óleo");
        request_with_product
            .update(
                crate::enterprise::entities::purchase_request::RequestChanges {
                    product_id: Some(Some(kit.oil)),
                    ..Default::default()
                },
                today(),
            )
            .unwrap();
        request_with_product
            .add_quote(Quote::new(Some("Loja A"), 100, 0, Utc::now()).unwrap())
            .unwrap();
        let quote_id = request_with_product.quotes()[0].id();
        request_with_product
            .buy(
                &Purchase {
                    selection: pick(quote_id, None),
                    bought_on: None,
                    bought_by: Some("Marquinho".to_string()),
                },
                false,
                None,
                today(),
                Utc::now(),
            )
            .unwrap();
        kit.seed(&request_with_product);

        let response = usecase(&kit).handle(&kit.owner(), request()).await.unwrap();

        assert_eq!(response.labels.product(kit.oil), Some("Óleo 15W40"));
    }

    #[tokio::test]
    async fn needs_purchase_request_read() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:read"]), request())
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:read"))
        ));
    }
}
