use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, Page, UseCaseError};
use uuid::Uuid;

use crate::application::ports::closed_months::ClosedMonths;
use crate::application::ports::exit_ticket_directory::{ExitTicket, ExitTicketDirectory};
use crate::application::ports::harvest_closing_directory::HarvestClosingDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::sale_directory::{MovedSales, SaleContract, SaleDirectory};
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::old_exit_repository::{
    OldExitRepository, OldExitStock,
};
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::application::usecases::grain_debt::waive::owner_in_person;
use crate::application::usecases::{LabelIds, Labels, load_labels};
use crate::enterprise::entities::product::Product;
use crate::enterprise::old_exits::{self, BalanceChange, Examined, Obstacles, OldExit};

const MAX_LISTED: usize = 500;

/// Who answers what the stock doesn't know of an exit.
pub struct OldExitDirectories {
    pub partners: Arc<dyn PartnerDirectory>,
    pub tickets: Arc<dyn ExitTicketDirectory>,
    pub sales: Arc<dyn SaleDirectory>,
    pub harvest_closings: Arc<dyn HarvestClosingDirectory>,
    pub closed_months: Arc<dyn ClosedMonths>,
}

pub struct ListOldExitsResponse {
    pub data: OldExitList,
}

pub struct OldExitList {
    /// The oldest first, up to `MAX_LISTED`, as the kept ones.
    pub changes: Page<ListedExit>,
    pub kept: Page<ListedExit>,
    /// With every change made, those past the limit too.
    pub balances: Vec<BalanceChange>,
    /// Per harvest and product.
    sales: HashMap<(Uuid, Uuid), MovedSales>,
    pub closings: Vec<ClosingStock>,
    pub labels: Labels,
}

impl OldExitList {
    /// Only of the company's grain in a harvest: a partner's exit is a withdrawal.
    pub fn sales_of(&self, change: &BalanceChange) -> Option<MovedSales> {
        if change.owner_id.is_some() {
            return None;
        }
        let sales = self.sales.get(&(change.harvest_id?, change.product_id));
        sales.copied()
    }
}

/// The company's own grain in a closing in force that holds some of the exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingStock {
    pub harvest_id: Uuid,
    pub product_id: Uuid,
    /// Grams, as it keeps them.
    pub before: i64,
    /// What it would show if closed again now, with those exits changed.
    pub after: i64,
}

pub struct ListedExit {
    pub ticket_code: String,
    pub examined: Examined,
    /// Of its sale, in the order it delivers to them.
    pub contracts: Vec<SaleContract>,
}

impl ListedExit {
    fn harvests(&self) -> impl Iterator<Item = Uuid> {
        let portions = self.examined.portions.iter();
        portions
            .filter_map(|portion| portion.harvest_id)
            .chain([self.examined.exit.harvest_id])
            .chain(self.contracts.iter().map(|contract| contract.harvest_id))
    }
}

/// #175: which old exits would leave another harvest by today's rule. It only reads, and counts
/// everything again at each call.
pub struct ListOldExitsUseCase {
    old_exit_repository: Arc<dyn OldExitRepository>,
    product_repository: Arc<dyn ProductRepository>,
    harvest_repository: Arc<dyn HarvestRepository>,
    directories: OldExitDirectories,
}

impl ListOldExitsUseCase {
    pub fn new(
        old_exit_repository: Arc<dyn OldExitRepository>,
        product_repository: Arc<dyn ProductRepository>,
        harvest_repository: Arc<dyn HarvestRepository>,
        directories: OldExitDirectories,
    ) -> Self {
        Self {
            old_exit_repository,
            product_repository,
            harvest_repository,
            directories,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListOldExitsResponse, UseCaseError> {
        owner_in_person(actor)?;
        let company_id = actor.company_id();
        let OldExitStock { mut exits, places } = self.old_exit_repository.stock(company_id).await?;
        exits.retain(|exit| exit.may_change(&places));

        let ticket_ids: Vec<Uuid> = exits.iter().map(|exit| exit.ticket_id).collect();
        let mut tickets = self
            .directories
            .tickets
            .exit_tickets(company_id, &ticket_ids)
            .await?;
        tickets.retain(|_, ticket| !ticket.harvest_chosen || ticket.redone_by_scale);
        exits.retain(|exit| tickets.contains_key(&exit.ticket_id));
        let movement_ids: Vec<Uuid> = exits.iter().map(|exit| exit.movement_id).collect();
        let contracts = self
            .directories
            .sales
            .contracts_by_movement(company_id, &movement_ids)
            .await?;
        let obstacles = self
            .obstacles(company_id, &exits, &tickets, &contracts)
            .await?;
        let examined = old_exits::examine(exits.clone(), &places, &obstacles);
        let held = old_exits::closed_harvest_changes(exits, &places, obstacles);
        let mut closings = self.closings(company_id, &held).await?;

        let mut balances = old_exits::balance_changes(&examined, &places);
        let sales = self.sales(company_id, &examined, &balances).await?;
        let (kept, changes): (Vec<_>, Vec<_>) =
            examined.into_iter().partition(|line| line.kept.is_some());
        let listed = |lines: Vec<Examined>| Page {
            total: i64::try_from(lines.len()).unwrap_or(i64::MAX),
            items: lines
                .into_iter()
                .take(MAX_LISTED)
                .filter_map(|examined| {
                    let OldExit {
                        ticket_id,
                        movement_id,
                        ..
                    } = &examined.exit;
                    Some(ListedExit {
                        ticket_code: tickets.get(ticket_id)?.code.clone(),
                        contracts: contracts.get(movement_id).cloned().unwrap_or_default(),
                        examined,
                    })
                })
                .collect::<Vec<_>>(),
        };
        let (changes, kept) = (listed(changes), listed(kept));
        let lines: Vec<&ListedExit> = changes.items.iter().chain(&kept.items).collect();
        let labels = self
            .labels(company_id, &lines, &balances, &closings)
            .await?;
        balances.sort_by_key(|change| {
            (
                labels.product(change.product_id).map(Product::name),
                change.owner_id.and_then(|id| labels.partner(id)),
                change.product_id,
                change.owner_id,
            )
        });
        closings.sort_by_key(|closing| {
            let product = labels.product(closing.product_id).map(Product::name);
            (product, closing.product_id)
        });
        Ok(ListOldExitsResponse {
            data: OldExitList {
                changes,
                kept,
                balances,
                sales,
                closings,
                labels,
            },
        })
    }

    /// The company's harvests with every load of it that would change, those past the limit too.
    async fn sales(
        &self,
        company_id: Uuid,
        examined: &[Examined],
        balances: &[BalanceChange],
    ) -> Result<HashMap<(Uuid, Uuid), MovedSales>, UseCaseError> {
        let moved: Vec<(Uuid, Option<Uuid>)> = examined
            .iter()
            .filter(|line| line.kept.is_none() && line.exit.owner_id.is_none())
            .filter_map(|line| Some((line.exit.movement_id, line.portions.first()?.harvest_id)))
            .collect();
        let harvest_ids: Vec<Uuid> = balances
            .iter()
            .filter(|change| change.owner_id.is_none())
            .filter_map(|change| change.harvest_id)
            .collect();
        self.directories
            .sales
            .sales_moved(company_id, &harvest_ids, &moved)
            .await
    }

    async fn closings(
        &self,
        company_id: Uuid,
        held: &[BalanceChange],
    ) -> Result<Vec<ClosingStock>, UseCaseError> {
        let harvest_ids: Vec<Uuid> = held.iter().filter_map(|change| change.harvest_id).collect();
        let kept = self
            .directories
            .harvest_closings
            .stock_kept(company_id, &harvest_ids)
            .await?;
        Ok(held
            .iter()
            .filter_map(|change| {
                let harvest_id = change.harvest_id?;
                let product_id = change.product_id;
                Some(ClosingStock {
                    harvest_id,
                    product_id,
                    before: *kept.get(&(harvest_id, product_id))?,
                    after: change.after,
                })
            })
            .collect())
    }

    async fn obstacles(
        &self,
        company_id: Uuid,
        exits: &[OldExit],
        tickets: &HashMap<Uuid, ExitTicket>,
        contracts: &HashMap<Uuid, Vec<SaleContract>>,
    ) -> Result<Obstacles, UseCaseError> {
        let months: BTreeSet<NaiveDate> = exits.iter().map(OldExit::month).collect();
        let months: Vec<NaiveDate> = months.into_iter().collect();
        let those = |are: fn(&ExitTicket) -> bool| -> HashSet<Uuid> {
            let found = tickets.iter().filter(|(_, ticket)| are(ticket));
            found.map(|(ticket_id, _)| *ticket_id).collect()
        };
        Ok(Obstacles {
            working: those(|ticket| ticket.stock_working),
            harvest_fixed: those(|ticket| ticket.harvest_chosen),
            in_contract: contracts.keys().copied().collect(),
            closed_harvests: self
                .directories
                .harvest_closings
                .all_in_force(company_id)
                .await?
                .into_iter()
                .collect(),
            closed_months: self
                .directories
                .closed_months
                .closed(company_id, &months)
                .await?,
        })
    }

    async fn labels(
        &self,
        company_id: Uuid,
        lines: &[&ListedExit],
        balances: &[BalanceChange],
        closings: &[ClosingStock],
    ) -> Result<Labels, UseCaseError> {
        let exits = lines.iter().map(|line| &line.examined.exit);
        load_labels(
            self.product_repository.as_ref(),
            self.harvest_repository.as_ref(),
            Some(self.directories.partners.as_ref()),
            company_id,
            LabelIds {
                products: exits
                    .clone()
                    .map(|exit| exit.product_id)
                    .chain(balances.iter().map(|change| change.product_id))
                    .chain(closings.iter().map(|closing| closing.product_id))
                    .collect(),
                harvests: lines
                    .iter()
                    .flat_map(|line| line.harvests())
                    .chain(balances.iter().filter_map(|change| change.harvest_id))
                    .chain(closings.iter().map(|closing| closing.harvest_id))
                    .collect(),
                partners: exits
                    .filter_map(|exit| exit.owner_id)
                    .chain(balances.iter().filter_map(|change| change.owner_id))
                    .collect(),
            },
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::closed_months::FakeClosedMonths;
    use crate::application::ports::fakes::exit_ticket_directory::FakeExitTicketDirectory;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::sale_directory::{FakeSale, FakeSaleDirectory};
    use crate::application::repositories::fakes::harvest_repository::FakeHarvestRepository;
    use crate::application::repositories::fakes::old_exit_repository::FakeOldExitRepository;
    use crate::application::repositories::fakes::product_repository::FakeProductRepository;
    use crate::application::usecases::fixtures::{
        date, harvest, integration, member, owner, system,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::old_exits::{KeptReason, Place};
    use crate::enterprise::value_objects::crop::Crop;
    use crate::enterprise::value_objects::product::category::ProductCategory;
    use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

    const SACK: i64 = 60_000;
    const RESULT_PER_SACK: i64 = 1_000;

    /// AC-1 and AC-2 of #175: 300 sacks of João and 1.000 of the company in Milho 2025, 100 and 200
    /// in Milho 2026, and loads that left Milho 2026.
    struct World {
        company_id: Uuid,
        corn: Product,
        old: Harvest,
        current: Harvest,
        joao: Uuid,
        exits: Vec<OldExit>,
        tickets: FakeExitTicketDirectory,
        sales: FakeSaleDirectory,
        harvest_closings: FakeHarvestClosingDirectory,
        closed_months: FakeClosedMonths,
    }

    impl World {
        fn new() -> Self {
            let company_id = Uuid::now_v7();
            let corn = |name, starts_on, ends_on| {
                harvest(company_id, name, Crop::Corn, starts_on, ends_on)
            };
            Self {
                company_id,
                corn: Product::new(
                    company_id,
                    "Milho",
                    ProductCategory::Grain(Crop::Corn),
                    MeasurementUnit::Kilogram,
                )
                .unwrap(),
                old: corn("Milho 2025", "2025-01-01", "2025-12-31"),
                current: corn("Milho 2026", "2026-01-01", "2026-12-31"),
                joao: Uuid::now_v7(),
                exits: Vec::new(),
                tickets: FakeExitTicketDirectory::default(),
                sales: FakeSaleDirectory::default(),
                harvest_closings: FakeHarvestClosingDirectory::default(),
                closed_months: FakeClosedMonths::default(),
            }
        }

        fn load(mut self, code: &str, owner_id: Option<Uuid>, day: &str, sacks: i64) -> Self {
            let exit = OldExit {
                ticket_id: Uuid::now_v7(),
                movement_id: Uuid::now_v7(),
                day: date(day),
                product_id: self.corn.id(),
                owner_id,
                harvest_id: self.current.id(),
                quantity: sacks * SACK,
            };
            self.tickets = self.tickets.posted(self.company_id, exit.ticket_id, code);
            if owner_id.is_none() {
                let sale = FakeSale {
                    harvest_id: exit.harvest_id,
                    product_id: exit.product_id,
                    quantity: exit.quantity,
                    value: sacks * RESULT_PER_SACK,
                };
                self.sales = self.sales.sold(self.company_id, exit.movement_id, sale);
            }
            self.exits.push(exit);
            self
        }

        /// The four loads of the acceptance criteria.
        fn with_the_example(self) -> Self {
            let joao = Some(self.joao);
            let mut world = self
                .load("48101", joao, "2026-10-02", 500)
                .load("48115", None, "2026-11-05", 600)
                .load("48120", None, "2026-11-06", 500)
                .load("48130", None, "2026-11-07", 400);
            world.sales = world.sales.in_contract(
                world.company_id,
                world.exits[3].movement_id,
                "901/2026",
                world.current.id(),
            );
            world
        }

        fn change_ticket(&mut self, position: usize, change: fn(&mut ExitTicket)) {
            let id = self.exits[position].ticket_id;
            let tickets = std::mem::take(&mut self.tickets);
            self.tickets = tickets.change(self.company_id, id, change);
        }

        fn stock(&self) -> OldExitStock {
            let place = |harvest: &Harvest, day: &str, sacks: i64| {
                let held = sacks * SACK;
                Place::new(
                    Some(harvest.id()),
                    Some(harvest.starts_on()),
                    held,
                    &[(date(day), held)],
                )
            };
            let held = |old: i64, current: i64| {
                vec![
                    place(&self.old, "2025-03-01", old),
                    place(&self.current, "2026-03-01", current),
                ]
            };
            OldExitStock {
                exits: self.exits.clone(),
                places: [
                    ((self.corn.id(), Some(self.joao)), held(300, 100)),
                    ((self.corn.id(), None), held(1_000, 200)),
                ]
                .into(),
            }
        }

        async fn list_as(self, actor: &Actor) -> Result<OldExitList, UseCaseError> {
            let stock = FakeOldExitRepository::default().with(self.company_id, self.stock());
            let partners = FakePartnerDirectory::default().with(self.company_id, self.joao, "João");
            ListOldExitsUseCase::new(
                Arc::new(stock),
                Arc::new(FakeProductRepository::with(vec![self.corn])),
                Arc::new(FakeHarvestRepository::with(vec![self.old, self.current])),
                OldExitDirectories {
                    partners: Arc::new(partners),
                    tickets: Arc::new(self.tickets),
                    sales: Arc::new(self.sales),
                    harvest_closings: Arc::new(self.harvest_closings),
                    closed_months: Arc::new(self.closed_months),
                },
            )
            .handle(actor)
            .await
            .map(|response| response.data)
        }

        async fn list(self) -> OldExitList {
            let owner = owner(self.company_id);
            self.list_as(&owner).await.unwrap()
        }
    }

    fn codes(page: &Page<ListedExit>) -> Vec<(&str, Option<KeptReason>)> {
        page.items
            .iter()
            .map(|line| (line.ticket_code.as_str(), line.examined.kept))
            .collect()
    }

    #[tokio::test]
    async fn lists_what_would_change_what_stays_and_the_balances_with_every_name() {
        let world = World::new().with_the_example();
        let (corn, joao) = (world.corn.id(), world.joao);
        let (old, current) = (world.old.id(), world.current.id());

        let list = world.list().await;

        assert_eq!(codes(&list.changes), [("48101", None), ("48115", None)]);
        assert_eq!(
            codes(&list.kept),
            [
                ("48120", Some(KeptReason::Partial { fits: 400 * SACK })),
                ("48130", Some(KeptReason::Contract)),
            ]
        );
        assert_eq!((list.changes.total, list.kept.total), (2, 2));
        assert_eq!(
            list.kept.items[1].contracts,
            [SaleContract {
                number: Some("901/2026".to_string()),
                harvest_id: current,
            }]
        );
        let change = |owner_id, harvest_id, before: i64, after: i64| BalanceChange {
            product_id: corn,
            owner_id,
            harvest_id: Some(harvest_id),
            before: before * SACK,
            after: after * SACK,
        };
        assert_eq!(
            list.balances,
            [
                change(None, old, 1_000, 400),
                change(None, current, 200, 800),
                change(Some(joao), old, 300, 0),
                change(Some(joao), current, 100, 400),
            ]
        );
        assert_eq!(list.labels.product(corn).map(Product::name), Some("Milho"));
        assert_eq!(list.labels.partner(joao), Some("João"));
        for (id, name) in [(old, "Milho 2025"), (current, "Milho 2026")] {
            assert_eq!(list.labels.harvest(id).map(Harvest::name), Some(name));
        }
    }

    #[tokio::test]
    async fn only_company_lines_show_what_was_sold_and_the_result_before_and_after() {
        let list = World::new().with_the_example().list().await;

        let sales = |before: i64, after: i64| {
            let result = |sacks: i64| (sacks > 0).then_some(sacks * RESULT_PER_SACK);
            Some(MovedSales {
                sold_before: before * SACK,
                sold_after: after * SACK,
                gross_result_before: result(before),
                gross_result_after: result(after),
            })
        };
        let shown: Vec<_> = list
            .balances
            .iter()
            .map(|line| list.sales_of(line))
            .collect();
        assert_eq!(shown, [sales(0, 600), sales(1_500, 900), None, None]);
    }

    #[tokio::test]
    async fn a_closing_shows_what_it_keeps_and_what_it_would_show_closed_again() {
        let mut world = World::new().with_the_example();
        let (corn, old) = (world.corn.id(), world.old.id());
        world.harvest_closings =
            FakeHarvestClosingDirectory::default().keeping(world.company_id, old, corn, 950 * SACK);

        let list = world.list().await;

        assert_eq!(list.changes.total, 0);
        assert_eq!(
            codes(&list.kept),
            [
                ("48101", Some(KeptReason::ClosedHarvest(old))),
                ("48115", Some(KeptReason::ClosedHarvest(old))),
                ("48120", Some(KeptReason::ClosedHarvest(old))),
                ("48130", Some(KeptReason::Contract)),
            ]
        );
        assert_eq!(
            list.closings,
            [ClosingStock {
                harvest_id: old,
                product_id: corn,
                before: 950 * SACK,
                after: 400 * SACK,
            }]
        );
        assert_eq!(
            list.labels.harvest(old).map(Harvest::name),
            Some("Milho 2025")
        );
    }

    #[tokio::test]
    async fn a_ticket_with_a_harvest_of_its_own_is_no_line_and_leaves_its_grain_to_the_next() {
        let mut world = World::new().with_the_example();
        world.change_ticket(1, |ticket| ticket.harvest_chosen = true);

        let list = world.list().await;

        assert_eq!(codes(&list.changes), [("48101", None), ("48120", None)]);
        assert_eq!(codes(&list.kept), [("48130", Some(KeptReason::Contract))]);
    }

    #[tokio::test]
    async fn a_harvest_fixed_by_a_correction_at_the_scale_is_shown_and_takes_no_grain() {
        let mut world = World::new().with_the_example();
        world.change_ticket(1, |ticket| {
            ticket.harvest_chosen = true;
            ticket.redone_by_scale = true;
        });
        world.change_ticket(0, |ticket| ticket.redone_by_scale = true);

        let list = world.list().await;

        assert_eq!(codes(&list.changes), [("48101", None), ("48120", None)]);
        assert_eq!(
            codes(&list.kept),
            [
                ("48115", Some(KeptReason::HarvestFixed)),
                ("48130", Some(KeptReason::Contract)),
            ]
        );
    }

    #[tokio::test]
    async fn a_ticket_weighing_no_longer_has_is_no_line() {
        let mut world = World::new().with_the_example();
        world.exits[0].ticket_id = Uuid::now_v7();

        let list = world.list().await;

        assert_eq!(codes(&list.changes), [("48115", None)]);
    }

    #[tokio::test]
    async fn says_what_holds_each_exit() {
        let mut working = World::new().with_the_example();
        working.change_ticket(0, |ticket| ticket.stock_working = true);
        let mut harvest_closed = World::new().with_the_example();
        let old = harvest_closed.old.id();
        harvest_closed.harvest_closings =
            FakeHarvestClosingDirectory::default().closed(harvest_closed.company_id, old);
        let month_closed = World::new().with_the_example();
        month_closed
            .closed_months
            .close(month_closed.company_id, date("2026-10-01"));

        for (world, reason) in [
            (working, KeptReason::StockWorking),
            (harvest_closed, KeptReason::ClosedHarvest(old)),
            (month_closed, KeptReason::ClosedMonth),
        ] {
            let list = world.list().await;
            assert_eq!(codes(&list.kept)[0], ("48101", Some(reason)));
        }
    }

    #[tokio::test]
    async fn shows_the_first_five_hundred_and_counts_all() {
        let mut world = World::new();
        for position in 0..502 {
            world = world.load(&position.to_string(), None, "2026-11-05", 1);
        }

        let list = world.list().await;

        assert_eq!((list.changes.items.len(), list.changes.total), (500, 502));
        assert_eq!(list.changes.items[0].ticket_code, "0");
        assert_eq!(list.balances[0].after, 498 * SACK);
        let sold = list.sales_of(&list.balances[0]).unwrap().sold_after;
        assert_eq!(sold, 502 * SACK);
    }

    #[tokio::test]
    async fn another_company_has_nothing_to_list() {
        let list = World::new()
            .with_the_example()
            .list_as(&owner(Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!((list.changes.total, list.kept.total), (0, 0));
        assert_eq!(list.balances, []);
    }

    #[tokio::test]
    async fn only_an_owner_in_person_reads_it() {
        let company_id = Uuid::now_v7();
        for refused in [
            member(company_id, crate::PERMISSIONS),
            integration(company_id, crate::PERMISSIONS),
            system(company_id),
            owner(company_id).with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                World::new().with_the_example().list_as(&refused).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
    }
}
