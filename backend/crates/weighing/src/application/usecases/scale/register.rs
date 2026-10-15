use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, ScaleLabels, check_responsible, scale_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::scale::Scale;

pub struct RegisterScaleRequest {
    pub name: String,
    pub responsible_user_id: Uuid,
}

pub struct RegisterScaleResponse {
    pub data: Scale,
    pub labels: ScaleLabels,
}

pub struct RegisterScaleUseCase {
    scale_repository: Arc<dyn ScaleRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl RegisterScaleUseCase {
    pub fn new(
        scale_repository: Arc<dyn ScaleRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            scale_repository,
            membership_directory,
        }
    }

    pub async fn handle(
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
            self.membership_directory.as_ref(),
            actor.company_id(),
            scale.responsible_user_id(),
        )
        .await?;
        if self
            .scale_repository
            .name_taken(actor.company_id(), scale.name(), None)
            .await?
        {
            return Err(conflict("scale_name_in_use", NAME_IN_USE));
        }

        let action = ActionPerformed::new(actor, "weighing.scale.register", "scale", scale.id())
            .after(scale_json(&scale));
        self.scale_repository.register(&scale, &action).await?;

        let labels = ScaleLabels::load(
            self.scale_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&scale],
        )
        .await?;
        Ok(RegisterScaleResponse {
            data: scale,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::membership_directory::FakeMembershipDirectory;
    use crate::application::repositories::fakes::store::FakeStore;
    use crate::application::usecases::fixtures::{member, owner, scale};

    struct Setup {
        company_id: Uuid,
        ana: Uuid,
        store: Arc<FakeStore>,
        usecase: RegisterScaleUseCase,
    }

    fn setup(store: FakeStore, company_id: Uuid) -> Setup {
        let ana = Uuid::now_v7();
        let store = Arc::new(store);
        let memberships = FakeMembershipDirectory::default()
            .allowing(company_id, ana, "ticket:read")
            .named(company_id, ana, "Ana Souza");
        Setup {
            company_id,
            ana,
            usecase: RegisterScaleUseCase::new(store.clone(), Arc::new(memberships)),
            store,
        }
    }

    fn request(name: &str, responsible_user_id: Uuid) -> RegisterScaleRequest {
        RegisterScaleRequest {
            name: name.to_string(),
            responsible_user_id,
        }
    }

    #[tokio::test]
    async fn registers_a_scale_with_a_responsible_who_reads_tickets() {
        let company_id = Uuid::now_v7();
        let setup = setup(FakeStore::default(), company_id);

        let response = setup
            .usecase
            .handle(
                &member(company_id, &["scale:create"]),
                request(" Balança da matriz ", setup.ana),
            )
            .await
            .unwrap();

        assert_eq!(response.data.name(), "Balança da matriz");
        assert_eq!(response.data.company_id(), setup.company_id);
        assert_eq!(
            response.labels.responsible_name(setup.ana),
            Some("Ana Souza")
        );
        assert_eq!(response.labels.last_ticket_at(response.data.id()), None);
        assert!(setup.store.scale(response.data.id()).is_some());
        assert_eq!(setup.store.actions()[0].action, "weighing.scale.register");
    }

    #[tokio::test]
    async fn a_responsible_who_cannot_read_tickets_is_refused() {
        let company_id = Uuid::now_v7();
        let setup = setup(FakeStore::default(), company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(&owner(company_id), request("Balança", Uuid::now_v7()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "invalid_responsible",
                ..
            }))
        ));
        assert!(setup.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_name_used_by_another_scale_of_the_company_is_a_conflict() {
        let company_id = Uuid::now_v7();
        let setup = setup(
            FakeStore::default().with_scale(scale(company_id, "Balança da matriz")),
            company_id,
        );

        assert!(matches!(
            setup
                .usecase
                .handle(&owner(company_id), request("Balança da matriz", setup.ana))
                .await,
            Err(UseCaseError::Conflict {
                code: "scale_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn a_removed_scale_or_another_company_does_not_hold_the_name() {
        let company_id = Uuid::now_v7();
        let mut removed = scale(company_id, "Balança da matriz");
        removed.remove();
        let setup = setup(
            FakeStore::default()
                .with_scale(removed)
                .with_scale(scale(Uuid::now_v7(), "Balança da matriz")),
            company_id,
        );

        assert!(
            setup
                .usecase
                .handle(&owner(company_id), request("Balança da matriz", setup.ana))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_scale_create_and_a_name() {
        let company_id = Uuid::now_v7();
        let setup = setup(FakeStore::default(), company_id);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &member(company_id, &["scale:read"]),
                    request("Balança", setup.ana)
                )
                .await,
            Err(UseCaseError::Forbidden("scale:create"))
        ));
        assert!(matches!(
            setup
                .usecase
                .handle(&owner(company_id), request(" ", setup.ana))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
    }
}
