use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::find;
use crate::application::repositories::ScaleRepository;
use crate::enterprise::entities::Scale;

pub(crate) struct GetScaleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetScaleResponse {
    pub(crate) data: Scale,
}

pub(crate) struct GetScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
}

impl GetScaleUseCase {
    pub(crate) fn new(scale_repository: Arc<dyn ScaleRepository>) -> Self {
        Self { scale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetScaleRequest,
    ) -> Result<GetScaleResponse, UseCaseError> {
        actor.require("scale:read")?;

        let scale = find(&self.scale_repository, actor, request.id).await?;

        Ok(GetScaleResponse { data: scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, not_found, restricted};
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn gets_a_scale_of_the_company_only() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let saved = fake.add_scale(scale(company));
        let usecase = GetScaleUseCase::new(fake.clone());
        let reader = restricted(company, &["scale:read"]);

        let found = usecase
            .handle(&reader, GetScaleRequest { id: saved.id() })
            .await
            .unwrap();
        let other = usecase
            .handle(
                &restricted(Uuid::now_v7(), &["scale:read"]),
                GetScaleRequest { id: saved.id() },
            )
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &[]),
                GetScaleRequest { id: saved.id() },
            )
            .await;

        assert_eq!(found.data, saved);
        assert_eq!(not_found(&other), Some("scale"));
        assert!(is_forbidden(&forbidden));
    }
}
