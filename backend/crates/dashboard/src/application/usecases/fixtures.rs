use std::collections::BTreeSet;

use chrono::{Days, NaiveDate};
use serde_json::{Value, json};
use shared_kernel::{Actor, now};
use uuid::Uuid;

use crate::application::ports::fakes::{FakeSources, Figures, OpenTitle, PartnerStock};
use crate::application::ports::finance_figures::{OpenContracts, Position, Traded};
use crate::application::ports::harvest_calendar::Harvest;
use crate::application::ports::product_catalog::{Product, ProductMeasure};
use crate::enterprise::entities::card::Layout;
use crate::enterprise::value_objects::brasilia::brasilia_date;
use crate::enterprise::value_objects::formula::StockOwner;
use crate::infra::layout_json::stored_layout;

pub const SACK: i128 = 60_000;

pub struct World {
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub sources: FakeSources,
    pub account: Uuid,
    pub shareholder: Uuid,
    pub soy: Uuid,
    pub corn: Uuid,
    pub diesel: Uuid,
    pub soy_harvest: Uuid,
    pub old_soy_harvest: Uuid,
    pub corn_first: Uuid,
    pub corn_untyped: Uuid,
    pub fertilizer: Uuid,
    pub tarp: Uuid,
    pub neighbour: Neighbour,
}

pub struct Neighbour {
    pub company_id: Uuid,
    pub grain: Uuid,
    pub fuel: Uuid,
    pub harvest: Uuid,
}

pub fn today() -> NaiveDate {
    brasilia_date(now())
}

pub fn harvest(name: &str, crop: &str, season: Option<&str>, from: u64, to: u64) -> Harvest {
    Harvest {
        id: Uuid::now_v7(),
        name: name.to_string(),
        crop: crop.to_string(),
        season: season.map(str::to_string),
        starts_on: today() - Days::new(from),
        ends_on: today() + Days::new(to),
    }
}

pub fn product(name: &str, crop: Option<&str>, measure: ProductMeasure) -> Product {
    Product {
        id: Uuid::now_v7(),
        name: name.to_string(),
        crop: crop.map(str::to_string),
        measure,
    }
}

pub fn card(formula: Value) -> Value {
    formatted("auto", formula)
}

pub fn formatted(format: &str, formula: Value) -> Value {
    json!({
        "id": Uuid::now_v7(), "kind": "number", "title": "Card de teste", "width": 1,
        "format": format, "formula": formula,
    })
}

pub fn metric(id: &str, params: Value) -> Value {
    json!({ "metric": id, "params": params })
}

pub fn op(name: &str, args: &[Value]) -> Value {
    json!({ "op": name, "args": args })
}

pub fn function(name: &str, args: &[Value]) -> Value {
    json!({ "fn": name, "args": args })
}

/// The leaf that uses `card`.
pub fn used(card: &Value) -> Value {
    json!({ "card": card["id"] })
}

pub fn compared(comparator: &str, left: &Value, right: &Value) -> Value {
    json!({ "cmp": comparator, "args": [left, right] })
}

pub fn layout(cards: &[Value]) -> Layout {
    let layout = stored_layout(json!({ "cards": cards })).unwrap();
    assert_eq!(layout.cards().len(), cards.len());
    layout
}

impl World {
    pub fn new() -> Self {
        let soy = product("Soja", Some("soybean"), ProductMeasure::Kilogram);
        let corn = product("Milho", Some("corn"), ProductMeasure::Kilogram);
        let diesel = product("Diesel", None, ProductMeasure::Liter);
        let fertilizer = product("Adubo", None, ProductMeasure::Kilogram);
        let tarp = product("Lona", None, ProductMeasure::Unit);
        let neighbour_grain = product("Soja vizinha", Some("soybean"), ProductMeasure::Kilogram);
        let neighbour_fuel = product("Diesel vizinho", None, ProductMeasure::Liter);
        let neighbour_harvest = harvest("Safra vizinha", "soybean", Some("first"), 30, 30);
        let soy_harvest = harvest("Soja atual", "soybean", Some("first"), 30, 30);
        let mut old_soy = harvest("Soja antiga", "soybean", Some("first"), 400, 0);
        old_soy.ends_on = today() - Days::new(100);
        let corn_first = harvest("Milho verão", "corn", Some("first"), 60, 30);
        let corn_untyped = harvest("Milho sem tipo", "corn", None, 20, 90);
        let world = Self {
            company_id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            sources: FakeSources::default(),
            account: Uuid::now_v7(),
            shareholder: Uuid::now_v7(),
            soy: soy.id,
            corn: corn.id,
            diesel: diesel.id,
            soy_harvest: soy_harvest.id,
            old_soy_harvest: old_soy.id,
            corn_first: corn_first.id,
            corn_untyped: corn_untyped.id,
            fertilizer: fertilizer.id,
            tarp: tarp.id,
            neighbour: Neighbour {
                company_id: Uuid::now_v7(),
                grain: neighbour_grain.id,
                fuel: neighbour_fuel.id,
                harvest: neighbour_harvest.id,
            },
        };
        world.sources.change(|figures| {
            figures.company_id = world.company_id;
            figures.accounts.insert(world.account, 100_000);
            figures.titles = [
                (true, today() - Days::new(10), 12_000),
                (true, today(), 8_000),
                (true, today() + Days::new(20), 30_000),
                (false, today() - Days::new(1), 7_700),
                (false, today() + Days::new(1), 22_355),
            ]
            .map(|(receivable, due_on, amount)| OpenTitle {
                receivable,
                due_on,
                amount,
            })
            .into();
            figures.neighbour = Some(Box::new(Figures {
                company_id: world.neighbour.company_id,
                products: vec![neighbour_grain, neighbour_fuel],
                harvests: vec![neighbour_harvest],
                ..Figures::default()
            }));
            figures.negative = 3;
            figures.unsigned = 2;
            let own = StockOwner::Company;
            figures.stock.extend([
                ((Some(world.soy_harvest), own, world.soy), 100 * SACK),
                ((Some(world.old_soy_harvest), own, world.soy), 7 * SACK),
                ((Some(world.corn_first), own, world.corn), 20 * SACK),
                ((Some(world.corn_untyped), own, world.corn), 5 * SACK),
                ((None, own, world.diesel), 1_500),
                ((None, own, world.fertilizer), 2_500_000),
                ((None, own, world.tarp), 12),
            ]);
            figures.shareholders.insert(world.shareholder);
            figures.partner_stock = [(Uuid::now_v7(), 40), (world.shareholder, 25)]
                .map(|(owner_id, sacks)| PartnerStock {
                    harvest_id: Some(world.soy_harvest),
                    product_id: world.soy,
                    owner_id,
                    quantity: sacks * SACK,
                })
                .into();
            figures.contracts.insert(
                (world.soy_harvest, world.soy),
                OpenContracts {
                    to_deliver: 150 * SACK,
                    to_receive: 10 * SACK,
                    ..OpenContracts::default()
                },
            );
            figures.positions.insert(
                (world.soy_harvest, world.soy),
                Position {
                    bought: Traded {
                        quantity: 200 * SACK,
                        priced_quantity: 100 * SACK,
                        priced_value: 1_234_500,
                    },
                    sold: Traded {
                        quantity: 150 * SACK,
                        ..Traded::default()
                    },
                },
            );
            figures.board_prices.insert(world.soy, 13_050);
            figures.capacity.total = Some(987_654);
            figures.capacity.per_product.insert(world.soy, 75 * SACK);
            figures.capacity.missing_board_prices.push(world.corn);
            figures.products = vec![soy, corn, diesel, fertilizer, tarp];
            figures.harvests = vec![corn_untyped, corn_first, soy_harvest, old_soy];
        });
        world
    }

    pub fn owner(&self) -> Actor {
        Actor::user(None, self.user_id, self.company_id, true, BTreeSet::new())
    }

    pub fn member(&self, permissions: &[&str]) -> Actor {
        let permissions = permissions.iter().map(|code| code.to_string()).collect();
        Actor::user(None, self.user_id, self.company_id, false, permissions)
    }

    pub fn stock(&self, product_id: Uuid, more: Value) -> Value {
        let mut params = json!({ "product_id": product_id, "owner": "company" });
        for (name, value) in more.as_object().unwrap() {
            params[name] = value.clone();
        }
        metric("inventory.stock", params)
    }
}
