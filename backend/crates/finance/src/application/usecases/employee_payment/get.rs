use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::advance_carries::AdvanceCarries;
use super::label_ids;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::employee_payment::EmployeePayment;

pub struct GetEmployeePaymentRequest {
    pub id: Uuid,
}

pub struct GetEmployeePaymentResponse {
    pub data: EmployeePayment,
    pub labels: Labels,
    pub undeducted_advances: HashMap<Uuid, i64>,
    pub carries: AdvanceCarries,
}

pub struct GetEmployeePaymentUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl GetEmployeePaymentUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetEmployeePaymentRequest,
    ) -> Result<GetEmployeePaymentResponse, UseCaseError> {
        actor.require("employee_payment:read")?;

        let payment = self
            .repositories
            .employee_payments
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee_payment"))?;
        let carries = AdvanceCarries::load(
            &self.repositories,
            actor.company_id(),
            &[payment.employee_id()],
        )
        .await?;
        let undeducted_advances = carries
            .undeducted(
                &self.repositories,
                actor.company_id(),
                std::slice::from_ref(&payment),
            )
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&payment)),
        )
        .await?;

        Ok(GetEmployeePaymentResponse {
            data: payment,
            labels,
            undeducted_advances,
            carries,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::employee_payment::tests::recorded;
    use crate::application::usecases::fixtures::Kit;

    #[tokio::test]
    async fn gets_a_payment_with_its_employee_and_payable() {
        let kit = Kit::new();
        let jose = kit.employee("José");
        let payment = recorded(&kit, jose, "salary", "2026-09", 250_000).await;

        let response = GetEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["employee_payment:read"]),
                GetEmployeePaymentRequest { id: payment.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, payment);
        assert_eq!(response.labels.partner(jose), Some("José"));
        assert_eq!(
            response.labels.title_of(payment.id()).unwrap().amount(),
            250_000
        );
    }

    #[tokio::test]
    async fn another_companys_payment_is_not_found_and_reading_needs_the_permission() {
        let kit = Kit::new();
        let other = Kit::new();
        let maria = other.employee("Maria");
        let payment = recorded(&other, maria, "salary", "2026-09", 250_000).await;
        kit.store
            .seed(|state| state.employee_payments.push(payment.clone()));
        let usecase = GetEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetEmployeePaymentRequest { id: payment.id() })
                .await,
            Err(UseCaseError::NotFound("employee_payment"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["title:read", "employee_payment:create"]),
                    GetEmployeePaymentRequest { id: payment.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("employee_payment:read"))
        ));
    }
}
