use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::TitleRepository;
use crate::enterprise::entities::Title;

pub(crate) struct GetTitleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetTitleResponse {
    pub(crate) data: Title,
}

pub(crate) struct GetTitleUseCase {
    title_repository: Arc<dyn TitleRepository>,
}

impl GetTitleUseCase {
    pub(crate) fn new(title_repository: Arc<dyn TitleRepository>) -> Self {
        Self { title_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetTitleRequest,
    ) -> Result<GetTitleResponse, UseCaseError> {
        actor.require("title:read")?;

        let data = self
            .title_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;

        Ok(GetTitleResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{is_not_found, owner};
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::value_objects::TitleOrigin;

    #[tokio::test]
    async fn gets_a_title_of_the_company_only() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let title = stored_title(
            &fake,
            company_id,
            TitleOrigin::Manual,
            &[("2026-02-01", 10)],
        )
        .await;
        let usecase = GetTitleUseCase::new(fake.clone());

        let found = usecase
            .handle(&owner(company_id), GetTitleRequest { id: title.id() })
            .await;
        let other = usecase
            .handle(&owner(Uuid::now_v7()), GetTitleRequest { id: title.id() })
            .await;

        assert_eq!(found.unwrap().data.id(), title.id());
        assert!(is_not_found(&other));
    }
}
