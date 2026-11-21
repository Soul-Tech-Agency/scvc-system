use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::ScaleRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Scale;

pub(crate) struct PurgeScaleRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeScaleResponse {
    pub(crate) data: Scale,
}

pub(crate) struct PurgeScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
}

impl PurgeScaleUseCase {
    pub(crate) fn new(scale_repository: Arc<dyn ScaleRepository>) -> Self {
        Self { scale_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeScaleRequest,
    ) -> Result<PurgeScaleResponse, UseCaseError> {
        actor.require_owner()?;

        let scale = self
            .scale_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("scale"))?;

        let action = ActionPerformed::new(actor, "weighing.scale.purge", "scale", scale.id())
            .before(snapshot(&scale));
        accepted(self.scale_repository.purge(&scale, &action).await?)?;

        Ok(PurgeScaleResponse { data: scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::scale::tests::scale;
    use crate::enterprise::entities::ticket::tests::{fields, ticket};

    #[tokio::test]
    async fn purges_a_removed_scale_without_tickets() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let mut removed = scale(company);
        removed.remove();
        fake.add_scale(removed.clone());

        let purged = PurgeScaleUseCase::new(fake.clone())
            .handle(&owner(company), PurgeScaleRequest { id: removed.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(purged, removed);
        assert_eq!(fake.scale(removed.id()), None);
        assert_eq!(fake.actions()[0].action, "weighing.scale.purge");
    }

    #[tokio::test]
    async fn refuses_a_scale_with_tickets_and_anyone_but_the_owner() {
        let fake = FakeWeighing::new();
        let company = Uuid::now_v7();
        let saved = fake.add_scale(scale(company));
        let mut removed_ticket = ticket(fields(company, saved.id()));
        removed_ticket.remove().unwrap();
        fake.add_ticket(removed_ticket);
        let usecase = PurgeScaleUseCase::new(fake.clone());

        let with_tickets = usecase
            .handle(&owner(company), PurgeScaleRequest { id: saved.id() })
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["scale:delete"]),
                PurgeScaleRequest { id: saved.id() },
            )
            .await;

        assert_eq!(rule_code(&with_tickets), Some("scale_has_tickets"));
        assert!(is_forbidden(&forbidden));
        assert!(fake.scale(saved.id()).is_some());
    }
}
