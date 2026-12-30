use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ApplicationDeps, ApplicationDetails};

pub struct GetApplicationRequest {
    pub id: Uuid,
}

pub struct GetApplicationResponse {
    pub data: ApplicationDetails,
}

pub struct GetApplicationUseCase {
    deps: ApplicationDeps,
}

impl GetApplicationUseCase {
    pub fn new(deps: ApplicationDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetApplicationRequest,
    ) -> Result<GetApplicationResponse, UseCaseError> {
        actor.require("field_application:read")?;

        let application = self
            .deps
            .applications
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("application"))?;

        Ok(GetApplicationResponse {
            data: self.deps.one(actor.company_id(), application).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
    use crate::application::repositories::traits::application_repository::ApplicationRepository;
    use crate::application::usecases::application::application_action;
    use crate::application::usecases::application::cancel::{
        CancelApplicationRequest, CancelApplicationUseCase,
    };
    use crate::application::usecases::application::resend::{
        ResendApplicationRequest, ResendApplicationUseCase,
    };
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::application::{Application, NewApplication, NewItem};
    use crate::enterprise::value_objects::area_unit::AreaUnit;
    use crate::enterprise::value_objects::stock_status::StockStatus;

    #[tokio::test]
    async fn another_companys_application_is_not_found_and_stays_as_it_was() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let mut application = Application::new(NewApplication {
            planting: &planting,
            field: &field,
            today: "2025-11-20".parse().unwrap(),
            started_on: "2025-11-10".parse().unwrap(),
            ended_on: None,
            applied_area_m2: None,
            area_per_pump_m2: None,
            operation: None,
            machine: None,
            notes: None,
            items: &[NewItem {
                product_id: Uuid::now_v7(),
                dose_per_area: 1,
                dose_area_unit: AreaUnit::Hectare,
                quantity: 1,
            }],
        })
        .unwrap();
        assert!(application.rejected("insufficient_stock", None));
        let action = application_action(&world.owner(), "register", None, &application);
        world
            .store
            .register(&application, &action, &[], None)
            .await
            .unwrap();
        let deps = ApplicationDeps {
            properties: world.store.clone(),
            fields: world.store.clone(),
            plantings: world.store.clone(),
            machines: world.store.clone(),
            applications: world.store.clone(),
            harvests: world.harvests.clone(),
            products: Arc::new(FakeProductCatalog::default()),
            stock: Arc::new(FakeStockDirectory::default()),
        };
        let stranger = world.stranger();
        let id = application.id();

        let got = GetApplicationUseCase::new(deps.clone())
            .handle(&stranger, GetApplicationRequest { id })
            .await;
        let resent = ResendApplicationUseCase::new(deps.clone())
            .handle(&stranger, ResendApplicationRequest { id })
            .await;
        let canceled = CancelApplicationUseCase::new(deps)
            .handle(&stranger, CancelApplicationRequest { id })
            .await;

        assert!(matches!(got, Err(UseCaseError::NotFound(_))));
        assert!(matches!(resent, Err(UseCaseError::NotFound(_))));
        assert!(matches!(canceled, Err(UseCaseError::NotFound(_))));
        let stored = world.store.application(id).unwrap();
        assert_eq!(stored.stock_status(), StockStatus::Rejected);
        assert!(world.store.events().is_empty());
    }
}
