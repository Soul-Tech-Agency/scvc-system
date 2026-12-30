//! Which load a payment of a fixation's bill was for. The bill is shared by the loads the fixation
//! priced, and nothing stored says it: the person who reverses the payment does.

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::commercial::{add_reversals, fixation_titles, release_fixation_items, reversed_amounts};
use super::reversal::{asked_by, reversals_json};
use super::{Repositories, invalid};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::sale::{Sale, SaleItem};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const LOAD_FIELD: &str = "load_sale_id";
const CHOOSE_LOAD: &str = "Este valor pode ser de mais de uma carga, e uma delas foi desfeita. Na conta a receber, escolha de qual carga ele é.";
const NOT_A_LOAD: &str =
    "Esta carga não está mais nesta conta. Recarregue a página e escolha de novo.";

/// What the act that reverses a payment says about the load it was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaidLoad {
    /// A person's: refused without a load when there is more than one.
    Named(Option<Uuid>),
    /// Nobody to ask, or another payment comes next: no load leaves its contract.
    Unasked,
}

/// A load a payment of the bill may have been for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentLoad {
    pub sale_id: Uuid,
    pub sold_on: NaiveDate,
    pub quantity: i64,
    pub value: i64,
    /// Its exit was reversed, and it is still in the contract because of the payment.
    pub undone: bool,
}

fn priced_by(sale: &Sale, fixation_id: Uuid) -> impl Iterator<Item = &SaleItem> {
    sale.fixation_items()
        .filter(move |item| item.fixation_id() == Some(fixation_id))
}

async fn sales_priced_by(
    repositories: &Repositories,
    company_id: Uuid,
    fixation_id: Uuid,
) -> Result<Vec<Sale>, UseCaseError> {
    let Some(fixation) = repositories.fixations.find(company_id, fixation_id).await? else {
        return Ok(Vec::new());
    };
    let mut sales = repositories
        .sales
        .of_contract(company_id, fixation.contract_id())
        .await?;
    sales.retain(|sale| {
        sale.status() != CommercialStatus::Canceled && priced_by(sale, fixation_id).next().is_some()
    });
    Ok(sales)
}

fn waits(sale: &Sale) -> bool {
    sale.status() == CommercialStatus::Reverted
}

/// An undone load waits in the bill for its payment to be reversed: reversing one only to register
/// another would leave the load charged, with nothing left to take it out. Answers whether every
/// load there waits, and `None` when none does.
pub async fn undone_load_waits(
    repositories: &Repositories,
    title: &Title,
) -> Result<Option<bool>, UseCaseError> {
    let TitleOrigin::Fixation(fixation_id) = title.origin() else {
        return Ok(None);
    };
    let sales = sales_priced_by(repositories, title.company_id(), fixation_id).await?;
    let undone = sales.iter().filter(|sale| waits(sale)).count();
    Ok((undone > 0).then_some(undone == sales.len()))
}

/// The loads to choose from when a payment of this fixation's bill is reversed: none while no undone
/// load waits in the bill, or when only one load is there.
pub async fn loads_to_choose(
    repositories: &Repositories,
    company_id: Uuid,
    fixation_id: Uuid,
) -> Result<Vec<PaymentLoad>, UseCaseError> {
    let sales = sales_priced_by(repositories, company_id, fixation_id).await?;
    if sales.len() < 2 || !sales.iter().any(waits) {
        return Ok(Vec::new());
    }
    Ok(sales
        .iter()
        .map(|sale| PaymentLoad {
            sale_id: sale.id(),
            sold_on: sale.sold_on(),
            quantity: priced_by(sale, fixation_id).map(SaleItem::quantity).sum(),
            value: priced_by(sale, fixation_id)
                .filter_map(SaleItem::value)
                .sum(),
            undone: waits(sale),
        })
        .collect())
}

/// Takes out of the bill the undone load the reversed payment was for, or every undone one when no
/// payment is left, and answers their parts. A load whose value is still partly paid stays until
/// its other payments are reversed: the bill that keeps it is written as it is, so that of two
/// payments reversed at once, each on another bill of the load, one is refused and read again.
pub async fn release_paid_loads(
    repositories: &Repositories,
    actor: &Actor,
    company_id: Uuid,
    fixation_id: Uuid,
    title_id: Uuid,
    load: Option<Uuid>,
    changes: &mut Changes,
) -> Result<Vec<Uuid>, UseCaseError> {
    let sales = sales_priced_by(repositories, company_id, fixation_id).await?;
    if load.is_some_and(|id| !sales.iter().any(|sale| sale.id() == id)) {
        return Err(invalid(LOAD_FIELD, NOT_A_LOAD));
    }
    if !sales.iter().any(waits) {
        return Ok(Vec::new());
    }
    let chosen = match (load, sales.as_slice()) {
        (Some(id), _) => id,
        (None, [only]) => only.id(),
        (None, _) => return Err(invalid(LOAD_FIELD, CHOOSE_LOAD)),
    };
    let reversed = reversed_amounts(repositories, company_id, &[title_id])
        .await?
        .remove(&title_id)
        .unwrap_or_default();
    let paid = changes
        .titles
        .iter()
        .map(Stored::entity)
        .any(|title| title.id() == title_id && title.settled() > reversed);

    let mut parts = Vec::new();
    for sale in sales
        .iter()
        .filter(|sale| waits(sale) && (!paid || sale.id() == chosen))
    {
        let Some(part) = priced_by(sale, fixation_id).find_map(SaleItem::allocation_id) else {
            continue;
        };
        let mut titles = fixation_titles(repositories, company_id, sale).await?;
        for (title, _) in titles.values_mut() {
            let changed = changes
                .titles
                .iter()
                .find(|one| one.entity().id() == title.id());
            if let Some(changed) = changed {
                *title = changed.entity().clone();
            }
        }
        let mut released = Changes::default();
        let cause = asked_by(actor, ReversalReason::SaleCanceled);
        let items = sale.allocation_items(part);
        if let Err(kept_by) =
            release_fixation_items(items, sale.id(), &titles, cause, &mut released)
        {
            let written = changes
                .titles
                .iter()
                .any(|one| one.entity().id() == kept_by);
            changes.titles.extend(
                titles
                    .into_values()
                    .map(|(title, _)| title)
                    .filter(|title| !written && title.id() == kept_by)
                    .map(Stored::Changed),
            );
            continue;
        }
        changes.titles.retain(|title| {
            let id = title.entity().id();
            !released.titles.iter().any(|one| one.entity().id() == id)
        });
        let mut action = ActionPerformed::new(actor, "finance.title.reverse", "title", title_id)
            .after(json!({ "reversals": reversals_json(&released) }))
            .subject_ids(sale.buyer_id());
        action.company_id = Some(company_id);
        changes.actions.push(action);
        add_reversals(released, changes);
        parts.push(part);
    }
    Ok(parts)
}
