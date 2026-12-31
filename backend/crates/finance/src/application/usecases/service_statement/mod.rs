#[cfg(test)]
pub(crate) mod fixtures;
pub mod get;
pub mod list;
pub mod preview;
pub mod register;
pub mod reverse;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::service_contract::service_tickets;
use crate::application::usecases::service_contract::tickets::{Refusal, bill};
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, conflict, load_labels};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_statement::{ServiceStatement, ServiceStatementItem};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const CREATE: &str = "service_statement:create";
pub const READ: &str = "service_statement:read";
pub const DELETE: &str = "service_statement:delete";

pub const CHANGED: &str = "O contrato mudou desde a prévia (preços, tickets ou medições), ou o total não bate. Confira as medições do contrato e refaça a prévia.";

pub fn changed() -> UseCaseError {
    conflict("statement_changed", CHANGED)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    pub ticket_id: Uuid,
    pub refusal: Refusal,
    pub scale_code: Option<String>,
    pub second_weighing_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Computed {
    pub items: Vec<ServiceStatementItem>,
    pub flags: Vec<Flag>,
    pub billable: Vec<Uuid>,
}

/// The tickets checked in the order of ADR 0034 D3 and billed by the contract's lines, as
/// preview and confirm both compute them.
pub async fn compute(
    repositories: &Repositories,
    ports: &Ports,
    contract: &ServiceContract,
    ids: &[Uuid],
) -> Result<Computed, UseCaseError> {
    let company_id = contract.company_id();
    let tickets = service_tickets(ports, company_id, ids).await?;
    let links = repositories
        .service_contracts
        .links_of_tickets(company_id, ids)
        .await?;
    let mut computed = Computed::default();
    for id in ids {
        let ticket = tickets.get(id);
        let link = links.iter().find(|link| link.ticket_id() == *id);
        match bill(contract, ticket, link)? {
            Ok(items) => {
                computed.items.extend(items);
                computed.billable.push(*id);
            }
            Err(refusal) => {
                let named = ticket.filter(|_| {
                    link.is_some_and(|link| link.service_contract_id() == contract.id())
                });
                computed.flags.push(Flag {
                    ticket_id: *id,
                    refusal,
                    scale_code: named.map(|ticket| ticket.scale_code.clone()),
                    second_weighing_at: named.map(|ticket| ticket.second_weighing_at),
                });
            }
        }
    }
    Ok(computed)
}

pub fn total_of(items: &[ServiceStatementItem]) -> Result<i64, DomainError> {
    crate::enterprise::entities::service_statement::total_of(items)
}

pub fn statement_json(statement: &ServiceStatement, title_id: Option<Uuid>) -> serde_json::Value {
    json!({
        "id": statement.id(),
        "company_id": statement.company_id(),
        "service_contract_id": statement.service_contract_id(),
        "issued_on": statement.issued_on(),
        "category_id": statement.category_id(),
        "total": statement.total(),
        "status": statement.status().as_str(),
        "reversed_at": statement.reversed_at(),
        "created_at": statement.created_at(),
        "title_id": title_id,
        "items": statement.items().iter().map(|item| json!({
            "ticket_id": item.ticket_id,
            "scale_code": item.scale_code,
            "second_weighing_at": item.second_weighing_at,
            "service_type": item.service_type.as_str(),
            "pricing": item.pricing.kind().as_str(),
            "price": item.pricing.price(),
            "base_moisture": item.pricing.base_moisture().map(|moisture| moisture.to_string()),
            "basis_weight_grams": item.basis_weight_grams,
            "measured_moisture": item.measured_moisture.map(|moisture| moisture.to_string()),
            "moisture_points": item.moisture_points.map(|points| points.to_string()),
            "value": item.value,
        })).collect::<Vec<_>>(),
    })
}

pub fn audited(
    actor: &Actor,
    action: &str,
    partner_id: Uuid,
    before: Option<(&ServiceStatement, Option<Uuid>)>,
    after: &ServiceStatement,
    title_id: Option<Uuid>,
) -> ActionPerformed {
    let performed = ActionPerformed::new(actor, action, "service_statement", after.id());
    let performed = match before {
        Some((before, title_id)) => performed.before(statement_json(before, title_id)),
        None => performed,
    };
    performed
        .after(statement_json(after, title_id))
        .subject_ids([partner_id])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementView {
    pub statement: ServiceStatement,
    pub partner_id: Uuid,
    pub title: Option<Title>,
    /// The receivable's live "Não cobrar" sum, for its status (#140 W-8 (a)).
    pub title_not_charged: i64,
    /// What a live encontro settled of the receivable.
    pub title_encontro: i64,
}

impl StatementView {
    pub fn received_amount(&self) -> i64 {
        self.title.as_ref().map(Title::settled).unwrap_or(0)
    }
}

pub async fn views(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    statements: Vec<ServiceStatement>,
) -> Result<(Vec<StatementView>, Labels), UseCaseError> {
    let mut contract_ids: Vec<Uuid> = statements
        .iter()
        .map(ServiceStatement::service_contract_id)
        .collect();
    contract_ids.sort();
    contract_ids.dedup();
    let contracts = repositories
        .service_contracts
        .find_any(company_id, &contract_ids)
        .await?;
    let mut label_ids = LabelIds::default();
    for statement in &statements {
        label_ids
            .titles
            .push(TitleOrigin::ServiceStatement(statement.id()));
    }
    let labels = load_labels(repositories, ports, company_id, label_ids).await?;
    let views = statements
        .into_iter()
        .filter_map(|statement| {
            let partner_id = contracts
                .iter()
                .find(|contract| contract.id() == statement.service_contract_id())?
                .partner_id();
            let title = labels.title_of(statement.id()).cloned();
            Some(StatementView {
                title_not_charged: title
                    .as_ref()
                    .map_or(0, |title| labels.not_charged_share(title.id(), None)),
                title_encontro: title
                    .as_ref()
                    .map_or(0, |title| labels.encontro_share(title.id(), None)),
                title,
                partner_id,
                statement,
            })
        })
        .collect();
    Ok((views, labels))
}
