use std::sync::Arc;

use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PlantingExpense};
use crate::application::usecases::application::{ApplicationDeps, ApplicationDetails};
use crate::application::usecases::{Lookups, PlantingDetails, planting_details};
use crate::enterprise::value_objects::area_unit::AreaUnit;

pub struct PlantingCostsRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostPerArea {
    pub hectare: Option<i64>,
    pub alqueire_paulista: Option<i64>,
    pub alqueire_mineiro: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingCosts {
    pub planting: PlantingDetails,
    pub applications: Vec<ApplicationDetails>,
    pub expenses: Vec<PlantingExpense>,
    pub applications_total: i64,
    pub expenses_total: i64,
    pub total: i64,
    pub cost_per_area: CostPerArea,
}

pub struct PlantingCostsResponse {
    pub data: PlantingCosts,
}

pub struct PlantingCostsUseCase {
    deps: ApplicationDeps,
    finance: Arc<dyn FinanceDirectory>,
}

fn per_area(total: i64, unit: AreaUnit, planted_area_m2: i64) -> Option<i64> {
    if planted_area_m2 == 0 {
        return None;
    }
    let value = (i128::from(total) * i128::from(unit.square_meters()) * 2
        + i128::from(planted_area_m2))
        / (i128::from(planted_area_m2) * 2);
    i64::try_from(value).ok()
}

fn checked(total: Option<i64>) -> Result<i64, DomainError> {
    total.ok_or_else(|| DomainError::Rule {
        code: "planting_cost_overflow",
        message: "O custo do plantio passa do limite suportado.".to_string(),
    })
}

impl PlantingCostsUseCase {
    pub fn new(deps: ApplicationDeps, finance: Arc<dyn FinanceDirectory>) -> Self {
        Self { deps, finance }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PlantingCostsRequest,
    ) -> Result<PlantingCostsResponse, UseCaseError> {
        actor.require("field_cost:read")?;
        let company_id = actor.company_id();

        let planting = self
            .deps
            .plantings
            .find(company_id, request.id)
            .await?
            .filter(|planting| !planting.is_removed())
            .ok_or(UseCaseError::NotFound("planting"))?;
        let planted_area_m2 = planting.planted_area_m2();
        let applications = self
            .deps
            .applications
            .posted(company_id, planting.id())
            .await?;
        let applications = self.deps.details(company_id, applications).await?;
        let mut expenses = self
            .finance
            .planting_expenses(company_id, &[planting.id()])
            .await?;
        expenses.sort_by_key(|expense| (expense.date, expense.id));
        let planting = planting_details(
            Lookups {
                properties: self.deps.properties.as_ref(),
                fields: self.deps.fields.as_ref(),
                harvests: self.deps.harvests.as_ref(),
            },
            company_id,
            vec![planting],
        )
        .await?
        .remove(0);

        let applications_total = applications.iter().try_fold(0_i64, |total, details| {
            checked(total.checked_add(details.application.cost()?))
        })?;
        let expenses_total = checked(
            expenses
                .iter()
                .try_fold(0_i64, |total, expense| total.checked_add(expense.amount)),
        )?;
        let total = checked(applications_total.checked_add(expenses_total))?;

        Ok(PlantingCostsResponse {
            data: PlantingCosts {
                planting,
                applications,
                expenses,
                applications_total,
                expenses_total,
                total,
                cost_per_area: CostPerArea {
                    hectare: per_area(total, AreaUnit::Hectare, planted_area_m2),
                    alqueire_paulista: per_area(total, AreaUnit::AlqueirePaulista, planted_area_m2),
                    alqueire_mineiro: per_area(total, AreaUnit::AlqueireMineiro, planted_area_m2),
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
    use crate::application::repositories::traits::application_repository::ApplicationRepository;
    use crate::application::usecases::fixtures::{World, inbox};
    use crate::enterprise::entities::application::{
        Application, NewApplication, NewItem, PostedItem,
    };
    use crate::enterprise::entities::field::Field;
    use crate::enterprise::entities::planting::Planting;

    const ALQUEIRE: i64 = 24_200;

    fn usecase(world: &World) -> PlantingCostsUseCase {
        PlantingCostsUseCase::new(
            ApplicationDeps {
                properties: world.store.clone(),
                fields: world.store.clone(),
                plantings: world.store.clone(),
                applications: world.store.clone(),
                harvests: world.harvests.clone(),
                products: Arc::new(FakeProductCatalog::default()),
                stock: Arc::new(FakeStockDirectory::default()),
            },
            world.finance.clone(),
        )
    }

    async fn stored(world: &World, application: &Application) -> Application {
        let action = ActionPerformed::new(
            &world.owner(),
            "farming.application.test",
            "application",
            application.id(),
        );
        world
            .store
            .apply(application, &action, &inbox("farming.test"))
            .await
            .unwrap();
        world.store.application(application.id()).unwrap()
    }

    async fn application(
        world: &World,
        field: &Field,
        planting: &Planting,
        started_on: &str,
        cost: i64,
    ) -> Application {
        let product_id = Uuid::now_v7();
        let application = Application::new(NewApplication {
            planting,
            field,
            today: "2025-12-31".parse().unwrap(),
            started_on: started_on.parse().unwrap(),
            ended_on: None,
            applied_area_m2: None,
            area_per_pump_m2: None,
            operation: None,
            notes: None,
            items: &[NewItem {
                product_id,
                dose_per_area: 100,
                dose_area_unit: AreaUnit::AlqueirePaulista,
                quantity: 10_000,
            }],
        })
        .unwrap();
        let action = ActionPerformed::new(
            &world.owner(),
            "farming.application.register",
            "application",
            application.id(),
        );
        world
            .store
            .register(&application, &action, &[])
            .await
            .unwrap();
        let mut posted = application;
        assert!(posted.posted(&[PostedItem {
            product_id,
            movement_id: Uuid::now_v7(),
            cost,
        }]));
        stored(world, &posted).await
    }

    #[tokio::test]
    async fn sums_the_posted_applications_newest_first_and_the_expenses_per_area() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 100 * ALQUEIRE);
        let soybean = world.soybean();
        let planting = world.planting(&field, &soybean);
        let older = application(&world, &field, &planting, "2025-11-10", 3_340_000).await;
        let newer = application(&world, &field, &planting, "2025-11-20", 50_000_000).await;
        let mut canceled = application(&world, &field, &planting, "2025-11-15", 999_999).await;
        canceled.cancel().unwrap();
        let mut canceled = stored(&world, &canceled).await;
        assert!(canceled.reversed());
        stored(&world, &canceled).await;
        let elsewhere = world.planting(&world.field(None, "Talhão B", ALQUEIRE), &soybean);
        application(&world, &field, &elsewhere, "2025-11-12", 777_777).await;
        world
            .finance
            .add(world.company_id, planting.id(), 12_000_000);
        world.finance.add(Uuid::now_v7(), planting.id(), 555_555);

        let costs = usecase(&world)
            .handle(
                &world.member(&["field_cost:read"]),
                PlantingCostsRequest { id: planting.id() },
            )
            .await
            .unwrap()
            .data;

        let ids: Vec<Uuid> = costs
            .applications
            .iter()
            .map(|details| details.application.id())
            .collect();
        assert_eq!(ids, [newer.id(), older.id()]);
        assert_eq!(costs.applications_total, 53_340_000);
        assert_eq!(costs.expenses.len(), 1);
        assert_eq!(costs.expenses_total, 12_000_000);
        assert_eq!(costs.total, 65_340_000);
        assert_eq!(
            costs.cost_per_area,
            CostPerArea {
                hectare: Some(270_000),
                alqueire_paulista: Some(653_400),
                alqueire_mineiro: Some(1_306_800),
            }
        );
        assert_eq!(costs.planting.planting.id(), planting.id());
    }

    #[tokio::test]
    async fn a_total_that_does_not_fit_is_refused() {
        async fn overflow(world: &World, planting: &Planting) {
            let result = usecase(world)
                .handle(
                    &world.member(&["field_cost:read"]),
                    PlantingCostsRequest { id: planting.id() },
                )
                .await;
            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "planting_cost_overflow",
                    ..
                }))
            ));
        }

        let world = World::new();
        let field = world.field(None, "Talhão A", 100 * ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        application(&world, &field, &planting, "2025-11-10", i64::MAX).await;
        application(&world, &field, &planting, "2025-11-20", i64::MAX).await;
        overflow(&world, &planting).await;

        let world = World::new();
        let field = world.field(None, "Talhão A", 100 * ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        world.finance.add(world.company_id, planting.id(), i64::MAX);
        world.finance.add(world.company_id, planting.id(), i64::MAX);
        overflow(&world, &planting).await;
    }

    #[tokio::test]
    async fn needs_field_cost_read_and_another_companys_planting_is_not_found() {
        let world = World::new();
        let field = world.field(None, "Talhão A", ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        let request = || PlantingCostsRequest { id: planting.id() };

        let forbidden = usecase(&world)
            .handle(&world.member(&["field_application:read"]), request())
            .await;
        let stranger = usecase(&world).handle(&world.stranger(), request()).await;

        assert!(matches!(forbidden, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(stranger, Err(UseCaseError::NotFound(_))));
        assert!(
            usecase(&world)
                .handle(&world.owner(), request())
                .await
                .is_ok()
        );
    }
}
