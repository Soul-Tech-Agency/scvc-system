use std::collections::HashMap;

use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::advance_carries::AdvanceCarries;
use super::{label_ids, month_range};
use crate::application::repositories::traits::employee_payment_repository::EmployeePaymentFilter;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, page, parse};
use crate::enterprise::entities::employee_payment::EmployeePayment;

pub struct ListEmployeePaymentsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub employee_id: Option<Uuid>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub from_month: Option<String>,
    pub to_month: Option<String>,
    pub origin: Option<String>,
}

pub struct ListEmployeePaymentsResponse {
    pub data: Vec<EmployeePayment>,
    pub meta: PageMeta,
    pub amount: i64,
    pub labels: Labels,
    pub undeducted_advances: HashMap<Uuid, i64>,
    pub carries: AdvanceCarries,
    /// What the filtered advances still have for the next salaries.
    pub waiting_advances: i64,
}

pub struct ListEmployeePaymentsUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ListEmployeePaymentsUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListEmployeePaymentsRequest,
    ) -> Result<ListEmployeePaymentsResponse, UseCaseError> {
        actor.require("employee_payment:read")?;
        let page = page(request.page, request.per_page)?;
        let (from_month, to_month) =
            month_range(request.from_month.as_deref(), request.to_month.as_deref())?;
        let filter = EmployeePaymentFilter {
            employee_id: request.employee_id,
            kind: parse(request.kind.as_deref())?,
            status: parse(request.status.as_deref())?,
            from_month,
            to_month,
            origin: parse(request.origin.as_deref())?,
        };

        let payments = self
            .repositories
            .employee_payments
            .list(actor.company_id(), &filter, &page)
            .await?;
        let mut employees = payments.waiting_employees;
        employees.extend(payments.items.iter().map(EmployeePayment::employee_id));
        employees.sort_unstable();
        employees.dedup();
        let carries =
            AdvanceCarries::load(&self.repositories, actor.company_id(), &employees).await?;
        let undeducted_advances = carries
            .undeducted(&self.repositories, actor.company_id(), &payments.items)
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(payments.items.iter()),
        )
        .await?;

        Ok(ListEmployeePaymentsResponse {
            meta: PageMeta::new(&page, payments.total),
            amount: payments.amount,
            data: payments.items,
            labels,
            undeducted_advances,
            waiting_advances: carries.waiting(&filter),
            carries,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::employee_payment::cancel::{
        CancelEmployeePaymentRequest, CancelEmployeePaymentUseCase,
    };
    use crate::application::usecases::employee_payment::tests::recorded;
    use crate::application::usecases::fixtures::Kit;

    fn request() -> ListEmployeePaymentsRequest {
        ListEmployeePaymentsRequest {
            page: None,
            per_page: None,
            employee_id: None,
            kind: None,
            status: None,
            from_month: None,
            to_month: None,
            origin: None,
        }
    }

    async fn list(kit: &Kit, request: ListEmployeePaymentsRequest) -> ListEmployeePaymentsResponse {
        ListEmployeePaymentsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["employee_payment:read"]), request)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn filters_by_employee_months_and_kind_with_the_total_of_the_filter() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let maria = kit.employee("Maria");
        recorded(&kit, jose, "salary", "2026-08", 240_000).await;
        let september = recorded(&kit, jose, "salary", "2026-09", 250_000).await;
        let october = recorded(&kit, jose, "salary", "2026-10", 250_000).await;
        recorded(&kit, jose, "advance", "2026-10", 50_000).await;
        recorded(&kit, maria, "salary", "2026-09", 300_000).await;

        let listed = list(
            &kit,
            ListEmployeePaymentsRequest {
                employee_id: Some(jose),
                kind: Some("salary".to_string()),
                from_month: Some("2026-09".to_string()),
                to_month: Some("2026-10".to_string()),
                ..request()
            },
        )
        .await;

        assert_eq!(
            listed
                .data
                .iter()
                .map(EmployeePayment::id)
                .collect::<Vec<_>>(),
            [october.id(), september.id()]
        );
        assert_eq!(listed.meta.total, 2);
        assert_eq!(listed.amount, 500_000);
        assert_eq!(listed.labels.partner(jose), Some("José"));
        assert!(listed.labels.title_of(october.id()).is_some());
    }

    #[tokio::test]
    async fn the_total_leaves_canceled_payments_out() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        recorded(&kit, jose, "salary", "2026-09", 250_000).await;
        let advance = recorded(&kit, jose, "advance", "2026-09", 50_000).await;
        CancelEmployeePaymentUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                CancelEmployeePaymentRequest { id: advance.id() },
            )
            .await
            .unwrap();

        let listed = list(&kit, request()).await;

        assert_eq!(listed.data.len(), 2);
        assert_eq!(listed.amount, 250_000);
        assert!(listed.labels.title_of(advance.id()).is_none());
        let canceled = list(
            &kit,
            ListEmployeePaymentsRequest {
                status: Some("canceled".to_string()),
                ..request()
            },
        )
        .await;
        assert_eq!(canceled.data[0].id(), advance.id());
        assert_eq!(canceled.amount, 0);
    }

    #[tokio::test]
    async fn months_are_yyyy_mm_in_order_and_listing_needs_the_permission() {
        let kit = Kit::new();
        let usecase = ListEmployeePaymentsUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListEmployeePaymentsRequest {
                        from_month: Some("2026-10".to_string()),
                        to_month: Some("2026-09".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to_month",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    ListEmployeePaymentsRequest {
                        from_month: Some("10/2026".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "from_month",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["title:read", "finance_report:read"]),
                    request()
                )
                .await,
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
    }
}
