use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::AliasRepository;
use crate::enterprise::entities::ProductAlias;

pub(crate) struct GetProductAliasRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetProductAliasResponse {
    pub(crate) data: ProductAlias,
}

pub(crate) struct GetProductAliasUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl GetProductAliasUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetProductAliasRequest,
    ) -> Result<GetProductAliasResponse, UseCaseError> {
        actor.require("product_alias:read")?;

        let alias = self
            .alias_repository
            .find_product(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("product_alias"))?;

        Ok(GetProductAliasResponse { data: alias })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, not_found, owner, restricted};
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn gets_an_alias_of_the_company() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let alias = fake.product_aliases()[0].clone();
        let usecase = GetProductAliasUseCase::new(fake);

        let found = usecase
            .handle(
                &restricted(company, &["product_alias:read"]),
                GetProductAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();
        let other = usecase
            .handle(
                &owner(Uuid::now_v7()),
                GetProductAliasRequest { id: alias.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &[]),
                GetProductAliasRequest { id: alias.id() },
            )
            .await;

        assert_eq!(found.data, alias);
        assert_eq!(not_found(&other), Some("product_alias"));
        assert!(is_forbidden(&forbidden));
    }
}
