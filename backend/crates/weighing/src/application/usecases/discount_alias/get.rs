use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::AliasRepository;
use crate::enterprise::entities::DiscountAlias;

pub(crate) struct GetDiscountAliasRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetDiscountAliasResponse {
    pub(crate) data: DiscountAlias,
}

pub(crate) struct GetDiscountAliasUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl GetDiscountAliasUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetDiscountAliasRequest,
    ) -> Result<GetDiscountAliasResponse, UseCaseError> {
        actor.require("discount_alias:read")?;

        let alias = self
            .alias_repository
            .find_discount(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("discount_alias"))?;

        Ok(GetDiscountAliasResponse { data: alias })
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
        let alias = fake.discount_aliases()[0].clone();
        let usecase = GetDiscountAliasUseCase::new(fake);

        let found = usecase
            .handle(
                &restricted(company, &["discount_alias:read"]),
                GetDiscountAliasRequest { id: alias.id() },
            )
            .await
            .unwrap();
        let other = usecase
            .handle(
                &owner(Uuid::now_v7()),
                GetDiscountAliasRequest { id: alias.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &[]),
                GetDiscountAliasRequest { id: alias.id() },
            )
            .await;

        assert_eq!(found.data, alias);
        assert_eq!(not_found(&other), Some("discount_alias"));
        assert!(is_forbidden(&forbidden));
    }
}
