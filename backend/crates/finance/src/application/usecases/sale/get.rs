use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::SaleRepository;
use crate::enterprise::entities::Sale;

pub(crate) struct GetSaleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetSaleResponse {
    pub(crate) data: Sale,
}

pub(crate) struct GetSaleUseCase {
    sale_repository: Arc<dyn SaleRepository>,
}

impl GetSaleUseCase {
    pub(crate) fn new(sale_repository: Arc<dyn SaleRepository>) -> Self {
        Self { sale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetSaleRequest,
    ) -> Result<GetSaleResponse, UseCaseError> {
        actor.require("sale:read")?;

        let data = self
            .sale_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;

        Ok(GetSaleResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::sale::tests::sale;
    use crate::enterprise::value_objects::SaleSource;

    #[tokio::test]
    async fn gets_a_sale_of_the_company_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let sold = sale(company_id, SaleSource::Exit, None);
        fake.add_sale(sold.clone());
        let usecase = GetSaleUseCase::new(fake);

        assert!(
            usecase
                .handle(&owner(company_id), GetSaleRequest { id: sold.id() })
                .await
                .is_ok()
        );
        assert!(is_not_found(
            &usecase
                .handle(&owner(Uuid::now_v7()), GetSaleRequest { id: sold.id() })
                .await
        ));
        assert!(is_forbidden(
            &usecase
                .handle(
                    &restricted(company_id, &[]),
                    GetSaleRequest { id: sold.id() }
                )
                .await
        ));
    }
}
