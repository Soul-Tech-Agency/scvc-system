use std::collections::BTreeSet;

use chrono::{NaiveDate, Utc};
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, InboxEntry};
use uuid::Uuid;

use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::movement::line_cost::LineCost;
use crate::enterprise::value_objects::movement::origin::MovementOrigin;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
use crate::enterprise::value_objects::product::sub_items::{FeedType, FertilizerType, FuelType};
use shared_kernel::value_objects::MovementKind;

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn integration(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn soybean(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Soja",
        ProductCategory::Grain(Crop::Soybean),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

pub fn diesel(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Diesel S10",
        ProductCategory::Fuel(FuelType::DieselS10),
        MeasurementUnit::Liter,
    )
    .unwrap()
}

pub fn urea(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Ureia 46%",
        ProductCategory::Fertilizer(FertilizerType::Urea),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

pub fn seed(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Semente Exemplo",
        ProductCategory::Seed(Crop::Soybean),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

/// The product the soybean's cleaning residue goes into.
pub fn soybean_residue(company_id: Uuid) -> Product {
    Product::new(
        company_id,
        "Resíduo de Soja",
        ProductCategory::AnimalFeed(FeedType::SoybeanMeal),
        MeasurementUnit::Kilogram,
    )
    .unwrap()
}

pub fn harvest(
    company_id: Uuid,
    name: &str,
    crop: Crop,
    starts_on: &str,
    ends_on: &str,
) -> Harvest {
    Harvest::new(company_id, name, crop, date(starts_on), date(ends_on)).unwrap()
}

pub fn soybean_harvest(company_id: Uuid) -> Harvest {
    harvest(
        company_id,
        "Soja 2025/26",
        Crop::Soybean,
        "2025-09-01",
        "2026-04-30",
    )
}

pub fn entry(
    product: &Product,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
) -> Movement {
    Movement::new(MovementDraft {
        company_id: product.company_id(),
        kind: MovementKind::Entry,
        origin: MovementOrigin::Manual,
        transfer_purpose: None,
        reason: None,
        counterparty_id: None,
        used_in_harvest_id: None,
        occurred_at: Utc::now(),
        lines: vec![MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            harvest_id,
            quantity,
            LineCost::Known(cost),
        )],
    })
    .unwrap()
}

pub fn decode<E: Event>(envelope: &EventEnvelope) -> E {
    assert_eq!(envelope.event_type, E::TYPE);
    envelope.decode().unwrap()
}
