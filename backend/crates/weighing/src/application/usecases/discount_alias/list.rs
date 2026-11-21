use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AliasRepository, DiscountAliasFilter};
use crate::application::usecases::participant_alias::list::search;
use crate::enterprise::entities::DiscountAlias;

pub(crate) struct ListDiscountAliasesRequest {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) search: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListDiscountAliasesResponse {
    pub(crate) data: Vec<DiscountAlias>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListDiscountAliasesUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl ListDiscountAliasesUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListDiscountAliasesRequest,
    ) -> Result<ListDiscountAliasesResponse, UseCaseError> {
        actor.require("discount_alias:read")?;

        let filter = DiscountAliasFilter {
            scale_id: request.scale_id,
            search: search(request.search),
        };
        let page = self
            .alias_repository
            .list_discounts(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListDiscountAliasesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::application::usecases::ticket::register::RegisterTicketUseCase;
    use crate::application::usecases::ticket::register::tests::request;
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn lists_and_searches_the_discount_aliases() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let usecase = ListDiscountAliasesUseCase::new(fake);
        let list = |search: &str| ListDiscountAliasesRequest {
            scale_id: Some(scale.id()),
            search: Some(search.into()),
            page: PageRequest::new(None, None).unwrap(),
        };

        let found = usecase.handle(&owner(company), list("umid")).await.unwrap();
        let none = usecase
            .handle(&owner(company), list("impureza"))
            .await
            .unwrap();
        let forbidden = usecase.handle(&restricted(company, &[]), list("")).await;

        assert_eq!(found.data[0].name(), "UMIDADE");
        assert_eq!(none.meta.total, 0);
        assert!(is_forbidden(&forbidden));
    }
}
