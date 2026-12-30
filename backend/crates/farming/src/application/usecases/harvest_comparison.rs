use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::CatalogHarvest;
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::repositories::traits::harvest_record_repository::HarvestTotals;
use crate::application::repositories::traits::planting_repository::PlantingFilter;
use crate::application::usecases::figures::{Figures, checked, overflow};
use crate::application::usecases::planting::PlantingDeps;
use crate::application::usecases::{
    Lookups, PlantingDetails, planting_details, readable_expenses, sees_payroll,
};

pub struct HarvestComparisonRequest {
    pub harvest_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparisonRow {
    pub planting: PlantingDetails,
    pub figures: Figures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarvestComparison {
    pub harvest: CatalogHarvest,
    pub rows: Vec<ComparisonRow>,
    pub totals: Figures,
    pub applications_total: i64,
    pub interest_total: i64,
    pub used_outside_fields: i64,
    pub general_expenses: i64,
    pub payroll_hidden: bool,
}

pub struct HarvestComparisonResponse {
    pub data: HarvestComparison,
}

pub struct HarvestComparisonUseCase {
    deps: PlantingDeps,
    stock: Arc<dyn StockDirectory>,
}

fn add(
    totals: &mut HashMap<Uuid, i64>,
    planting_id: Uuid,
    amount: i64,
) -> Result<(), UseCaseError> {
    let total = totals.entry(planting_id).or_default();
    *total = checked(total.checked_add(amount))?;
    Ok(())
}

impl HarvestComparisonUseCase {
    pub fn new(deps: PlantingDeps, stock: Arc<dyn StockDirectory>) -> Self {
        Self { deps, stock }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: HarvestComparisonRequest,
    ) -> Result<HarvestComparisonResponse, UseCaseError> {
        actor.require("field_cost:read")?;
        let company_id = actor.company_id();

        let harvest = self
            .deps
            .harvests
            .find(company_id, &[request.harvest_id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("harvest"))?;
        let plantings = self
            .deps
            .plantings
            .list(
                company_id,
                &PlantingFilter {
                    harvest_id: Some(harvest.id),
                    ..PlantingFilter::default()
                },
            )
            .await?;
        let ids: Vec<Uuid> = plantings.iter().map(|planting| planting.id()).collect();

        let mut costs: HashMap<Uuid, i64> = HashMap::new();
        let mut applications_total = 0_i64;
        for application in self.deps.applications.posted(company_id, &ids).await? {
            let cost = application.cost()?;
            applications_total = checked(applications_total.checked_add(cost))?;
            add(&mut costs, application.planting_id(), cost)?;
        }
        let expenses = readable_expenses(
            actor,
            self.deps
                .finance
                .planting_expenses(company_id, &ids)
                .await?,
        );
        let mut interest_total = 0_i64;
        for expense in expenses {
            interest_total = checked(interest_total.checked_add(expense.interest))?;
            add(&mut costs, expense.planting_id, expense.amount)?;
        }
        let used_outside_fields = self
            .stock
            .used_outside_fields(company_id, harvest.id)
            .await?;
        let general_expenses = self
            .deps
            .finance
            .general_expenses(company_id, harvest.starts_on, harvest.ends_on)
            .await?;
        let harvested = self.deps.harvest_records.totals(company_id, &ids).await?;

        let mut details = planting_details(
            Lookups {
                properties: self.deps.properties.as_ref(),
                fields: self.deps.fields.as_ref(),
                harvests: self.deps.harvests.as_ref(),
            },
            company_id,
            plantings,
        )
        .await?;
        details.sort_by(|a, b| {
            let key = |details: &PlantingDetails| {
                (
                    details.property_name.clone(),
                    details.field_name.clone(),
                    details.planting.id(),
                )
            };
            key(a).cmp(&key(b))
        });

        let mut area = 0_i64;
        let mut total = 0_i64;
        let mut harvested_cost = 0_i64;
        let mut all = HarvestTotals::default();
        let mut rows = Vec::with_capacity(details.len());
        for planting in details {
            let id = planting.planting.id();
            let planted_area_m2 = planting.planting.planted_area_m2();
            let cost = costs.get(&id).copied().unwrap_or_default();
            let yielded = harvested.get(&id).copied().unwrap_or_default();
            area = checked(area.checked_add(planted_area_m2))?;
            total = checked(total.checked_add(cost))?;
            if yielded.final_grams > 0 {
                harvested_cost = checked(harvested_cost.checked_add(cost))?;
            }
            all.net_grams = all
                .net_grams
                .checked_add(yielded.net_grams)
                .ok_or_else(overflow)?;
            all.final_grams = all
                .final_grams
                .checked_add(yielded.final_grams)
                .ok_or_else(overflow)?;
            rows.push(ComparisonRow {
                figures: Figures::new(planted_area_m2, cost, yielded)?,
                planting,
            });
        }

        let mut totals = Figures::new(area, total, all)?;
        totals.cost_per_sack = Figures::new(area, harvested_cost, all)?.cost_per_sack;

        Ok(HarvestComparisonResponse {
            data: HarvestComparison {
                harvest,
                rows,
                totals,
                applications_total,
                interest_total,
                used_outside_fields,
                general_expenses,
                payroll_hidden: !sees_payroll(actor),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::application_repository::ApplicationRepository;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::application::{
        Application, NewApplication, NewItem, PostedItem,
    };
    use crate::enterprise::entities::field::Field;
    use crate::enterprise::entities::planting::Planting;
    use crate::enterprise::value_objects::area_unit::AreaUnit;

    const ALQUEIRE: i64 = 24_200;

    async fn posted(world: &World, field: &Field, planting: &Planting, cost: i64) {
        let product_id = Uuid::now_v7();
        let mut application = Application::new(NewApplication {
            planting,
            field,
            today: "2025-12-31".parse().unwrap(),
            started_on: "2025-11-10".parse().unwrap(),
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
        assert!(application.posted(&[PostedItem {
            product_id,
            movement_id: Uuid::now_v7(),
            cost,
        }]));
        world
            .store
            .apply(
                &application,
                &action,
                &crate::application::usecases::fixtures::inbox("farming.test"),
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn compares_every_plantio_of_the_safra_by_propriedade_and_talhao_with_the_totals() {
        let world = World::new();
        let parauna = world.property("Paraúna");
        let a = world.field(Some(&parauna), "Talhão A", 100 * ALQUEIRE);
        let b = world.field(Some(&parauna), "Talhão B", 50 * ALQUEIRE);
        let loose = world.field(None, "Talhão Solto", 10 * ALQUEIRE);
        let soybean = world.soybean();
        let talhao_a = world.planting(&a, &soybean);
        let talhao_b = world.planting(&b, &soybean);
        let solto = world.planting(&loose, &soybean);
        world.planting(&a, &world.corn_second());
        posted(&world, &a, &talhao_a, 53_340_000).await;
        world
            .finance
            .add(world.company_id, talhao_a.id(), 12_000_000);
        world
            .finance
            .add(world.company_id, talhao_b.id(), 1_000_000);
        for _ in 0..10 {
            world.harvest_record(&talhao_a, 90_000_000, 87_120_000);
        }

        let comparison = HarvestComparisonUseCase::new(world.planting_deps(), world.stock.clone())
            .handle(
                &world.member(&["field_cost:read"]),
                HarvestComparisonRequest {
                    harvest_id: soybean.id,
                },
            )
            .await
            .unwrap()
            .data;

        let order: Vec<Uuid> = comparison
            .rows
            .iter()
            .map(|row| row.planting.planting.id())
            .collect();
        assert_eq!(order, [solto.id(), talhao_a.id(), talhao_b.id()]);
        let a_row = &comparison.rows[1].figures;
        assert_eq!(a_row.total, 65_340_000);
        assert_eq!(a_row.cost_per_area.hectare, Some(270_000));
        assert_eq!(a_row.cost_per_area.alqueire_paulista, Some(653_400));
        assert_eq!(a_row.cost_per_area.alqueire_mineiro, Some(1_306_800));
        assert_eq!(a_row.sacks, Some(1_452_000));
        assert_eq!(a_row.sacks_per_area.hectare, Some(6_000));
        assert_eq!(a_row.sacks_per_area.alqueire_paulista, Some(14_520));
        assert_eq!(a_row.sacks_per_area.alqueire_mineiro, Some(29_040));
        assert_eq!(a_row.cost_per_sack, Some(4_500));
        let b_row = &comparison.rows[2].figures;
        assert_eq!(b_row.total, 1_000_000);
        assert_eq!(b_row.cost_per_area.alqueire_paulista, Some(20_000));
        assert_eq!(b_row.sacks, None);
        assert_eq!(b_row.sacks_per_area.hectare, None);
        assert_eq!(b_row.cost_per_sack, None);
        let totals = &comparison.totals;
        assert_eq!(totals.planted_area_m2, 160 * ALQUEIRE);
        assert_eq!(totals.total, 66_340_000);
        assert_eq!(totals.final_grams, 871_200_000);
        assert_eq!(totals.sacks, Some(1_452_000));
        assert_eq!(totals.cost_per_sack, Some(4_500));
        assert_eq!(totals.cost_per_area.alqueire_paulista, Some(414_625));
    }

    #[tokio::test]
    async fn what_is_of_no_talhao_is_told_apart_and_changes_no_cost() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10 * ALQUEIRE);
        let soybean = world.soybean();
        let planting = world.planting(&field, &soybean);
        posted(&world, &field, &planting, 100_000).await;
        world.harvest_record(&planting, 60_000_000, 60_000_000);
        let compared = async || {
            HarvestComparisonUseCase::new(world.planting_deps(), world.stock.clone())
                .handle(
                    &world.member(&["field_cost:read"]),
                    HarvestComparisonRequest {
                        harvest_id: soybean.id,
                    },
                )
                .await
                .unwrap()
                .data
        };
        let before = compared().await;

        world
            .stock
            .use_outside_fields(world.company_id, soybean.id, 7_000);
        for (date, amount) in [
            ("2025-08-31", 1),
            ("2025-09-01", 20_000),
            ("2026-04-30", 3_000),
            ("2026-05-01", 1),
        ] {
            world.finance.add_general(world.company_id, date, amount);
        }
        let after = compared().await;

        assert_eq!(
            (before.used_outside_fields, before.general_expenses),
            (0, 0)
        );
        assert_eq!(after.applications_total, 100_000);
        assert_eq!(after.used_outside_fields, 7_000);
        assert_eq!(after.general_expenses, 23_000);
        assert_eq!((&after.rows, &after.totals), (&before.rows, &before.totals));
    }

    #[tokio::test]
    async fn interest_of_the_plantios_expenses_is_apart_and_in_no_cost() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10 * ALQUEIRE);
        let soybean = world.soybean();
        let planting = world.planting(&field, &soybean);
        world.harvest_record(&planting, 6_000_000, 6_000_000);
        world
            .finance
            .add_with_interest(world.company_id, planting.id(), 950_000, 12_000);
        world.finance.add_with_interest(
            world.company_id,
            world.planting(&field, &world.corn_second()).id(),
            80_000,
            5_000,
        );

        let comparison = HarvestComparisonUseCase::new(world.planting_deps(), world.stock.clone())
            .handle(
                &world.member(&["field_cost:read"]),
                HarvestComparisonRequest {
                    harvest_id: soybean.id,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(comparison.interest_total, 12_000);
        assert_eq!(comparison.totals.total, 950_000);
        assert_eq!(comparison.totals.cost_per_sack, Some(9_500));
    }

    #[tokio::test]
    async fn payroll_is_out_of_every_figure_of_who_cannot_read_it() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10 * ALQUEIRE);
        let soybean = world.soybean();
        let planting = world.planting(&field, &soybean);
        world.finance.add(world.company_id, planting.id(), 1_000);
        world
            .finance
            .add_payroll(world.company_id, planting.id(), 90_000, 400);

        let reader = world.member(&["field_cost:read", "payroll:read"]);
        let through_the_assistant =
            |actor: &Actor| actor.clone().with_assistant_connection(Uuid::now_v7());

        for (actor, total, interest, hidden) in [
            (world.member(&["field_cost:read"]), 1_000, 0, true),
            (through_the_assistant(&reader), 1_000, 0, true),
            (through_the_assistant(&world.owner()), 1_000, 0, true),
            (reader, 91_000, 400, false),
            (world.owner(), 91_000, 400, false),
        ] {
            let comparison =
                HarvestComparisonUseCase::new(world.planting_deps(), world.stock.clone())
                    .handle(
                        &actor,
                        HarvestComparisonRequest {
                            harvest_id: soybean.id,
                        },
                    )
                    .await
                    .unwrap()
                    .data;

            assert_eq!(comparison.rows[0].figures.total, total);
            assert_eq!(comparison.totals.total, total);
            assert_eq!(comparison.interest_total, interest);
            assert_eq!(comparison.payroll_hidden, hidden);
        }
    }

    #[tokio::test]
    async fn needs_field_cost_read_and_another_companys_safra_is_not_found() {
        let world = World::new();
        let soybean = world.soybean();
        let usecase = HarvestComparisonUseCase::new(world.planting_deps(), world.stock.clone());
        let request = || HarvestComparisonRequest {
            harvest_id: soybean.id,
        };

        assert!(matches!(
            usecase
                .handle(&world.member(&["field_harvest:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("field_cost:read"))
        ));
        assert!(matches!(
            usecase.handle(&world.stranger(), request()).await,
            Err(UseCaseError::NotFound("harvest"))
        ));
        let empty = usecase
            .handle(&world.owner(), request())
            .await
            .unwrap()
            .data;
        assert!(empty.rows.is_empty());
        assert_eq!(empty.totals.cost_per_area.hectare, None);
    }
}
