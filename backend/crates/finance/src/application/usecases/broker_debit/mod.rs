pub mod charge;
pub mod confirm;
#[cfg(test)]
mod decision_tests;
pub mod decline;
pub mod get;
pub mod list;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::commission_repository::{
    BrokerDebitFilter, BrokerDebitLine,
};
use crate::application::usecases::brokerage::{Book, books_of};
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, conflict, load_labels, page, reads_reasons,
    require_on_screen,
};
use crate::enterprise::entities::broker_debit::BrokerDebit;
use crate::enterprise::value_objects::broker_debit::BrokerDebitStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Off until the release after the one that reads a confirmed debit: until then no debit is listed,
/// found, confirmed or declined.
pub const BROKER_DEBIT_ACTIVE: bool = false;

const ON_SCREEN: &str = "Só uma pessoa, na tela, confirma ou recusa a devolução do corretor.";

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.caller().require_user()?;
    actor.require("commission:read")?;
    actor.require("title:read")
}

/// Who decides about a debit: a person who reads it, never a key nor the assistant.
fn authorize_decision(actor: &Actor) -> Result<Uuid, UseCaseError> {
    let user_id = require_on_screen(actor, "commission:read", ON_SCREEN)?;
    actor.require("title:read")?;
    Ok(user_id)
}

fn changed() -> UseCaseError {
    conflict(
        "broker_debit_changed",
        "Esta proposta mudou. Confira antes de decidir.",
    )
}

async fn line(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<BrokerDebitLine, UseCaseError> {
    let filter = BrokerDebitFilter {
        proposal_id: Some(id),
        ..BrokerDebitFilter::default()
    };
    repositories
        .commissions
        .list_broker_debits(actor.company_id(), &filter, &page(None, None)?)
        .await?
        .items
        .pop()
        .ok_or(UseCaseError::NotFound("broker_debit"))
}

/// A debit nobody decided yet, as the person saw it at `version`, with the book it is in.
async fn waiting(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
    version: i64,
) -> Result<(BrokerDebitLine, BrokerDebit, Book), UseCaseError> {
    let line = line(repositories, actor, id).await?;
    let company_id = actor.company_id();
    let brokerage_id = repositories
        .commissions
        .brokerage_of_debit(company_id, id)
        .await?;
    let book = books_of(repositories, company_id, brokerage_id.as_slice())
        .await?
        .pop()
        .ok_or(UseCaseError::NotFound("broker_debit"))?;
    let debit = book.debit(id).cloned().ok_or_else(changed)?;
    let seen = line.events.last().map_or(0, |event| event.seq);
    let same = seen == debit.seq && i64::from(seen) + 1 == version;
    if !same || line.status != BrokerDebitStatus::Waiting {
        return Err(changed());
    }
    Ok((line, debit, book))
}

/// The record of a decision, about the broker.
fn decision(
    actor: &Actor,
    name: &'static str,
    broker_id: Uuid,
    after: serde_json::Value,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, "partner", broker_id)
        .after(after)
        .read_permission("commission:read")
        .subject_ids([broker_id])
}

async fn with_labels(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    lines: &mut [BrokerDebitLine],
) -> Result<Labels, UseCaseError> {
    let sees_reasons = reads_reasons(actor);
    let mut ids = LabelIds::default();
    for line in lines {
        ids.partners.push(line.broker_id);
        ids.contracts.push(line.contract_id);
        ids.titles.push(TitleOrigin::BrokerDebit(line.proposal_id));
        for event in &mut line.events {
            ids.members.extend(event.created_by);
            if !sees_reasons {
                event.reason = None;
            }
        }
    }
    load_labels(repositories, ports, actor.company_id(), ids).await
}
