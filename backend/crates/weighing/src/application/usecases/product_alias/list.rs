use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::{AliasRepository, ProductAliasFilter};
use crate::application::usecases::participant_alias::list::search;
use crate::enterprise::entities::ProductAlias;

pub(crate) struct ListProductAliasesRequest {
    pub(crate) scale_id: Option<Uuid>,
    pub(crate) linked: Option<bool>,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) search: Option<String>,
    pub(crate) page: PageRequest,
}

pub(crate) struct ListProductAliasesResponse {
    pub(crate) data: Vec<ProductAlias>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListProductAliasesUseCase {
    alias_repository: Arc<dyn AliasRepository>,
}

impl ListProductAliasesUseCase {
    pub(crate) fn new(alias_repository: Arc<dyn AliasRepository>) -> Self {
        Self { alias_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListProductAliasesRequest,
    ) -> Result<ListProductAliasesResponse, UseCaseError> {
        actor.require("product_alias:read")?;

        let filter = ProductAliasFilter {
            scale_id: request.scale_id,
            linked: request.linked,
            product_id: request.product_id,
            search: search(request.search),
        };
        let page = self
            .alias_repository
            .list_products(actor.company_id(), &filter, &request.page)
            .await?;

        Ok(ListProductAliasesResponse {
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

    fn list(linked: Option<bool>, search: Option<&str>) -> ListProductAliasesRequest {
        ListProductAliasesRequest {
            scale_id: None,
            linked,
            product_id: None,
            search: search.map(Into::into),
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn filters_linked_and_searches_by_name() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let scale = fake.add_scale(scale(company));
        RegisterTicketUseCase::new(fake.clone())
            .handle(&owner(company), request(scale.id(), "1"))
            .await
            .unwrap();
        let usecase = ListProductAliasesUseCase::new(fake.clone());

        let unlinked = usecase
            .handle(&owner(company), list(Some(false), Some("milho")))
            .await
            .unwrap();
        let linked = usecase
            .handle(&owner(company), list(Some(true), None))
            .await
            .unwrap();
        let forbidden = usecase
            .handle(&restricted(company, &[]), list(None, None))
            .await;

        assert_eq!(unlinked.meta.total, 1);
        assert_eq!(linked.meta.total, 0);
        assert!(is_forbidden(&forbidden));
    }
}
