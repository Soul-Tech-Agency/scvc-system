use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::ScaleRepository;
use crate::enterprise::entities::Scale;

pub(crate) struct ListScalesRequest {
    pub(crate) page: PageRequest,
}

pub(crate) struct ListScalesResponse {
    pub(crate) data: Vec<Scale>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListScalesUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
}

impl ListScalesUseCase {
    pub(crate) fn new(scale_repository: Arc<dyn ScaleRepository>) -> Self {
        Self { scale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListScalesRequest,
    ) -> Result<ListScalesResponse, UseCaseError> {
        actor.require("scale:read")?;

        let page = self
            .scale_repository
            .list(actor.company_id(), &request.page)
            .await?;

        Ok(ListScalesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};

    #[tokio::test]
    async fn lists_the_company_scales_by_name() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        for name in ["Filial", "Matriz"] {
            fake.add_scale(Scale::new(company, name, Uuid::now_v7()).unwrap());
        }
        fake.add_scale(Scale::new(Uuid::now_v7(), "Outra", Uuid::now_v7()).unwrap());
        let usecase = ListScalesUseCase::new(fake);

        let response = usecase
            .handle(
                &owner(company),
                ListScalesRequest {
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await
            .unwrap();
        let forbidden = usecase
            .handle(
                &restricted(company, &[]),
                ListScalesRequest {
                    page: PageRequest::new(None, None).unwrap(),
                },
            )
            .await;

        let names: Vec<_> = response.data.iter().map(Scale::name).collect();
        assert_eq!(names, ["Filial", "Matriz"]);
        assert_eq!(response.meta.total, 2);
        assert!(is_forbidden(&forbidden));
    }
}
