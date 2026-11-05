use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError, now};

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::defaults_repository::{
    Defaults, DefaultsRepository, SeededCounts,
};
use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::rubric::farm_october_2026;

pub struct EnsurePayrollDefaultsRequest;

pub struct EnsurePayrollDefaultsResponse {
    pub data: SeededCounts,
}

pub struct EnsurePayrollDefaultsUseCase {
    defaults_repository: Arc<dyn DefaultsRepository>,
    company_directory: Arc<dyn CompanyDirectory>,
}

impl EnsurePayrollDefaultsUseCase {
    pub fn new(
        defaults_repository: Arc<dyn DefaultsRepository>,
        company_directory: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            defaults_repository,
            company_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: EnsurePayrollDefaultsRequest,
    ) -> Result<EnsurePayrollDefaultsResponse, UseCaseError> {
        let company_id = actor.company_id();
        if self.defaults_repository.seeded(company_id).await? {
            return Ok(EnsurePayrollDefaultsResponse {
                data: SeededCounts::default(),
            });
        }
        let kind = self
            .company_directory
            .kind(company_id)
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let at = now();
        let defaults = Defaults {
            charge_profile: ChargeProfile::seed(company_id, kind, at),
            rubrics: match kind {
                CompanyKind::Farm => farm_october_2026(company_id, at),
                CompanyKind::GrainMerchant => Vec::new(),
            },
            administrative: CostCenter::administrative(company_id, at),
        };
        let system = Actor::system(actor.caller().request_id(), company_id);
        let action = move |counts: SeededCounts| {
            ActionPerformed::new(&system, "payroll.defaults.seed", "company", company_id).after(
                json!({
                    "company_kind": kind.as_str(),
                    "charge_profiles": counts.charge_profiles,
                    "rubrics": counts.rubrics,
                    "cost_centers": counts.cost_centers,
                }),
            )
        };
        let data = self
            .defaults_repository
            .seed(company_id, &defaults, &action)
            .await?;
        Ok(EnsurePayrollDefaultsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::charge_profile_repository::ChargeProfileRepository;
    use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
    use crate::application::repositories::traits::rubric_repository::RubricRepository;
    use crate::application::usecases::fixtures::{World, member};

    fn usecase(world: &World) -> EnsurePayrollDefaultsUseCase {
        EnsurePayrollDefaultsUseCase::new(world.store.clone(), world.directories())
    }

    #[tokio::test]
    async fn seeds_the_farm_profile_rubrics_and_administrativo_once() {
        let world = World::farm();
        let actor = member(world.company_id, &[]);

        let first = usecase(&world)
            .handle(&actor, EnsurePayrollDefaultsRequest)
            .await
            .unwrap();
        let second = usecase(&world)
            .handle(&actor, EnsurePayrollDefaultsRequest)
            .await
            .unwrap();

        assert_eq!(
            first.data,
            SeededCounts {
                charge_profiles: 1,
                rubrics: 11,
                cost_centers: 1
            }
        );
        assert_eq!(second.data, SeededCounts::default());
        let profiles = ChargeProfileRepository::list(world.store.as_ref(), world.company_id)
            .await
            .unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].rates().fpas, "604");
        assert_eq!(
            RubricRepository::list(world.store.as_ref(), world.company_id)
                .await
                .unwrap()
                .len(),
            11
        );
        let centers = CostCenterRepository::list(world.store.as_ref(), world.company_id)
            .await
            .unwrap();
        assert_eq!(centers.len(), 1);
        assert_eq!(centers[0].name().as_str(), "Administrativo");
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "payroll.defaults.seed");
        assert_eq!(actions[0].actor, CallerKind::System);
        assert_eq!(actions[0].after.as_ref().unwrap()["rubrics"], 11);
    }

    #[tokio::test]
    async fn a_grain_merchant_gets_its_profile_and_no_rubrics() {
        let mut world = World::farm();
        world.company_id = Uuid::now_v7();
        world.directories = world
            .directories
            .clone()
            .company(world.company_id, CompanyKind::GrainMerchant);

        let response = usecase(&world)
            .handle(&member(world.company_id, &[]), EnsurePayrollDefaultsRequest)
            .await
            .unwrap();

        assert_eq!(response.data.rubrics, 0);
        let profiles = ChargeProfileRepository::list(world.store.as_ref(), world.company_id)
            .await
            .unwrap();
        assert_eq!(profiles[0].rates().fpas, "515");
    }

    #[tokio::test]
    async fn an_unknown_company_is_not_found() {
        let world = World::farm();

        assert!(matches!(
            usecase(&world)
                .handle(&member(Uuid::now_v7(), &[]), EnsurePayrollDefaultsRequest)
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }
}
