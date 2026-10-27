use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::company_link_repository::{
    CompanyLinkRepository, CompanyLinkView,
};

pub struct ListCompanyLinksRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCompanyLinksResponse {
    pub data: Vec<CompanyLinkView>,
    pub meta: PageMeta,
}

pub struct ListCompanyLinksUseCase {
    company_link_repository: Arc<dyn CompanyLinkRepository>,
}

impl ListCompanyLinksUseCase {
    pub fn new(company_link_repository: Arc<dyn CompanyLinkRepository>) -> Self {
        Self {
            company_link_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCompanyLinksRequest,
    ) -> Result<ListCompanyLinksResponse, UseCaseError> {
        actor.caller().require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let links = self
            .company_link_repository
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListCompanyLinksResponse {
            data: links.items,
            meta: PageMeta::new(&page, links.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_link_repository::FakeCompanyLinkRepository;
    use crate::application::usecases::company_link::{sides, view};
    use crate::application::usecases::fixtures::restricted_in;

    fn request() -> ListCompanyLinksRequest {
        ListCompanyLinksRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn ac1_ac8_any_member_of_either_side_lists_the_link() {
        let sides = sides();
        let link = view(&sides);
        let usecase =
            ListCompanyLinksUseCase::new(Arc::new(FakeCompanyLinkRepository::with(vec![
                link.clone(),
            ])));

        for company in [&sides.farm, &sides.merchant] {
            let listed = usecase
                .handle(&restricted_in(company, Uuid::now_v7(), &[]), request())
                .await
                .unwrap();
            assert_eq!(listed.data, std::slice::from_ref(&link));
            assert_eq!(listed.meta.total, 1);
        }
    }

    #[tokio::test]
    async fn an_integration_key_is_forbidden() {
        let sides = sides();
        let usecase = ListCompanyLinksUseCase::new(Arc::new(FakeCompanyLinkRepository::with(
            vec![view(&sides)],
        )));
        let key = Actor::integration(None, Uuid::now_v7(), sides.farm.id(), Default::default());

        assert!(matches!(
            usecase.handle(&key, request()).await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn another_company_lists_nothing() {
        let sides = sides();
        let other = crate::application::usecases::fixtures::company_owned_by(Uuid::now_v7());
        let usecase = ListCompanyLinksUseCase::new(Arc::new(FakeCompanyLinkRepository::with(
            vec![view(&sides)],
        )));

        let listed = usecase
            .handle(&restricted_in(&other, Uuid::now_v7(), &[]), request())
            .await
            .unwrap();

        assert!(listed.data.is_empty());
        assert_eq!(listed.meta.total, 0);
    }
}
