use std::collections::HashMap;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::sale_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    Book, brokers, price, sale_delivery, settle_books, write_books,
};
use crate::application::usecases::commercial::sale_title;
use crate::application::usecases::{Ports, Repositories, invalid, product_name, system_category};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::system_category::SystemCategory;

/// The price of a load of a contract at the lousa: the entry's plus the contract's adicional.
pub fn price_load(
    sale: &mut Sale,
    contract: &Contract,
    lousa: &BoardPrice,
    by: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let price = lousa
        .price_per_sack()
        .checked_add(contract.premium().unwrap_or(0))
        .ok_or_else(|| invalid("premium", "Preço grande demais."))?;
    sale.price_by_lousa_contract(contract.id(), lousa.id(), price, by)?;
    Ok(())
}

/// The waiting loads that `entry`, not saved yet, prices: it is the one in effect at their moment.
pub async fn loads_priced_by(
    repositories: &Repositories,
    entry: &BoardPrice,
) -> Result<Vec<(Sale, BoardPrice)>, UseCaseError> {
    let mut loads = Vec::new();
    for sale in repositories
        .sales
        .awaiting_contract_lousa(entry.company_id(), entry.product_id())
        .await?
    {
        if sale.occurred_at() < entry.effective_at() {
            continue;
        }
        let current = in_effect(repositories, &sale).await?;
        if current.is_none_or(|current| current.effective_at() < entry.effective_at()) {
            loads.push((sale, entry.clone()));
        }
    }
    Ok(loads)
}

pub async fn in_effect(
    repositories: &Repositories,
    sale: &Sale,
) -> Result<Option<BoardPrice>, UseCaseError> {
    Ok(repositories
        .board_prices
        .in_effect_at(sale.company_id(), sale.product_id(), sale.occurred_at())
        .await?)
}

/// Prices each load by its lousa, with its receivable and its commission, and answers their ids.
pub async fn price_loads(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    loads: Vec<(Sale, BoardPrice)>,
    changes: &mut Changes,
) -> Result<Vec<Uuid>, UseCaseError> {
    let Some((first, _)) = loads.first() else {
        return Ok(Vec::new());
    };
    let company_id = actor.company_id();
    let name = product_name(ports, company_id, first.product_id()).await?;
    let category = system_category(repositories, actor, SystemCategory::GrainSale).await?;
    let mut contract_ids: Vec<Uuid> = loads
        .iter()
        .filter_map(|(sale, _)| sale.contract_id())
        .collect();
    contract_ids.sort();
    contract_ids.dedup();
    let contracts: HashMap<Uuid, Contract> = repositories
        .contracts
        .find_many(company_id, &contract_ids)
        .await?
        .into_iter()
        .map(|contract| (contract.id(), contract))
        .collect();

    let mut priced = Vec::new();
    for (stored, lousa) in loads {
        let contract = stored
            .contract_id()
            .and_then(|id| contracts.get(&id))
            .ok_or(UseCaseError::NotFound("contract"))?;
        let mut sale = stored.clone();
        price_load(&mut sale, contract, &lousa, actor.user_id())?;
        let title = sale_title(&sale, Some(contract), name.as_deref(), category.id())?;
        priced.push((stored, sale, title));
    }
    let deliveries: Vec<_> = priced
        .iter()
        .map(|(_, sale, _)| sale_delivery(sale))
        .collect();
    let mut books = price(repositories, company_id, &deliveries).await?;
    settle_books(&mut books, repositories, ports, actor).await?;

    let mut ids = Vec::new();
    for (stored, sale, title) in priced {
        let own: Vec<Book> = books
            .iter()
            .filter(|book| Some(book.contract_id()) == sale.contract_id())
            .cloned()
            .collect();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.price", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "title_id": title.as_ref().map(|title| title.id()),
                    "commissions": own.iter().map(Book::json).collect::<Vec<_>>(),
                }))
                .subject_ids(sale.buyer_id().into_iter().chain(brokers(&own))),
        );
        if let Some(title) = title {
            changes.titles.push(Stored::New(title));
        }
        ids.push(sale.id());
        changes.sales.push(Stored::Changed(sale));
    }
    changes.touched_contracts.extend(contracts.into_values());
    write_books(&books, changes);
    Ok(ids)
}

/// Prices the loads still waiting while a lousa is in effect at their moment: it was registered at
/// the same time as the load, or by a version that didn't price them. Each load is its own
/// transaction, and one that fails keeps waiting: what the caller did is already saved.
pub async fn price_left_behind(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    waiting: Vec<Sale>,
) {
    for sale in waiting {
        let id = sale.id();
        if let Err(error) = price_one(repositories, ports, actor, sale).await {
            tracing::warn!(%error, sale_id = %id, "a load waiting for the lousa was not priced");
        }
    }
}

async fn price_one(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: Sale,
) -> Result<(), UseCaseError> {
    if sale.status() != CommercialStatus::Pending || sale.unpriced_quantity() == 0 {
        return Ok(());
    }
    let Some(lousa) = in_effect(repositories, &sale).await? else {
        return Ok(());
    };
    let mut changes = Changes::default();
    price_loads(
        repositories,
        ports,
        actor,
        vec![(sale, lousa)],
        &mut changes,
    )
    .await?;
    repositories.unit_of_work.commit(changes).await?;
    Ok(())
}
