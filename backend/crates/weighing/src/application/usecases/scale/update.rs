use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{check_responsible, find, snapshot};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::ScaleRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Scale;

pub(crate) struct UpdateScaleRequest {
    pub(crate) id: Uuid,
    pub(crate) name: Option<String>,
    pub(crate) responsible_user_id: Option<Uuid>,
}

pub(crate) struct UpdateScaleResponse {
    pub(crate) data: Scale,
}

pub(crate) struct UpdateScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    memberships: Arc<dyn MembershipDirectory>,
}

impl UpdateScaleUseCase {
    pub(crate) fn new(
        scale_repository: Arc<dyn ScaleRepository>,
        memberships: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            scale_repository,
            memberships,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdateScaleRequest,
    ) -> Result<UpdateScaleResponse, UseCaseError> {
        actor.require("scale:update")?;

        let mut scale = find(&self.scale_repository, actor, request.id).await?;
        let before = snapshot(&scale);
        if let Some(name) = &request.name {
            scale.rename(name)?;
        }
        if let Some(responsible_user_id) = request.responsible_user_id {
            check_responsible(&self.memberships, actor.company_id(), responsible_user_id).await?;
            scale.assign(responsible_user_id);
        }

        let action = ActionPerformed::new(actor, "weighing.scale.update", "scale", scale.id())
            .before(before)
            .after(snapshot(&scale));
        accepted(self.scale_repository.update(&scale, &action).await?)?;

        Ok(UpdateScaleResponse { data: scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::scale::tests::scale;

    #[tokio::test]
    async fn changes_only_the_name_and_the_responsible() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let (company, responsible) = (Uuid::now_v7(), Uuid::now_v7());
        ports.allow(company, responsible, "ticket:read");
        let saved = fake.add_scale(scale(company));

        let updated = UpdateScaleUseCase::new(fake.clone(), ports)
            .handle(
                &restricted(company, &["scale:update"]),
                UpdateScaleRequest {
                    id: saved.id(),
                    name: Some("Filial".into()),
                    responsible_user_id: Some(responsible),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Filial");
        assert_eq!(updated.responsible_user_id(), responsible);
        assert_eq!(fake.scale(saved.id()), Some(updated));
        assert_eq!(fake.actions()[0].action, "weighing.scale.update");
    }

    #[tokio::test]
    async fn rejects_a_taken_name_an_invalid_responsible_and_a_missing_permission() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let company = Uuid::now_v7();
        let saved = fake.add_scale(scale(company));
        fake.add_scale(Scale::new(company, "Filial", Uuid::now_v7()).unwrap());
        let usecase = UpdateScaleUseCase::new(fake.clone(), ports);
        let request = |name: Option<&str>, responsible_user_id| UpdateScaleRequest {
            id: saved.id(),
            name: name.map(Into::into),
            responsible_user_id,
        };

        let taken = usecase
            .handle(&owner(company), request(Some("Filial"), None))
            .await;
        let outsider = usecase
            .handle(&owner(company), request(None, Some(Uuid::now_v7())))
            .await;
        let forbidden = usecase
            .handle(&restricted(company, &["scale:read"]), request(None, None))
            .await;

        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert_eq!(rule_code(&outsider), Some("invalid_responsible"));
        assert!(is_forbidden(&forbidden));
        assert!(fake.actions().is_empty());
    }
}
