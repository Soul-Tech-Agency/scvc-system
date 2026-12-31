use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use uuid::Uuid;

use super::reallocation::{LineRequest, Target, reallocate};
use super::sale_json;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{books_json, write_books};
use crate::application::usecases::contract::figures::views;
use crate::application::usecases::reversal::reversals_json;
use crate::application::usecases::{Ports, Repositories, period_lock};
use crate::enterprise::entities::sale::{RemainderPricing, Sale};
use crate::enterprise::value_objects::allocation::AllocationChange;
use crate::enterprise::value_objects::contract_kind::ContractKind;

/// A load of the company's stock goes by itself to its buyer's only contract (#159). While `false`
/// every load waits for a person, as before.
pub const LOAD_TO_CONTRACT_ACTIVE: bool = false;

const MOST_CONTRACTS: u32 = 100;

/// What saves a sale being born in its buyer's only contract, as the split by hand would, or nothing
/// when a person has to choose. A refusal of the split never holds the load: it is born without the
/// contract.
pub async fn into_only_contract(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: &Sale,
) -> Result<Option<Changes>, UseCaseError> {
    let Some(contract_id) = only_contract(repositories, sale).await? else {
        return Ok(None);
    };
    match allocate(repositories, ports, actor, sale, contract_id).await {
        Err(error @ (UseCaseError::Repository(_) | UseCaseError::Gateway { .. })) => Err(error),
        Err(refusal) => {
            tracing::info!(%refusal, sale_id = %sale.id(), "the load waits for a person");
            Ok(None)
        }
        allocated => allocated,
    }
}

/// The one contract with something left that takes the whole load on its day. A contract whose
/// missing part was tolerated is complete, and one by value has nothing to compare the load with.
async fn only_contract(
    repositories: &Repositories,
    sale: &Sale,
) -> Result<Option<Uuid>, UseCaseError> {
    let (Some(buyer_id), Some(harvest_id)) = (sale.buyer_id(), sale.harvest_id()) else {
        return Ok(None);
    };
    let company_id = sale.company_id();
    let open = repositories
        .contracts
        .list(
            company_id,
            &ContractFilter {
                kind: Some(ContractKind::Sale),
                partner_id: Some(buyer_id),
                product_id: Some(sale.product_id()),
                harvest_id: Some(harvest_id),
                open: Some(true),
                ..ContractFilter::default()
            },
            &PageRequest::new(Some(1), Some(MOST_CONTRACTS))?,
        )
        .await?;
    if open.total > i64::from(MOST_CONTRACTS)
        || open
            .items
            .iter()
            .any(|contract| contract.quantity().is_none())
    {
        return Ok(None);
    }
    let mut unfinished = views(repositories, company_id, open.items)
        .await?
        .into_iter()
        .filter(|view| {
            !view.figures.complete && !view.within_tolerance && view.tolerated.is_none()
        });
    let (Some(only), None) = (unfinished.next(), unfinished.next()) else {
        return Ok(None);
    };
    let contract = only.contract;
    if only.figures.missing < Some(sale.quantity())
        || sale.sold_on() < contract.delivery_from()
        || sale.sold_on() > contract.delivery_until()
    {
        return Ok(None);
    }
    if let Some(ticket_id) = sale.ticket_id()
        && repositories
            .sales
            .decided_on_ticket(company_id, ticket_id, buyer_id)
            .await?
    {
        return Ok(None);
    }
    Ok(Some(contract.id()))
}

async fn allocate(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    sale: &Sale,
    contract_id: Uuid,
) -> Result<Option<Changes>, UseCaseError> {
    let Some(done) = reallocate(
        repositories,
        ports,
        actor,
        sale,
        sale.clone(),
        Target {
            lines: &[LineRequest {
                contract_id,
                quantity: sale.quantity(),
            }],
            remainder: RemainderPricing::Unpriced,
            confirm_over_contract: false,
            due_on: None,
            paths: false,
            change: AllocationChange::replaced(actor.user_id()),
        },
    )
    .await?
    else {
        return Ok(None);
    };
    let people = repositories
        .contracts
        .people(actor.company_id(), &[contract_id])
        .await?;
    let mut changes = done.changes;
    changes.actions.push(
        ActionPerformed::new(actor, "finance.sale.allocations.set", "sale", sale.id())
            .before(sale_json(sale))
            .after(json!({
                "sale": sale_json(&done.sale),
                "automatic": true,
                "created_title_ids": done.created_title_ids,
                "commissions": books_json(&done.books),
                "reversals": reversals_json(&changes),
            }))
            .read_permission("sale:read")
            .subject_ids(people),
    );
    changes.sales = vec![Stored::New(done.sale)];
    write_books(&done.books, &mut changes);
    period_lock::check(repositories, &changes).await?;
    Ok(Some(changes))
}
