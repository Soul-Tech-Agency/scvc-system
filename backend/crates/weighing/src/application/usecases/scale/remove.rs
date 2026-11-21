use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{find, snapshot};
use crate::application::repositories::ScaleRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Scale;

pub(crate) struct RemoveScaleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveScaleResponse {
    pub(crate) data: Scale,
}

pub(crate) struct RemoveScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
}

impl RemoveScaleUseCase {
    pub(crate) fn new(scale_repository: Arc<dyn ScaleRepository>) -> Self {
        Self { scale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveScaleRequest,
    ) -> Result<RemoveScaleResponse, UseCaseError> {
        actor.require("scale:delete")?;

        let mut scale = find(&self.scale_repository, actor, request.id).await?;
        let before = snapshot(&scale);
        scale.remove();

        let action = ActionPerformed::new(actor, "weighing.scale.remove", "scale", scale.id())
            .before(before)
            .after(snapshot(&scale));
        accepted(self.scale_repository.update(&scale, &action).await?)?;

        Ok(RemoveScaleResponse { data: scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, not_found, restricted};
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn removes_a_scale_once() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let saved = fake.add_scale(scale(company));
        let usecase = RemoveScaleUseCase::new(fake.clone());
        let actor = restricted(company, &["scale:delete"]);

        let removed = usecase
            .handle(&actor, RemoveScaleRequest { id: saved.id() })
            .await
            .unwrap()
            .data;
        let again = usecase
            .handle(&actor, RemoveScaleRequest { id: saved.id() })
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["scale:update"]),
                RemoveScaleRequest { id: saved.id() },
            )
            .await;

        assert!(removed.deleted_at().is_some());
        assert_eq!(fake.scale(saved.id()), Some(removed));
        assert_eq!(not_found(&again), Some("scale"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(fake.actions()[0].action, "weighing.scale.remove");
    }
}
