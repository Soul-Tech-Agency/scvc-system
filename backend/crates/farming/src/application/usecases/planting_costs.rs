use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{FinanceDirectory, PlantingExpense};
use crate::application::repositories::traits::harvest_record_repository::HarvestRecordRepository;
use crate::application::usecases::application::{ApplicationDeps, ApplicationDetails};
use crate::application::usecases::figures::{Figures, checked};
use crate::application::usecases::{
    Lookups, PlantingDetails, planting_details, readable_expenses, sees_payroll,
};

pub struct PlantingCostsRequest {
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingCosts {
    pub planting: PlantingDetails,
    pub applications: Vec<ApplicationDetails>,
    pub expenses: Vec<PlantingExpense>,
    pub applications_total: i64,
    pub expenses_total: i64,
    pub interest_total: i64,
    pub payroll_hidden: bool,
    pub figures: Figures,
}

pub struct PlantingCostsResponse {
    pub data: PlantingCosts,
}

pub struct PlantingCostsUseCase {
    deps: ApplicationDeps,
    finance: Arc<dyn FinanceDirectory>,
    harvest_records: Arc<dyn HarvestRecordRepository>,
}

impl PlantingCostsUseCase {
    pub fn new(
        deps: ApplicationDeps,
        finance: Arc<dyn FinanceDirectory>,
        harvest_records: Arc<dyn HarvestRecordRepository>,
    ) -> Self {
        Self {
            deps,
            finance,
            harvest_records,
        }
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
            .posted(company_id, &[planting.id()])
            .await?;
        let applications = self.deps.details(company_id, applications).await?;
        let mut expenses = readable_expenses(
            actor,
            self.finance
                .planting_expenses(company_id, &[planting.id()])
                .await?,
        );
        expenses.sort_by_key(|expense| (expense.date, expense.id));
        let harvested = self
            .harvest_records
            .totals(company_id, &[planting.id()])
            .await?
            .remove(&planting.id())
            .unwrap_or_default();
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
        let interest_total = checked(
            expenses
                .iter()
                .try_fold(0_i64, |total, expense| total.checked_add(expense.interest)),
        )?;
        let total = checked(applications_total.checked_add(expenses_total))?;

        Ok(PlantingCostsResponse {
            data: PlantingCosts {
                planting,
                applications,
                expenses,
                applications_total,
                expenses_total,
                interest_total,
                payroll_hidden: !sees_payroll(actor),
                figures: Figures::new(planted_area_m2, total, harvested)?,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
    use crate::application::repositories::traits::application_repository::ApplicationRepository;
    use crate::application::usecases::figures::PerArea;
    use crate::application::usecases::fixtures::{World, inbox};
    use crate::enterprise::entities::application::{
        Application, NewApplication, NewItem, PostedItem,
    };
    use crate::enterprise::entities::field::Field;
    use crate::enterprise::entities::planting::Planting;
    use crate::enterprise::value_objects::area_unit::AreaUnit;

    const ALQUEIRE: i64 = 24_200;

    fn usecase(world: &World) -> PlantingCostsUseCase {
        PlantingCostsUseCase::new(
            ApplicationDeps {
                properties: world.store.clone(),
                fields: world.store.clone(),
                plantings: world.store.clone(),
                machines: world.store.clone(),
                applications: world.store.clone(),
                harvests: world.harvests.clone(),
                products: Arc::new(FakeProductCatalog::default()),
                stock: Arc::new(FakeStockDirectory::default()),
            },
            world.finance.clone(),
            world.store.clone(),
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
            machine: None,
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
        ApplicationRepository::register(world.store.as_ref(), &application, &action, &[], None)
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
        for _ in 0..10 {
            world.harvest_record(&planting, 90_000_000, 87_120_000);
        }
        let mut removed = world.harvest_record(&planting, 9_000_000, 9_000_000);
        removed.remove(chrono::Utc::now());
        world.store.replace_harvest_record(&removed);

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
        assert_eq!(costs.figures.total, 65_340_000);
        assert_eq!(
            costs.figures.cost_per_area,
            PerArea {
                hectare: Some(270_000),
                alqueire_paulista: Some(653_400),
                alqueire_mineiro: Some(1_306_800),
            }
        );
        assert_eq!(costs.planting.planting.id(), planting.id());
        assert_eq!(costs.figures.final_grams, 871_200_000);
        assert_eq!(costs.figures.net_grams, 900_000_000);
        assert_eq!(costs.figures.sacks, Some(1_452_000));
        assert_eq!(
            costs.figures.sacks_per_area,
            PerArea {
                hectare: Some(6_000),
                alqueire_paulista: Some(14_520),
                alqueire_mineiro: Some(29_040),
            }
        );
        assert_eq!(costs.figures.cost_per_sack, Some(4_500));
    }

    #[tokio::test]
    async fn payroll_is_out_of_the_expenses_and_the_totals_of_who_cannot_read_it() {
        let world = World::new();
        let field = world.field(None, "Talhão A", ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        world.finance.add(world.company_id, planting.id(), 1_000);
        world
            .finance
            .add_payroll(world.company_id, planting.id(), 90_000, 400);

        let reader = world.member(&["field_cost:read", "payroll:read"]);
        let through_the_assistant =
            |actor: &Actor| actor.clone().with_assistant_connection(Uuid::now_v7());

        for (actor, total, interest, listed, hidden) in [
            (world.member(&["field_cost:read"]), 1_000, 0, 1, true),
            (through_the_assistant(&reader), 1_000, 0, 1, true),
            (through_the_assistant(&world.owner()), 1_000, 0, 1, true),
            (reader, 91_000, 400, 2, false),
            (world.owner(), 91_000, 400, 2, false),
        ] {
            let costs = usecase(&world)
                .handle(&actor, PlantingCostsRequest { id: planting.id() })
                .await
                .unwrap()
                .data;

            assert_eq!(costs.expenses.len(), listed);
            assert_eq!(costs.expenses_total, total);
            assert_eq!(costs.interest_total, interest);
            assert_eq!(costs.figures.total, total);
            assert_eq!(costs.payroll_hidden, hidden);
        }
    }

    #[tokio::test]
    async fn interest_is_summed_apart_and_never_enters_the_cost() {
        let world = World::new();
        let field = world.field(None, "Talhão A", ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        world.harvest_record(&planting, 6_000_000, 6_000_000);
        world
            .finance
            .add_with_interest(world.company_id, planting.id(), 950_000, 12_000);
        world
            .finance
            .add_with_interest(world.company_id, planting.id(), 50_000, 3_000);
        world
            .finance
            .add_with_interest(Uuid::now_v7(), planting.id(), 70_000, 9_000);

        let costs = usecase(&world)
            .handle(
                &world.member(&["field_cost:read"]),
                PlantingCostsRequest { id: planting.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(costs.expenses_total, 1_000_000);
        assert_eq!(costs.interest_total, 15_000);
        assert_eq!(costs.figures.total, 1_000_000);
        assert_eq!(costs.figures.cost_per_sack, Some(10_000));
        assert_eq!(
            costs.figures.cost_per_area.alqueire_paulista,
            Some(1_000_000)
        );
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

        let world = World::new();
        let field = world.field(None, "Talhão A", 100 * ALQUEIRE);
        let planting = world.planting(&field, &world.soybean());
        for _ in 0..2 {
            world
                .finance
                .add_with_interest(world.company_id, planting.id(), 1, i64::MAX);
        }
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
