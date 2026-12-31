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
use crate::application::usecases::commercial::sale_title_due_on;
use crate::application::usecases::period_lock::{due_months, first_closed_month};
use crate::application::usecases::{Ports, Repositories, invalid, product_name, system_category};
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::pricing::Pricing;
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

pub async fn in_effect(
    repositories: &Repositories,
    sale: &Sale,
) -> Result<Option<BoardPrice>, UseCaseError> {
    Ok(repositories
        .board_prices
        .in_effect_at(sale.company_id(), sale.product_id(), sale.occurred_at())
        .await?)
}

/// Prices each load by its lousa, with its receivable and its commission.
async fn price_loads(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    loads: Vec<(Sale, BoardPrice)>,
    changes: &mut Changes,
) -> Result<(), UseCaseError> {
    let Some((first, _)) = loads.first() else {
        return Ok(());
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
        let title = sale_title_due_on(
            &sale,
            Some(contract),
            contract.due_date(sale.sold_on()),
            name.as_deref(),
            category.id(),
        )?;
        priced.push((stored, sale, title));
    }
    let deliveries: Vec<_> = priced
        .iter()
        .map(|(_, sale, _)| sale_delivery(sale))
        .collect();
    let mut books = price(repositories, company_id, &deliveries).await?;
    settle_books(&mut books, repositories, ports, actor).await?;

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
            changes.periods.extend(due_months(&title));
            changes.titles.push(Stored::New(title));
        }
        changes.sales.push(Stored::Changed(sale));
    }
    changes.touched_contracts.extend(contracts.into_values());
    write_books(&books, changes);
    Ok(())
}

/// Prices the loads waiting while a lousa is in effect at their moment: the one just registered, or
/// an earlier one that couldn't price them. Each load is its own transaction, and one that fails
/// keeps waiting: what the caller did is already saved. A load of a closed month, or with a bill due
/// in one, waits for the reopen, untouched.
pub async fn price_left_behind(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    waiting: Vec<Sale>,
) {
    for sale in waiting {
        try_price(repositories, ports, actor, sale).await;
    }
}

/// The sale as it is after the lousa of its contract had a chance to price it: one registered
/// while the sale was being saved never saw it.
pub(super) async fn price_if_left_behind(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: Sale,
) -> Result<Sale, UseCaseError> {
    let company_id = actor.company_id();
    let Some(contract_id) = sale
        .contract_id()
        .filter(|_| sale.status() == CommercialStatus::Pending)
    else {
        return Ok(sale);
    };
    let contract = repositories.contracts.find(company_id, contract_id).await?;
    if !contract.is_some_and(|contract| contract.pricing() == Pricing::BoardPrice) {
        return Ok(sale);
    }
    let saved = repositories.sales.find(company_id, sale.id()).await?;
    price_left_behind(repositories, ports, actor, saved.into_iter().collect()).await;
    Ok(repositories
        .sales
        .find(company_id, sale.id())
        .await?
        .unwrap_or(sale))
}

/// Whether the load was priced, in its own transaction; a failure is only logged.
pub(super) async fn try_price(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: Sale,
) -> bool {
    let id = sale.id();
    price_one(repositories, ports, actor, sale)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, sale_id = %id, "a load waiting for the lousa was not priced");
            false
        })
}

async fn price_one(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: Sale,
) -> Result<bool, UseCaseError> {
    if sale.status() != CommercialStatus::Pending || sale.unpriced_quantity() == 0 {
        return Ok(false);
    }
    let Some(lousa) = in_effect(repositories, &sale).await? else {
        return Ok(false);
    };
    let mut changes = Changes::default();
    changes
        .periods
        .push(PeriodTouch::month(sale.company_id(), sale.sold_on()));
    price_loads(
        repositories,
        ports,
        actor,
        vec![(sale, lousa)],
        &mut changes,
    )
    .await?;
    if first_closed_month(repositories, &changes).await?.is_some() {
        return Ok(false);
    }
    Ok(repositories.unit_of_work.commit(changes).await?)
}
