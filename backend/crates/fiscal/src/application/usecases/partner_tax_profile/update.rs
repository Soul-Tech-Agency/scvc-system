use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PartnerProfile, partners, resolve};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::application::usecases::tax_profile::ensure_defaults;
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

pub struct UpdatePartnerTaxProfileRequest {
    pub partner_id: Uuid,
    pub profile_id: Option<Uuid>,
}

pub struct UpdatePartnerTaxProfileResponse {
    pub data: PartnerProfile,
}

pub struct UpdatePartnerTaxProfileUseCase {
    partner_tax_profile_repository: Arc<dyn PartnerTaxProfileRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

fn state(profile_id: Option<Uuid>, partner_id: Uuid) -> serde_json::Value {
    json!({ "partner_id": partner_id, "profile_id": profile_id })
}

impl UpdatePartnerTaxProfileUseCase {
    pub fn new(
        partner_tax_profile_repository: Arc<dyn PartnerTaxProfileRepository>,
        tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            partner_tax_profile_repository,
            tax_profile_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePartnerTaxProfileRequest,
    ) -> Result<UpdatePartnerTaxProfileResponse, UseCaseError> {
        actor.require("partner_tax_profile:update")?;

        let partner = partners(
            self.partner_directory.as_ref(),
            actor.company_id(),
            vec![request.partner_id],
        )
        .await?
        .remove(&request.partner_id)
        .ok_or(UseCaseError::NotFound("partner"))?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;
        if let Some(profile_id) = request.profile_id {
            self.tax_profile_repository
                .find_by_id(actor.company_id(), profile_id)
                .await?
                .ok_or(UseCaseError::NotFound("tax_profile"))?;
        }

        let stored = self
            .partner_tax_profile_repository
            .find(actor.company_id(), request.partner_id)
            .await?;
        let before = stored.map(|set| set.profile_id());
        let wanted = request.profile_id.map(|profile_id| {
            PartnerTaxProfile::new(actor.company_id(), request.partner_id, profile_id)
        });
        if before != request.profile_id {
            let action = ActionPerformed::new(
                actor,
                "fiscal.partner_tax_profile.update",
                "partner_tax_profile",
                request.partner_id,
            )
            .before(state(before, request.partner_id))
            .after(state(request.profile_id, request.partner_id))
            .subject_ids([request.partner_id]);
            match (&wanted, stored) {
                (Some(wanted), _) => {
                    self.partner_tax_profile_repository
                        .set(wanted, &action)
                        .await?
                }
                (None, Some(stored)) => {
                    self.partner_tax_profile_repository
                        .clear(&stored, &action)
                        .await?
                }
                (None, None) => {}
            }
        }

        let resolved = resolve(
            self.tax_profile_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            vec![(request.partner_id, Some(partner), wanted)],
        )
        .await?;
        resolved
            .into_iter()
            .next()
            .map(|data| UpdatePartnerTaxProfileResponse { data })
            .ok_or(UseCaseError::NotFound("partner"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::partner_tax_profile_repository::FakePartnerTaxProfileRepository;
    use crate::application::usecases::fixtures::{FARMER_CPF, member, partner, tax_profile};
    use crate::application::usecases::partner_tax_profile::ProfileSource;
    use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

    struct Setup {
        company_id: Uuid,
        partner_id: Uuid,
        cooperative: CustomerTaxProfile,
        set: Arc<FakePartnerTaxProfileRepository>,
        usecase: UpdatePartnerTaxProfileUseCase,
    }

    fn setup(stored: Vec<PartnerTaxProfile>, removed_profile: bool) -> Setup {
        let company_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        let mut cooperative = tax_profile(company_id, "Cooperativa");
        if removed_profile {
            cooperative.remove().unwrap();
        }
        let stored = stored
            .into_iter()
            .map(|_| PartnerTaxProfile::new(company_id, partner_id, cooperative.id()))
            .collect();
        let set = Arc::new(FakePartnerTaxProfileRepository::with(stored));
        Setup {
            company_id,
            partner_id,
            cooperative: cooperative.clone(),
            set: set.clone(),
            usecase: UpdatePartnerTaxProfileUseCase::new(
                set,
                Arc::new(FakeCustomerTaxProfileRepository::with(vec![cooperative])),
                Arc::new(FakePartnerDirectory::default().with(
                    company_id,
                    partner(
                        partner_id,
                        "João da Silva",
                        FARMER_CPF,
                        Some("9012345678"),
                        "PR",
                    ),
                )),
            ),
        }
    }

    fn placeholder() -> PartnerTaxProfile {
        PartnerTaxProfile::new(Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7())
    }

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["partner_tax_profile:update"])
    }

    #[tokio::test]
    async fn sets_a_profile_added_by_the_company_on_a_partner() {
        let setup = setup(vec![], false);

        let resolved = setup
            .usecase
            .handle(
                &actor(setup.company_id),
                UpdatePartnerTaxProfileRequest {
                    partner_id: setup.partner_id,
                    profile_id: Some(setup.cooperative.id()),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(resolved.source, ProfileSource::Set);
        assert_eq!(resolved.profile.unwrap().id(), setup.cooperative.id());
        assert_eq!(setup.set.all().len(), 1);
        let action = &setup.set.actions()[0];
        assert_eq!(action.action, "fiscal.partner_tax_profile.update");
        assert_eq!(action.subject_ids, [setup.partner_id]);
    }

    #[tokio::test]
    async fn clearing_it_goes_back_to_the_derived_profile() {
        let setup = setup(vec![placeholder()], false);

        let resolved = setup
            .usecase
            .handle(
                &actor(setup.company_id),
                UpdatePartnerTaxProfileRequest {
                    partner_id: setup.partner_id,
                    profile_id: None,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(resolved.source, ProfileSource::Derived);
        assert_eq!(resolved.profile.unwrap().name(), "Produtor rural");
        assert!(setup.set.all().is_empty());
        assert_eq!(
            setup.set.actions()[0].after.as_ref().unwrap()["profile_id"],
            json!(null)
        );
    }

    #[tokio::test]
    async fn a_removed_or_unknown_profile_and_an_unknown_partner_are_not_found() {
        let setup = setup(vec![], true);

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    UpdatePartnerTaxProfileRequest {
                        partner_id: setup.partner_id,
                        profile_id: Some(setup.cooperative.id()),
                    },
                )
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
        assert!(matches!(
            setup
                .usecase
                .handle(
                    &actor(setup.company_id),
                    UpdatePartnerTaxProfileRequest {
                        partner_id: Uuid::now_v7(),
                        profile_id: None,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(setup.set.actions().is_empty());
    }

    #[tokio::test]
    async fn nothing_changed_writes_nothing_and_requires_the_permission() {
        let setup = setup(vec![], false);

        setup
            .usecase
            .handle(
                &actor(setup.company_id),
                UpdatePartnerTaxProfileRequest {
                    partner_id: setup.partner_id,
                    profile_id: None,
                },
            )
            .await
            .unwrap();
        assert!(setup.set.actions().is_empty());
        assert!(matches!(
            setup
                .usecase
                .handle(
                    &member(setup.company_id, &["partner_tax_profile:read"]),
                    UpdatePartnerTaxProfileRequest {
                        partner_id: setup.partner_id,
                        profile_id: None,
                    },
                )
                .await,
            Err(UseCaseError::Forbidden("partner_tax_profile:update"))
        ));
    }
}
