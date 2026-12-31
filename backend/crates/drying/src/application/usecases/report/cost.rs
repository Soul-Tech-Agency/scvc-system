use std::collections::HashMap;
use std::sync::Arc;

use chrono::{Datelike, NaiveDate};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::DryingCostItemRepository;
use crate::application::usecases::category_names;
use crate::enterprise::value_objects::drying_cost::{DryingCost, GrainLine};

pub struct DryingCostReportRequest {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

pub struct ProductGrain {
    pub product_name: String,
    pub grain: GrainLine,
}

pub struct DryingCostReportResponse {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub data: DryingCost,
    pub category_names: HashMap<Uuid, String>,
    pub products: Vec<ProductGrain>,
    pub payroll_left_out: bool,
}

pub struct DryingCostReportUseCase {
    drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
    finance_directory: Arc<dyn FinanceDirectory>,
    ticket_directory: Arc<dyn TicketDirectory>,
    product_catalog: Arc<dyn ProductCatalog>,
    clock: Arc<dyn Clock>,
}

/// The user's rule for the balances of a period (2026-12-13), as in `finance`'s reports: the
/// assistant reads the payroll only added up over whole months that ended, as a shorter period could
/// tell one person's pay.
fn hides_payroll(actor: &Actor, from: NaiveDate, to: NaiveDate, today: NaiveDate) -> bool {
    let whole_months = from.day() == 1 && to.succ_opt().is_some_and(|next| next.day() == 1);
    actor.caller().assistant_connection_id().is_some() && !(whole_months && to < today)
}

impl DryingCostReportUseCase {
    pub fn new(
        drying_cost_item_repository: Arc<dyn DryingCostItemRepository>,
        finance_directory: Arc<dyn FinanceDirectory>,
        ticket_directory: Arc<dyn TicketDirectory>,
        product_catalog: Arc<dyn ProductCatalog>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            drying_cost_item_repository,
            finance_directory,
            ticket_directory,
            product_catalog,
            clock,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DryingCostReportRequest,
    ) -> Result<DryingCostReportResponse, UseCaseError> {
        actor.require("drying_cost:read")?;
        if request.from > request.to {
            return Err(DomainError::Invalid {
                field: "from",
                message: "A data inicial não pode ser depois da final.".to_string(),
            }
            .into());
        }
        let company_id = actor.company_id();

        let items = self.drying_cost_item_repository.find(company_id).await?;
        let ids = items.category_ids();
        let category_names =
            category_names(self.finance_directory.as_ref(), company_id, &ids).await?;
        let today = self.clock.now().with_timezone(&Sao_Paulo).date_naive();
        let without_payroll = hides_payroll(actor, request.from, request.to, today);
        let amounts = if ids.is_empty() {
            HashMap::new()
        } else {
            self.finance_directory
                .category_expenses(company_id, &ids, request.from, request.to, without_payroll)
                .await?
        };
        let expenses: Vec<(Uuid, i64, i16)> = items
            .items()
            .iter()
            .filter(|item| {
                !without_payroll
                    || amounts.contains_key(&item.category_id)
                    || !category_names.contains_key(&item.category_id)
            })
            .map(|item| {
                let total = if category_names.contains_key(&item.category_id) {
                    amounts.get(&item.category_id).copied().unwrap_or(0)
                } else {
                    0
                };
                (item.category_id, total, item.share)
            })
            .collect();

        let totals = self
            .ticket_directory
            .inbound_totals(company_id, request.from, request.to)
            .await?;
        let product_ids: Vec<Uuid> = totals.iter().map(|total| total.product_id).collect();
        let grains: HashMap<Uuid, String> = if product_ids.is_empty() {
            HashMap::new()
        } else {
            self.product_catalog
                .find(company_id, &product_ids)
                .await?
                .into_iter()
                .filter(|product| product.category == "grain")
                .map(|product| (product.id, product.name))
                .collect()
        };
        let mut products: Vec<ProductGrain> = totals
            .into_iter()
            .filter_map(|total| {
                grains.get(&total.product_id).map(|name| ProductGrain {
                    product_name: name.clone(),
                    grain: GrainLine {
                        product_id: total.product_id,
                        received_kg: total.final_kg,
                        dried_kg: total.final_kg_with_moisture,
                    },
                })
            })
            .collect();
        products.sort_by(|left, right| {
            (&left.product_name, left.grain.product_id)
                .cmp(&(&right.product_name, right.grain.product_id))
        });
        let grain: Vec<GrainLine> = products
            .iter()
            .map(|product| product.grain.clone())
            .collect();

        let fee = self.finance_directory.drying_fee(company_id).await?;
        Ok(DryingCostReportResponse {
            from: request.from,
            to: request.to,
            data: DryingCost::new(&expenses, &grain, fee),
            category_names,
            products,
            payroll_left_out: without_payroll,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, date, member};

    fn usecase(world: &World) -> DryingCostReportUseCase {
        DryingCostReportUseCase::new(
            world.store.clone(),
            world.finance.clone(),
            world.tickets.clone(),
            world.products.clone(),
            world.clock.clone(),
        )
    }

    async fn report(
        world: &World,
        from: &str,
        to: &str,
    ) -> Result<DryingCostReportResponse, UseCaseError> {
        usecase(world)
            .handle(
                &member(world.company_id, &["drying_cost:read"]),
                DryingCostReportRequest {
                    from: date(from),
                    to: date(to),
                },
            )
            .await
    }

    fn spec_world() -> World {
        let world = World::new();
        world.store.replace_for_test(
            world.company_id,
            &[
                (world.lenha, 100),
                (world.energia, 80),
                (world.agua, 100),
                (world.salarios, 100),
            ],
        );
        world.expense(world.lenha, "2026-02-10", 5_000_000);
        world.expense(world.energia, "2026-03-10", 3_000_000);
        world.expense(world.agua, "2026-04-30", 200_000);
        world.expense(world.salarios, "2026-02-01", 2_400_000);
        world.expense(world.lenha, "2026-05-01", 999_999);
        world.expense(world.venda, "2026-03-01", 777_777);
        world.received(world.soja, "2026-02-15", 8_000_000, 5_000_000);
        world.received(world.milho, "2026-03-15", 4_000_000, 2_500_000);
        world.received(world.diesel, "2026-03-15", 300_000, 0);
        world.received(Uuid::now_v7(), "2026-03-15", 300_000, 300_000);
        world.received(world.soja, "2026-05-01", 600_000, 600_000);
        world.fee(120);
        world
    }

    #[tokio::test]
    async fn computes_the_cost_per_sack_received_and_dried_against_the_fee() {
        let world = spec_world();

        let response = report(&world, "2026-02-01", "2026-04-30").await.unwrap();

        let lines: Vec<(Uuid, i64, i16, i64)> = response
            .data
            .lines
            .iter()
            .map(|line| (line.category_id, line.total, line.share, line.counted))
            .collect();
        assert_eq!(
            lines,
            [
                (world.lenha, 5_000_000, 100, 5_000_000),
                (world.energia, 3_000_000, 80, 2_400_000),
                (world.agua, 200_000, 100, 200_000),
                (world.salarios, 2_400_000, 100, 2_400_000),
            ]
        );
        assert_eq!(response.data.cost, 10_000_000);
        assert_eq!(response.data.received_kg, 12_000_000);
        assert_eq!(response.data.dried_kg, 7_500_000);
        assert_eq!(response.data.received_sacks, 20_000_000);
        assert_eq!(response.data.dried_sacks, 12_500_000);
        assert_eq!(response.data.cost_per_received_sack, Some(50));
        assert_eq!(response.data.cost_per_dried_sack, Some(80));
        assert_eq!(response.data.fee_per_sack, Some(120));
        assert_eq!(response.data.difference_per_sack, Some(70));
        assert_eq!(
            response
                .category_names
                .get(&world.energia)
                .map(String::as_str),
            Some("Energia")
        );
        let products: Vec<(&str, i64, i64)> = response
            .products
            .iter()
            .map(|product| {
                (
                    product.product_name.as_str(),
                    product.grain.received_kg,
                    product.grain.dried_kg,
                )
            })
            .collect();
        assert_eq!(
            products,
            [
                ("Milho", 4_000_000, 2_500_000),
                ("Soja", 8_000_000, 5_000_000)
            ]
        );
    }

    #[tokio::test]
    async fn without_grain_the_cost_shows_and_the_figures_per_sack_are_none() {
        let world = spec_world();
        world.finance.fees.lock().unwrap().clear();

        let response = report(&world, "2026-06-01", "2026-06-30").await.unwrap();

        assert_eq!(response.data.cost, 0);
        assert_eq!(response.data.received_kg, 0);
        assert_eq!(response.data.cost_per_received_sack, None);
        assert_eq!(response.data.cost_per_dried_sack, None);
        assert_eq!(response.data.fee_per_sack, None);
        assert_eq!(response.data.difference_per_sack, None);
        assert!(response.products.is_empty());

        world.expense(world.lenha, "2026-06-10", 100_000);
        let with_cost = report(&world, "2026-06-01", "2026-06-30").await.unwrap();
        assert_eq!(with_cost.data.cost, 100_000);
        assert_eq!(with_cost.data.cost_per_received_sack, None);
    }

    #[tokio::test]
    async fn a_category_finance_no_longer_finds_counts_nothing_and_has_no_name() {
        let world = spec_world();
        world
            .finance
            .categories
            .lock()
            .unwrap()
            .retain(|(_, category)| category.id != world.lenha);

        let response = report(&world, "2026-02-01", "2026-04-30").await.unwrap();

        assert_eq!(response.data.lines[0].total, 0);
        assert_eq!(response.data.lines[0].counted, 0);
        assert_eq!(response.category_names.get(&world.lenha), None);
        assert_eq!(response.data.cost, 5_000_000);
    }

    #[tokio::test]
    async fn the_assistant_reads_the_payroll_only_over_whole_months_that_ended() {
        let world = spec_world();
        world.finance.payroll.lock().unwrap().push(world.salarios);
        world.store.replace_for_test(
            world.company_id,
            &[
                (world.lenha, 100),
                (world.salarios, 100),
                (Uuid::now_v7(), 100),
            ],
        );
        let person = member(world.company_id, &["drying_cost:read"]);
        let assistant = member(world.company_id, &["drying_cost:read"])
            .with_assistant_connection(Uuid::now_v7());
        let read = async |actor: &Actor, from: &str, to: &str| {
            let response = usecase(&world)
                .handle(
                    actor,
                    DryingCostReportRequest {
                        from: date(from),
                        to: date(to),
                    },
                )
                .await
                .unwrap();
            let paid = response
                .data
                .lines
                .iter()
                .find(|line| line.category_id == world.salarios)
                .map(|line| line.total);
            (
                response.data.lines.len(),
                paid,
                response.data.cost,
                response.payroll_left_out,
            )
        };

        assert_eq!(
            read(&assistant, "2026-02-01", "2026-03-31").await,
            (3, Some(2_400_000), 7_400_000, false)
        );
        for (from, to) in [
            ("2026-02-01", "2026-02-01"),
            ("2026-02-01", "2026-02-27"),
            ("2026-01-31", "2026-02-28"),
            ("2026-02-01", "2026-04-30"),
        ] {
            let (lines, paid, cost, left_out) = read(&assistant, from, to).await;
            assert_eq!((lines, paid, left_out), (2, None, true), "{from} to {to}");
            assert!(cost == 0 || cost == 5_000_000, "{from} to {to}: {cost}");
        }
        assert_eq!(
            read(&person, "2026-02-01", "2026-02-01").await,
            (3, Some(2_400_000), 2_400_000, false)
        );
    }

    #[tokio::test]
    async fn follows_the_bills_on_each_read() {
        let world = spec_world();
        report(&world, "2026-02-01", "2026-04-30").await.unwrap();

        world.expense(world.agua, "2026-04-01", 100_000);
        let response = report(&world, "2026-02-01", "2026-04-30").await.unwrap();

        assert_eq!(response.data.cost, 10_100_000);
    }

    #[tokio::test]
    async fn from_after_to_is_invalid_and_one_day_is_a_period() {
        let world = spec_world();

        assert!(matches!(
            report(&world, "2026-04-30", "2026-02-01").await,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "from", ref message }))
                if message == "A data inicial não pode ser depois da final."
        ));
        let one_day = report(&world, "2026-02-15", "2026-02-15").await.unwrap();
        assert_eq!(one_day.data.received_kg, 8_000_000);
    }

    #[tokio::test]
    async fn requires_drying_cost_read_and_reads_only_the_active_company() {
        let world = spec_world();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["drying_cost:update"]),
                    DryingCostReportRequest {
                        from: date("2026-02-01"),
                        to: date("2026-04-30"),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("drying_cost:read"))
        ));
        let other = usecase(&world)
            .handle(
                &member(Uuid::now_v7(), &["drying_cost:read"]),
                DryingCostReportRequest {
                    from: date("2026-02-01"),
                    to: date("2026-04-30"),
                },
            )
            .await
            .unwrap();
        assert!(other.data.lines.is_empty());
        assert_eq!(other.data.received_kg, 0);
        assert_eq!(other.data.fee_per_sack, None);
    }
}
