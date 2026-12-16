use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{ResidueSettingView, views};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::residue_setting_repository::{
    ResidueSettingChange, ResidueSettingRepository,
};
use crate::enterprise::entities::residue_setting::{ResidueSetting, check_no_chain};

pub const MAX_ITEMS: usize = 100;

#[derive(Debug, Clone, Copy)]
pub struct ResidueSettingItem {
    pub grain_product_id: Uuid,
    pub residue_product_id: Option<Uuid>,
    pub expected_residue_product_id: Option<Uuid>,
}

pub struct UpdateResidueSettingsRequest {
    pub items: Vec<ResidueSettingItem>,
}

pub struct UpdateResidueSettingsResponse {
    pub data: Vec<ResidueSettingView>,
}

pub struct UpdateResidueSettingsUseCase {
    residue_setting_repository: Arc<dyn ResidueSettingRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl UpdateResidueSettingsUseCase {
    pub fn new(
        residue_setting_repository: Arc<dyn ResidueSettingRepository>,
        product_repository: Arc<dyn ProductRepository>,
    ) -> Self {
        Self {
            residue_setting_repository,
            product_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateResidueSettingsRequest,
    ) -> Result<UpdateResidueSettingsResponse, UseCaseError> {
        actor.require("product:update")?;
        check_items(&request.items)?;

        let company_id = actor.company_id();
        let current: HashMap<Uuid, Option<Uuid>> = self
            .residue_setting_repository
            .list(company_id)
            .await?
            .into_iter()
            .map(|setting| (setting.grain_product_id(), setting.residue_product_id()))
            .collect();

        let mut settings = Vec::with_capacity(request.items.len());
        for (index, item) in request.items.iter().enumerate() {
            let setting = self
                .configure(company_id, item)
                .await
                .map_err(|error| error.at_index(index))?;
            let stored = current.get(&item.grain_product_id).copied().flatten();
            if stored != item.expected_residue_product_id {
                return Err(RepositoryError::Conflict("inventory.products".to_string()).into());
            }
            settings.push((setting, stored, item.expected_residue_product_id));
        }

        let mut after = current.clone();
        for (setting, _, _) in &settings {
            after.insert(setting.grain_product_id(), setting.residue_product_id());
        }
        check_no_chain(&after)?;

        let changes: Vec<ResidueSettingChange> = settings
            .iter()
            .filter(|(setting, stored, _)| setting.residue_product_id() != *stored)
            .map(|(setting, _, expected)| ResidueSettingChange {
                setting: *setting,
                expected_residue_product_id: *expected,
            })
            .collect();
        if !changes.is_empty() {
            let actions: Vec<ActionPerformed> = changes
                .iter()
                .map(|change| {
                    ActionPerformed::new(
                        actor,
                        "inventory.residue_setting.update",
                        "product",
                        change.setting.grain_product_id(),
                    )
                    .before(json!({
                        "product_id": change.setting.grain_product_id(),
                        "residue_product_id": change.expected_residue_product_id,
                    }))
                    .after(json!({
                        "product_id": change.setting.grain_product_id(),
                        "residue_product_id": change.setting.residue_product_id(),
                    }))
                })
                .collect();
            self.residue_setting_repository
                .save(company_id, &changes, &actions)
                .await?;
        }

        let settings = self.residue_setting_repository.list(company_id).await?;
        Ok(UpdateResidueSettingsResponse {
            data: views(self.product_repository.as_ref(), company_id, &settings).await?,
        })
    }

    async fn configure(
        &self,
        company_id: Uuid,
        item: &ResidueSettingItem,
    ) -> Result<ResidueSetting, UseCaseError> {
        let grain = self
            .product_repository
            .find_by_id(company_id, item.grain_product_id)
            .await?
            .ok_or(UseCaseError::NotFound("product"))?;
        let residue = match item.residue_product_id {
            Some(id) => Some(
                self.product_repository
                    .find_by_id(company_id, id)
                    .await?
                    .ok_or(UseCaseError::NotFound("product"))?,
            ),
            None => None,
        };
        Ok(ResidueSetting::configure(&grain, residue.as_ref())?)
    }
}

fn check_items(items: &[ResidueSettingItem]) -> Result<(), UseCaseError> {
    if items.is_empty() || items.len() > MAX_ITEMS {
        return Err(DomainError::Invalid {
            field: "items",
            message: format!("Envie de 1 a {MAX_ITEMS} grãos por vez."),
        }
        .into());
    }
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        if !seen.insert(item.grain_product_id) {
            return Err(UseCaseError::from(DomainError::Invalid {
                field: "grain_product_id",
                message: "Este grão aparece mais de uma vez.".to_string(),
            })
            .at_index(index));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::repositories::fakes::residue_setting_repository::FakeResidueSettingRepository;
    use crate::application::usecases::fixtures::{diesel, integration, member, owner, soybean};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
    use crate::enterprise::value_objects::product::sub_items::FeedType;

    struct World {
        company_id: Uuid,
        grain: Product,
        residue: Product,
        settings: Arc<FakeResidueSettingRepository>,
        usecase: UpdateResidueSettingsUseCase,
    }

    fn meal(company_id: Uuid) -> Product {
        Product::new(
            company_id,
            "Resíduo de Soja",
            ProductCategory::AnimalFeed(FeedType::SoybeanMeal),
            MeasurementUnit::Kilogram,
        )
        .unwrap()
    }

    fn world_with(
        configure: impl FnOnce(FakeResidueSettingRepository) -> FakeResidueSettingRepository,
    ) -> World {
        let company_id = Uuid::now_v7();
        let grain = soybean(company_id);
        let residue = meal(company_id);
        let settings = Arc::new(configure(FakeResidueSettingRepository::default().with(
            company_id,
            grain.id(),
            None,
        )));
        let usecase = UpdateResidueSettingsUseCase::new(
            settings.clone(),
            Arc::new(FakeProductRepository::with(vec![
                grain.clone(),
                residue.clone(),
            ])),
        );
        World {
            company_id,
            grain,
            residue,
            settings,
            usecase,
        }
    }

    fn world() -> World {
        world_with(|settings| settings)
    }

    fn item(grain: Uuid, residue: Option<Uuid>, expected: Option<Uuid>) -> ResidueSettingItem {
        ResidueSettingItem {
            grain_product_id: grain,
            residue_product_id: residue,
            expected_residue_product_id: expected,
        }
    }

    async fn update(
        world: &World,
        actor: &Actor,
        items: Vec<ResidueSettingItem>,
    ) -> Result<UpdateResidueSettingsResponse, UseCaseError> {
        world
            .usecase
            .handle(actor, UpdateResidueSettingsRequest { items })
            .await
    }

    #[tokio::test]
    async fn sets_the_residue_product_of_a_grain_and_audits_it() {
        let world = world();

        let data = update(
            &world,
            &member(world.company_id, &["product:update"]),
            vec![item(world.grain.id(), Some(world.residue.id()), None)],
        )
        .await
        .unwrap()
        .data;

        assert_eq!(data[0].residue.as_ref(), Some(&world.residue));
        assert_eq!(
            world
                .settings
                .residue_of(world.company_id, world.grain.id()),
            Some(world.residue.id())
        );
        let actions = world.settings.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "inventory.residue_setting.update");
        assert_eq!(actions[0].entity_id, world.grain.id());
        assert_eq!(
            actions[0].after.as_ref().unwrap()["residue_product_id"],
            json!(world.residue.id())
        );
    }

    #[tokio::test]
    async fn clears_the_residue_product_of_a_grain() {
        let world = world();
        update(
            &world,
            &owner(world.company_id),
            vec![item(world.grain.id(), Some(world.residue.id()), None)],
        )
        .await
        .unwrap();

        update(
            &world,
            &owner(world.company_id),
            vec![item(world.grain.id(), None, Some(world.residue.id()))],
        )
        .await
        .unwrap();

        assert_eq!(
            world
                .settings
                .residue_of(world.company_id, world.grain.id()),
            None
        );
        assert_eq!(world.settings.actions().len(), 2);
    }

    #[tokio::test]
    async fn the_same_value_again_writes_nothing() {
        let world = world();

        update(
            &world,
            &owner(world.company_id),
            vec![item(world.grain.id(), None, None)],
        )
        .await
        .unwrap();

        assert!(world.settings.actions().is_empty());
    }

    #[tokio::test]
    async fn a_stale_expected_residue_product_is_a_conflict() {
        let world = world();

        assert!(matches!(
            update(
                &world,
                &owner(world.company_id),
                vec![item(
                    world.grain.id(),
                    Some(world.residue.id()),
                    Some(Uuid::now_v7())
                )],
            )
            .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(world.settings.actions().is_empty());
    }

    #[tokio::test]
    async fn a_change_committed_meanwhile_is_a_conflict() {
        let world = world_with(|settings| settings.changed_meanwhile());

        assert!(matches!(
            update(
                &world,
                &owner(world.company_id),
                vec![item(world.grain.id(), Some(world.residue.id()), None)],
            )
            .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(world.settings.actions().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_residue_product_not_in_kilograms_and_writes_nothing() {
        let world = world();
        let fuel = diesel(world.company_id);
        let world = World {
            usecase: UpdateResidueSettingsUseCase::new(
                world.settings.clone(),
                Arc::new(FakeProductRepository::with(vec![
                    world.grain.clone(),
                    fuel.clone(),
                ])),
            ),
            ..world
        };

        let result = update(
            &world,
            &owner(world.company_id),
            vec![item(world.grain.id(), Some(fuel.id()), None)],
        )
        .await;

        let Err(UseCaseError::AtIndex { index, error }) = result else {
            panic!("expected a refusal at an index");
        };
        assert_eq!(index, 0);
        assert!(matches!(
            *error,
            UseCaseError::Domain(DomainError::Rule {
                code: "product_not_in_kilograms",
                ..
            })
        ));
        assert!(world.settings.actions().is_empty());
    }

    #[tokio::test]
    async fn an_unknown_or_foreign_product_is_not_found_and_nothing_is_created() {
        let world = world();
        let foreign = meal(Uuid::now_v7());

        for residue in [Uuid::now_v7(), foreign.id()] {
            let result = update(
                &world,
                &owner(world.company_id),
                vec![item(world.grain.id(), Some(residue), None)],
            )
            .await;

            let Err(UseCaseError::AtIndex { error, .. }) = result else {
                panic!("expected a refusal at an index");
            };
            assert!(matches!(*error, UseCaseError::NotFound("product")));
        }
        assert!(world.settings.actions().is_empty());
    }

    #[tokio::test]
    async fn refuses_a_grain_of_another_company() {
        let world = world();

        let result = update(
            &world,
            &owner(Uuid::now_v7()),
            vec![item(world.grain.id(), Some(world.residue.id()), None)],
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::AtIndex { error, .. }) if matches!(*error, UseCaseError::NotFound("product"))
        ));
    }

    #[tokio::test]
    async fn refuses_a_chain_of_residue_products() {
        let world = world();
        let other = soybean(world.company_id);
        let settings = Arc::new(
            FakeResidueSettingRepository::default()
                .with(world.company_id, world.grain.id(), Some(other.id()))
                .with(world.company_id, other.id(), None),
        );
        let usecase = UpdateResidueSettingsUseCase::new(
            settings.clone(),
            Arc::new(FakeProductRepository::with(vec![
                world.grain.clone(),
                world.residue.clone(),
                other.clone(),
            ])),
        );

        let result = usecase
            .handle(
                &owner(world.company_id),
                UpdateResidueSettingsRequest {
                    items: vec![item(other.id(), Some(world.residue.id()), None)],
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
        assert!(settings.actions().is_empty());
    }

    #[tokio::test]
    async fn refuses_an_empty_list_more_than_one_hundred_and_a_repeated_grain() {
        let world = world();
        let actor = owner(world.company_id);
        let one = item(world.grain.id(), None, None);

        assert!(matches!(
            update(&world, &actor, Vec::new()).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "items",
                ..
            }))
        ));
        assert!(matches!(
            update(&world, &actor, vec![one; MAX_ITEMS + 1]).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "items",
                ..
            }))
        ));
        assert!(matches!(
            update(&world, &actor, vec![one, one]).await,
            Err(UseCaseError::AtIndex { index: 1, .. })
        ));
    }

    #[tokio::test]
    async fn requires_product_update() {
        let world = world();

        for actor in [
            member(world.company_id, &["product:read"]),
            integration(world.company_id, &["product:read"]),
        ] {
            assert!(matches!(
                update(
                    &world,
                    &actor,
                    vec![item(world.grain.id(), Some(world.residue.id()), None)]
                )
                .await,
                Err(UseCaseError::Forbidden("product:update"))
            ));
        }
        assert!(world.settings.actions().is_empty());
    }
}
