use std::collections::HashMap;

use shared_kernel::{Actor, DomainError};
use uuid::Uuid;

use crate::application::evaluation::evaluator::leaf_unit;
use crate::application::ports::product_catalog::Product;
use crate::enterprise::entities::card::Card;
use crate::enterprise::value_objects::card_field::CardField;
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::formula::{MetricLeaf, invalid};
use crate::enterprise::value_objects::unit::Unit;

pub fn product_ids<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = cards
        .into_iter()
        .flat_map(|card| card.formula().metrics())
        .filter_map(|leaf| leaf.params().product_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The rules of the card's own formula; `reference_rules` has those of the cards it uses.
pub fn check(
    actor: &Actor,
    card: &Card,
    field: CardField,
    products: &HashMap<Uuid, Product>,
) -> Result<(), DomainError> {
    let single = card.formula().single_metric().is_some();
    let leaves = card.formula().metrics();
    for leaf in &leaves {
        let product = leaf.params().product_id.and_then(|id| products.get(&id));
        if let Some(product) = product {
            check_harvest(actor, leaf, product, single, field)?;
        }
    }
    if card.uses_cards() {
        return Ok(());
    }
    check_percent(card, field, products)
}

fn check_harvest(
    actor: &Actor,
    leaf: &MetricLeaf,
    product: &Product,
    single: bool,
    field: CardField,
) -> Result<(), DomainError> {
    let params = leaf.params();
    if product.crop.is_none() {
        let asks_for_harvest =
            params.harvest.is_some() || params.season.is_some() || leaf.metric().only_by_harvest();
        return if asks_for_harvest {
            Err(invalid(field.formula, "Este produto não tem safra."))
        } else {
            Ok(())
        };
    }
    if !single && leaf.reads_current_harvest() && params.season.is_none() {
        let name = if actor.has("product:read") {
            product.name.as_str()
        } else {
            "este produto"
        };
        return Err(invalid(
            field.formula,
            &format!("Escolha o tipo de safra para {name}."),
        ));
    }
    Ok(())
}

pub fn check_percent(
    card: &Card,
    field: CardField,
    products: &HashMap<Uuid, Product>,
) -> Result<(), DomainError> {
    let every_unit_is_known = card
        .formula()
        .metrics()
        .iter()
        .all(|leaf| leaf_unit(leaf, products).is_some());
    if card.format() != CardFormat::Percent || !every_unit_is_known {
        return Ok(());
    }
    let result = card
        .formula()
        .unit(&|leaf| leaf_unit(leaf, products).unwrap_or(Unit::None));
    if result.unit.is_unitless() {
        return Ok(());
    }
    Err(invalid(
        field.format,
        "Use porcentagem só em uma divisão entre valores da mesma unidade.",
    ))
}
