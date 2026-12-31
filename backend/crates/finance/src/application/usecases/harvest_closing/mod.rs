pub mod apply_surplus_result;
pub mod close;
pub mod get;
pub mod list;
pub mod preview;
pub mod reopen;

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::text::harvest_text;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::ports::product_catalog::ProductInfo;
use crate::application::ports::stock_directory::ClosedHarvest;
use crate::application::usecases::harvest_position::{ProductPosition, compute};
use crate::application::usecases::{Ports, Repositories, rule};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::harvest_closing::{
    ClosingFigures, ClosingOwner, ClosingProduct, ClosingSurplus, ClosingTicket, HarvestClosing,
    HarvestClosingDraft, RefusedLoad,
};
use crate::enterprise::value_objects::calendar::{date_of, format_date, start_of};
use crate::enterprise::value_objects::harvest_position::HarvestPosition;
use crate::enterprise::value_objects::surplus_status::SurplusStatus;

pub const MAX_PRODUCTS: usize = 100;

/// What the owner may do with the grain that went out beyond the company's stock, of any grain.
pub const TECHNICAL_SURPLUS: &str = "technical_surplus";
pub const MISSING_ENTRY: &str = "missing_entry";

const PRICE: usize = 0;
const EXCLUDED: usize = 1;
const PRODUCT: usize = 2;
const BEYOND_STOCK: usize = 3;

fn check_products(inputs: &[ClosingInput]) -> Result<(), DomainError> {
    if inputs.len() > MAX_PRODUCTS {
        return Err(DomainError::Invalid {
            field: "products",
            message: format!("Informe no máximo {MAX_PRODUCTS} produtos."),
        });
    }
    for (index, input) in inputs.iter().enumerate() {
        if let Some(price) = input.surplus_price_per_sack {
            capped_money(product_field(Some(index), PRICE), price)?;
        }
    }
    let mut seen = HashSet::new();
    match inputs
        .iter()
        .position(|input| !seen.insert(input.product_id))
    {
        Some(index) => Err(DomainError::Invalid {
            field: product_field(Some(index), PRODUCT),
            message: "Produto repetido no fechamento.".to_string(),
        }),
        None => Ok(()),
    }
}

fn product_field(index: Option<usize>, field: usize) -> &'static str {
    static FIELDS: LazyLock<Vec<[&'static str; 4]>> = LazyLock::new(|| {
        (0..MAX_PRODUCTS)
            .map(|index| {
                [
                    &*format!("products.{index}.surplus_price_per_sack").leak(),
                    &*format!("products.{index}.excluded_ticket_ids").leak(),
                    &*format!("products.{index}.product_id").leak(),
                    &*format!("products.{index}.beyond_stock").leak(),
                ]
            })
            .collect()
    });
    index
        .and_then(|index| FIELDS.get(index))
        .map_or("products", |fields| fields[field])
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClosingInput {
    pub product_id: Uuid,
    pub beyond_stock: Option<String>,
    /// Grams beyond the stock whoever closes saw, without the loads left out: nothing else closes.
    pub beyond_stock_quantity: Option<i64>,
    pub surplus_price_per_sack: Option<i64>,
    pub excluded_ticket_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingProductView {
    pub product: ClosingProduct,
    pub product_name: Option<String>,
    pub board_price: Option<BoardPrice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingOwnerView {
    pub owner: ClosingOwner,
    pub owner_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingTicketView {
    pub ticket: ClosingTicket,
    pub scale_code: Option<String>,
    pub customer_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosingView {
    pub closing: HarvestClosing,
    pub harvest_name: Option<String>,
    pub harvest_starts_on: Option<NaiveDate>,
    pub harvest_ends_on: Option<NaiveDate>,
    pub products: Vec<ClosingProductView>,
    pub owners: Option<Vec<ClosingOwnerView>>,
    pub tickets: Vec<ClosingTicketView>,
    pub closed_by_name: Option<String>,
    pub reopened_by_name: Option<String>,
    /// Something entered or left the harvest's stock after this closing in force.
    pub outdated: bool,
}

pub fn closing_json(closing: &HarvestClosing) -> serde_json::Value {
    json!({
        "id": closing.id(),
        "company_id": closing.company_id(),
        "harvest_id": closing.harvest_id(),
        "closed_at": closing.closed_at(),
        "closed_by": closing.closed_by(),
        "partial": closing.partial(),
        "reopened_at": closing.reopened_at(),
        "reopened_by": closing.reopened_by(),
        "reopen_reason": closing.reopen_reason(),
        "products": closing.products().iter().map(|product| {
            let figures = &product.figures;
            let surplus = &product.surplus;
            json!({
                "product_id": product.product_id,
                "bought": figures.bought,
                "bought_unpriced": figures.bought_unpriced,
                "average_purchase_price": figures.average_purchase_price,
                "sold": figures.sold,
                "sold_unpriced": figures.sold_unpriced,
                "average_sale_price": figures.average_sale_price,
                "gain_per_sack": figures.gain_per_sack,
                "gross_result": figures.gross_result,
                "to_deliver": figures.to_deliver,
                "to_receive": figures.to_receive,
                "company_stock": figures.company_stock,
                "uncovered": figures.uncovered,
                "carried_surplus_quantity": product.carried_surplus_quantity,
                "carried_surplus_value": product.carried_surplus_value,
                "surplus_quantity": surplus.quantity,
                "surplus_price_per_sack": surplus.price_per_sack,
                "surplus_value": surplus.value,
                "surplus_status": surplus.status.map(|status| status.as_str()),
                "surplus_movement_id": surplus.movement_id,
                "surplus_rejection_code": surplus.rejection_code,
                "missing_quantity": product.missing_quantity,
            })
        }).collect::<Vec<_>>(),
        "owners": closing.owners().iter().map(|owner| json!({
            "product_id": owner.product_id,
            "owner_id": owner.owner_id,
            "quantity": owner.quantity,
            "group": owner.group.as_str(),
        })).collect::<Vec<_>>(),
        "tickets": closing.tickets().iter().map(|ticket| json!({
            "ticket_id": ticket.ticket_id,
            "product_id": ticket.product_id,
            "quantity": ticket.quantity,
            "second_weighing_at": ticket.second_weighing_at,
            "customer_id": ticket.customer_id,
            "refused": ticket.refused.map(RefusedLoad::as_str),
        })).collect::<Vec<_>>(),
    })
}

pub fn subject_ids(closing: &HarvestClosing) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = closing
        .owners()
        .iter()
        .filter_map(|owner| owner.owner_id)
        .chain(
            closing
                .tickets()
                .iter()
                .filter_map(|ticket| ticket.customer_id),
        )
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

pub async fn find_harvest(
    ports: &Ports,
    company_id: Uuid,
    harvest_id: Uuid,
) -> Result<HarvestInfo, UseCaseError> {
    ports
        .harvests
        .find(company_id, &[harvest_id])
        .await?
        .into_iter()
        .find(|harvest| harvest.id == harvest_id)
        .ok_or(UseCaseError::NotFound("harvest"))
}

/// What whoever closes confirmed is the quantity on the screen: another one is shown first.
fn check_seen(
    input: Option<(usize, &ClosingInput)>,
    beyond_stock: i64,
    product_name: Option<&str>,
) -> Result<(), UseCaseError> {
    let Some((index, input)) = input else {
        return Ok(());
    };
    if input.beyond_stock_quantity.unwrap_or(0) == beyond_stock {
        return Ok(());
    }
    Err(UseCaseError::Domain(DomainError::Invalid {
        field: product_field(Some(index), BEYOND_STOCK),
        message: format!(
            "O que saiu além do estoque de {} mudou. Atualize os números, confira e feche de novo.",
            product_name.unwrap_or("um produto")
        ),
    }))
}

/// The sobra enters the harvest's result without money or grain coming in: only the owner says so.
fn taken_as_surplus(
    actor: &Actor,
    quantity: i64,
    input: Option<(usize, &ClosingInput)>,
) -> Result<ClosingSurplus, UseCaseError> {
    if !actor.is_owner() {
        return Err(UseCaseError::ForbiddenBecause {
            permission: "owner",
            message: "Só o dono pode escolher “Sobra técnica”: ela entra no resultado da safra sem entrada de dinheiro nem de grão.".to_string(),
        });
    }
    let price = input.and_then(|(_, input)| input.surplus_price_per_sack);
    ClosingSurplus::new(quantity, price).map_err(|error| {
        UseCaseError::Domain(match error {
            DomainError::Invalid { message, .. } => DomainError::Invalid {
                field: product_field(input.map(|(index, _)| index), PRICE),
                message,
            },
            other => other,
        })
    })
}

pub struct Prepared {
    pub harvest: HarvestInfo,
    pub closing: HarvestClosing,
    pub board_prices: HashMap<Uuid, BoardPrice>,
    pub scale_codes: HashMap<Uuid, String>,
    pub tickets_in_review: usize,
    /// The grains of the harvest, with figures or not.
    pub product_ids: Vec<Uuid>,
    pub positions: HashMap<Uuid, HarvestPosition>,
}

pub async fn prepare(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    harvest_id: Uuid,
    inputs: Option<&[ClosingInput]>,
    now: DateTime<Utc>,
) -> Result<Prepared, UseCaseError> {
    let company_id = actor.company_id();
    let harvest = find_harvest(ports, company_id, harvest_id).await?;
    let closings = repositories
        .harvest_closings
        .of_harvest(company_id, harvest_id)
        .await?;
    if let Some(closed) = closings
        .iter()
        .find(|closing| closing.reopened_at().is_none())
    {
        return Err(rule(
            "harvest_already_closed",
            &format!(
                "A {} já foi fechada em {}. Reabra o fechamento para fechar de novo.",
                harvest_text(&harvest.name),
                format_date(date_of(closed.closed_at()))
            ),
        ));
    }
    let mut carried: HashMap<Uuid, (i64, i64)> = HashMap::new();
    let mut already_taken: HashSet<Uuid> = HashSet::new();
    for reopened in &closings {
        for product in reopened.products() {
            if product.surplus.status == Some(SurplusStatus::Recorded) {
                let entry = carried.entry(product.product_id).or_default();
                entry.0 = entry.0.saturating_add(product.surplus.quantity);
                entry.1 = entry.1.saturating_add(product.surplus.value);
            }
        }
        if !reopened.surplus_status(SurplusStatus::Rejected) {
            already_taken.extend(
                reopened
                    .tickets()
                    .iter()
                    .filter(|ticket| ticket.refused.is_none())
                    .map(|ticket| ticket.ticket_id),
            );
        }
    }

    let mut position = compute(repositories, ports, company_id, harvest.clone(), true).await?;
    let mut product_ids: Vec<Uuid> = position
        .products
        .iter()
        .map(|line| line.product_id)
        .collect();
    let without_figures: Vec<ProductInfo> = ports
        .products
        .grains_of_crop(company_id, &harvest.crop)
        .await?
        .into_iter()
        .filter(|product| !product_ids.contains(&product.id))
        .collect();
    product_ids.extend(without_figures.iter().map(|product| product.id));
    let refused = if product_ids.is_empty() {
        Vec::new()
    } else {
        ports
            .tickets
            .refused_own_stock_exits(
                company_id,
                &product_ids,
                harvest_id,
                start_of(harvest.starts_on),
                now,
            )
            .await?
    };
    let (held, proposed): (Vec<_>, Vec<_>) = refused
        .into_iter()
        .filter(|exit| !already_taken.contains(&exit.id))
        .partition(|exit| exit.old_one_in_review);
    position.products.extend(
        without_figures
            .into_iter()
            .filter(|product| proposed.iter().any(|exit| exit.product_id == product.id))
            .map(|product| ProductPosition {
                product_id: product.id,
                product_name: Some(product.name),
                position: HarvestPosition::default(),
                balances: None,
            }),
    );
    if let Some(inputs) = inputs {
        for (index, input) in inputs.iter().enumerate() {
            let known = input.excluded_ticket_ids.iter().all(|id| {
                proposed
                    .iter()
                    .any(|exit| exit.id == *id && exit.product_id == input.product_id)
            });
            if !known {
                return Err(UseCaseError::Domain(DomainError::Invalid {
                    field: product_field(Some(index), EXCLUDED),
                    message: "Um dos tickets deixados de fora não está entre os propostos."
                        .to_string(),
                }));
            }
        }
    }

    for (index, input) in inputs.unwrap_or_default().iter().enumerate() {
        if !position
            .products
            .iter()
            .any(|line| line.product_id == input.product_id)
        {
            check_seen(Some((index, input)), 0, None)?;
        }
    }

    let mut board_prices = HashMap::new();
    let mut products = Vec::new();
    let mut owners = Vec::new();
    let mut tickets = Vec::new();
    for line in &position.products {
        let product_id = line.product_id;
        let input = inputs.and_then(|inputs| {
            inputs
                .iter()
                .enumerate()
                .find(|(_, input)| input.product_id == product_id)
        });
        let excluded: &[Uuid] = input.map_or(&[], |(_, input)| &input.excluded_ticket_ids);
        let loads: Vec<_> = proposed
            .iter()
            .filter(|exit| exit.product_id == product_id)
            .collect();
        let tickets_quantity = loads
            .iter()
            .filter(|exit| !excluded.contains(&exit.id))
            .fold(0_i64, |total, exit| {
                total.saturating_add(exit.quantity_grams)
            });
        let beyond_stock =
            ClosingSurplus::quantity_of(tickets_quantity, line.position.company_stock);
        check_seen(input, beyond_stock, line.product_name.as_deref())?;
        let (surplus, missing_quantity) = match inputs {
            Some(_) if beyond_stock > 0 => {
                match input.and_then(|(_, input)| input.beyond_stock.as_deref()) {
                    Some(TECHNICAL_SURPLUS) => {
                        (taken_as_surplus(actor, beyond_stock, input)?, None)
                    }
                    Some(MISSING_ENTRY) => (ClosingSurplus::default(), Some(beyond_stock)),
                    _ => {
                        return Err(UseCaseError::Domain(DomainError::Invalid {
                            field: product_field(input.map(|(index, _)| index), BEYOND_STOCK),
                            message: format!(
                                "Escolha “Sobra técnica” ou “Cobrir com entrada” para {}.",
                                line.product_name.as_deref().unwrap_or("o produto")
                            ),
                        }));
                    }
                }
            }
            _ => (ClosingSurplus::default(), Some(beyond_stock)),
        };
        if inputs.is_none()
            && let Some(lousa) = repositories
                .board_prices
                .in_effect_at(company_id, product_id, now)
                .await?
        {
            board_prices.insert(product_id, lousa);
        }
        let (carried_quantity, carried_value) =
            carried.get(&product_id).copied().unwrap_or_default();
        products.push(ClosingProduct {
            product_id,
            figures: ClosingFigures::of(&line.position)?,
            carried_surplus_quantity: carried_quantity,
            carried_surplus_value: carried_value,
            surplus,
            missing_quantity,
        });
        if let Some(balances) = &line.balances {
            owners.extend(balances.owners.iter().map(|owner| ClosingOwner {
                product_id,
                owner_id: owner.owner_id,
                quantity: owner.quantity,
                group: owner.group,
            }));
        }
        for exit in loads {
            let refused = if excluded.contains(&exit.id) {
                Some(RefusedLoad::LeftOut)
            } else if missing_quantity.is_some_and(|missing| missing > 0) {
                Some(RefusedLoad::LacksEntry)
            } else {
                None
            };
            tickets.push(ClosingTicket {
                ticket_id: exit.id,
                product_id,
                quantity: exit.quantity_grams,
                second_weighing_at: exit.second_weighing_at,
                customer_id: exit.customer_id,
                refused,
            });
        }
    }
    let scale_codes = proposed
        .iter()
        .map(|exit| (exit.id, exit.scale_code.clone()))
        .collect();
    let closing = HarvestClosing::new(HarvestClosingDraft {
        company_id,
        harvest_id,
        closed_at: now,
        closed_by: actor.caller().require_user()?,
        products,
        owners,
        tickets,
    });
    Ok(Prepared {
        harvest,
        closing,
        board_prices,
        scale_codes,
        tickets_in_review: held.len(),
        product_ids,
        positions: position
            .products
            .iter()
            .map(|line| (line.product_id, line.position))
            .collect(),
    })
}

/// Marks the closings in force whose harvest moved after them. Read each time, nothing is stored.
pub async fn mark_outdated(
    ports: &Ports,
    company_id: Uuid,
    views: &mut [ClosingView],
) -> Result<(), UseCaseError> {
    let closed: Vec<ClosedHarvest> = views
        .iter()
        .filter(|view| view.closing.reopened_at().is_none())
        .map(|view| ClosedHarvest {
            harvest_id: view.closing.harvest_id(),
            closed_at: view.closing.closed_at(),
            posted_ticket_ids: view
                .closing
                .tickets()
                .iter()
                .filter(|ticket| ticket.refused.is_none())
                .map(|ticket| ticket.ticket_id)
                .collect(),
        })
        .collect();
    if closed.is_empty() {
        return Ok(());
    }
    let moved = ports
        .stock
        .harvests_moved_since(company_id, &closed)
        .await?;
    for view in views {
        view.outdated =
            view.closing.reopened_at().is_none() && moved.contains(&view.closing.harvest_id());
    }
    Ok(())
}

pub struct Known {
    pub harvest: Option<HarvestInfo>,
    pub board_prices: HashMap<Uuid, BoardPrice>,
    pub scale_codes: Option<HashMap<Uuid, String>>,
}

pub async fn view(
    ports: &Ports,
    actor: &Actor,
    closing: HarvestClosing,
    known: Known,
) -> Result<ClosingView, UseCaseError> {
    let company_id = actor.company_id();
    let harvest = match known.harvest {
        Some(harvest) => Some(harvest),
        None => ports
            .harvests
            .find(company_id, &[closing.harvest_id()])
            .await?
            .into_iter()
            .find(|harvest| harvest.id == closing.harvest_id()),
    };
    let product_ids: Vec<Uuid> = closing
        .products()
        .iter()
        .map(|product| product.product_id)
        .collect();
    let product_names: HashMap<Uuid, String> = if product_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .products
            .find(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id, product.name))
            .collect()
    };
    let partner_ids = subject_ids(&closing);
    let partner_names = if partner_ids.is_empty() {
        HashMap::new()
    } else {
        ports.partners.names(company_id, &partner_ids).await?
    };
    let user_ids: Vec<Uuid> = std::iter::once(closing.closed_by())
        .chain(closing.reopened_by())
        .collect();
    let user_names = ports.members.names(company_id, &user_ids).await?;
    let ticket_ids: Vec<Uuid> = closing
        .tickets()
        .iter()
        .map(|ticket| ticket.ticket_id)
        .collect();
    let scale_codes = match known.scale_codes {
        Some(codes) => codes,
        None if ticket_ids.is_empty() => HashMap::new(),
        None => ports
            .tickets
            .find(company_id, &ticket_ids)
            .await?
            .into_iter()
            .map(|ticket| (ticket.id, ticket.scale_code))
            .collect(),
    };
    let mut board_prices = known.board_prices;
    let products = closing
        .products()
        .iter()
        .map(|product| ClosingProductView {
            product: product.clone(),
            product_name: product_names.get(&product.product_id).cloned(),
            board_price: board_prices.remove(&product.product_id),
        })
        .collect();
    let owners = actor.has("stock_balance:read").then(|| {
        closing
            .owners()
            .iter()
            .map(|owner| ClosingOwnerView {
                owner: owner.clone(),
                owner_name: owner
                    .owner_id
                    .and_then(|id| partner_names.get(&id).cloned()),
            })
            .collect()
    });
    let tickets = closing
        .tickets()
        .iter()
        .map(|ticket| ClosingTicketView {
            ticket: ticket.clone(),
            scale_code: scale_codes.get(&ticket.ticket_id).cloned(),
            customer_name: ticket
                .customer_id
                .and_then(|id| partner_names.get(&id).cloned()),
        })
        .collect();
    Ok(ClosingView {
        harvest_name: harvest.as_ref().map(|harvest| harvest.name.clone()),
        harvest_starts_on: harvest.as_ref().map(|harvest| harvest.starts_on),
        harvest_ends_on: harvest.as_ref().map(|harvest| harvest.ends_on),
        products,
        owners,
        tickets,
        closed_by_name: user_names.get(&closing.closed_by()).cloned(),
        reopened_by_name: closing
            .reopened_by()
            .and_then(|id| user_names.get(&id).cloned()),
        outdated: false,
        closing,
    })
}

#[cfg(test)]
mod tests;
