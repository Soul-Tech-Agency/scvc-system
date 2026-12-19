use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::{ResidueSettingView, views};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::repositories::traits::residue_setting_repository::ResidueSettingRepository;

pub struct GetResidueSettingsRequest;

pub struct GetResidueSettingsResponse {
    pub data: Vec<ResidueSettingView>,
}

pub struct GetResidueSettingsUseCase {
    residue_setting_repository: Arc<dyn ResidueSettingRepository>,
    product_repository: Arc<dyn ProductRepository>,
}

impl GetResidueSettingsUseCase {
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
        _request: GetResidueSettingsRequest,
    ) -> Result<GetResidueSettingsResponse, UseCaseError> {
        actor.require("product:read")?;

        let settings = self
            .residue_setting_repository
            .list(actor.company_id())
            .await?;
        Ok(GetResidueSettingsResponse {
            data: views(
                self.product_repository.as_ref(),
                actor.company_id(),
                &settings,
            )
            .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::repositories::fakes::residue_setting_repository::FakeResidueSettingRepository;
    use crate::application::usecases::fixtures::{member, owner, soybean, urea};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

    #[tokio::test]
    async fn lists_each_grain_with_its_residue_product_by_name() {
        let company_id = Uuid::now_v7();
        let soy = soybean(company_id);
        let corn = Product::new(
            company_id,
            "Milho",
            ProductCategory::Grain(Crop::Corn),
            MeasurementUnit::Kilogram,
        )
        .unwrap();
        let residue = urea(company_id);
        let settings = FakeResidueSettingRepository::default()
            .with(company_id, soy.id(), Some(residue.id()))
            .with(company_id, corn.id(), None)
            .with(Uuid::now_v7(), Uuid::now_v7(), None);
        let products =
            FakeProductRepository::with(vec![soy.clone(), corn.clone(), residue.clone()]);

        let data = GetResidueSettingsUseCase::new(Arc::new(settings), Arc::new(products))
            .handle(&owner(company_id), GetResidueSettingsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(data.len(), 2);
        assert_eq!(data[0].grain, corn);
        assert_eq!(data[0].residue, None);
        assert_eq!(data[1].grain, soy);
        assert_eq!(data[1].residue, Some(residue));
    }

    #[tokio::test]
    async fn requires_product_read() {
        assert!(matches!(
            GetResidueSettingsUseCase::new(
                Arc::new(FakeResidueSettingRepository::default()),
                Arc::new(FakeProductRepository::default())
            )
            .handle(
                &member(Uuid::now_v7(), &["product:update"]),
                GetResidueSettingsRequest
            )
            .await,
            Err(UseCaseError::Forbidden("product:read"))
        ));
    }
}
