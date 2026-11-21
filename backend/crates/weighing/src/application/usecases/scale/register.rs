use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{check_responsible, snapshot};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::ScaleRepository;
use crate::application::usecases::accepted;
use crate::enterprise::entities::Scale;

pub(crate) struct RegisterScaleRequest {
    pub(crate) name: String,
    pub(crate) responsible_user_id: Uuid,
}

pub(crate) struct RegisterScaleResponse {
    pub(crate) data: Scale,
}

pub(crate) struct RegisterScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    memberships: Arc<dyn MembershipDirectory>,
}

impl RegisterScaleUseCase {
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
        request: RegisterScaleRequest,
    ) -> Result<RegisterScaleResponse, UseCaseError> {
        actor.require("scale:create")?;

        let scale = Scale::new(
            actor.company_id(),
            &request.name,
            request.responsible_user_id,
        )?;
        check_responsible(
            &self.memberships,
            actor.company_id(),
            request.responsible_user_id,
        )
        .await?;

        let action = ActionPerformed::new(actor, "weighing.scale.register", "scale", scale.id())
            .after(snapshot(&scale));
        accepted(self.scale_repository.register(&scale, &action).await?)?;

        Ok(RegisterScaleResponse { data: scale })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::FakePorts;
    use crate::application::repositories::fakes::FakeWeighing;
    use crate::application::usecases::support::{
        invalid_field, is_forbidden, owner, restricted, rule_code,
    };

    fn request(name: &str, responsible_user_id: Uuid) -> RegisterScaleRequest {
        RegisterScaleRequest {
            name: name.into(),
            responsible_user_id,
        }
    }

    #[tokio::test]
    async fn registers_a_scale_with_a_member_who_reads_tickets() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let (company, responsible) = (Uuid::now_v7(), Uuid::now_v7());
        ports.allow(company, responsible, "ticket:read");

        let scale = RegisterScaleUseCase::new(fake.clone(), ports)
            .handle(
                &restricted(company, &["scale:create"]),
                request("Balança da matriz", responsible),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(fake.scale(scale.id()), Some(scale));
        assert_eq!(fake.actions()[0].action, "weighing.scale.register");
    }

    #[tokio::test]
    async fn rejects_a_responsible_without_ticket_read_a_taken_name_and_a_missing_permission() {
        let (fake, ports) = (FakeWeighing::new(), FakePorts::new());
        let (company, responsible) = (Uuid::now_v7(), Uuid::now_v7());
        ports.allow(company, responsible, "ticket:read");
        let usecase = RegisterScaleUseCase::new(fake.clone(), ports);
        usecase
            .handle(&owner(company), request("Matriz", responsible))
            .await
            .unwrap();

        let outsider = usecase
            .handle(&owner(company), request("Filial", Uuid::now_v7()))
            .await;
        let taken = usecase
            .handle(&owner(company), request(" Matriz ", responsible))
            .await;
        let empty = usecase
            .handle(&owner(company), request(" ", responsible))
            .await;
        let forbidden = usecase
            .handle(
                &restricted(company, &["scale:read"]),
                request("X", responsible),
            )
            .await;

        assert_eq!(rule_code(&outsider), Some("invalid_responsible"));
        assert_eq!(rule_code(&taken), Some("name_in_use"));
        assert_eq!(invalid_field(&empty), Some("name"));
        assert!(is_forbidden(&forbidden));
        assert_eq!(fake.actions().len(), 1);
    }
}
