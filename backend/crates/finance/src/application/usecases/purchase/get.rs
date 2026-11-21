use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::PurchaseRepository;
use crate::enterprise::entities::Purchase;

pub(crate) struct GetPurchaseRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetPurchaseResponse {
    pub(crate) data: Purchase,
}

pub(crate) struct GetPurchaseUseCase {
    purchase_repository: Arc<dyn PurchaseRepository>,
}

impl GetPurchaseUseCase {
    pub(crate) fn new(purchase_repository: Arc<dyn PurchaseRepository>) -> Self {
        Self {
            purchase_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetPurchaseRequest,
    ) -> Result<GetPurchaseResponse, UseCaseError> {
        actor.require("purchase:read")?;

        let data = self
            .purchase_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;

        Ok(GetPurchaseResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};
    use crate::enterprise::entities::purchase::tests::purchase;

    #[tokio::test]
    async fn gets_a_purchase_of_the_company_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let bought = purchase(company_id, 1_000);
        fake.add_purchase(bought.clone());
        let usecase = GetPurchaseUseCase::new(fake);

        assert!(
            usecase
                .handle(&owner(company_id), GetPurchaseRequest { id: bought.id() })
                .await
                .is_ok()
        );
        assert!(is_not_found(
            &usecase
                .handle(
                    &owner(Uuid::now_v7()),
                    GetPurchaseRequest { id: bought.id() }
                )
                .await
        ));
    }
}
