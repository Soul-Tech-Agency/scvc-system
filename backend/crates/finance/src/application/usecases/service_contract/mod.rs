pub mod attachment;
pub mod close;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod get;
pub mod link_list;
pub mod link_register;
pub mod link_remove;
pub mod list;
pub mod next_number;
pub mod register;
pub mod remove;
pub mod reopen;
pub mod suggestions;
pub mod tickets;
pub mod update;

use std::collections::HashMap;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::ticket_directory::ServiceTicketInfo;
use crate::application::repositories::traits::service_contract_repository::{
    CONTRACT_VERSION, NUMBER_KEY, WAIVER_CHECK, WAIVER_END_CHECK, WAIVER_START_CHECK,
};
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, conflict, invalid, load_labels, rule,
};
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::service_contract::{
    ServiceContract, WAIVER_BEFORE_PERIOD, WAIVER_DATE_MISSING, WAIVER_TOO_LATE,
};
use crate::enterprise::entities::service_statement::ServiceStatement;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::waiver_shortfall::ShortfallChargeStatus;

pub const READ: &str = "service_contract:read";
pub const CREATE: &str = "service_contract:create";
pub const UPDATE: &str = "service_contract:update";
pub const DELETE: &str = "service_contract:delete";

pub const IN_USE: &str = "Este contrato de serviço tem tickets vinculados ou medições (as estornadas também contam). Desvincule os tickets para trocar o cliente ou o produto. Para parar de usar o contrato, encerre-o.";
pub const BILLED: &str = "Este contrato de serviço já tem medição confirmada. Só dá para mudar o número, as observações, o fim do período e a quantidade estimada.";

pub const FLAGGED_LIMIT: usize = 1_000;
pub const TICKET_BATCH: usize = 500;

const PERSONAL_FIELDS: [&str; 1] = ["/notes"];

pub fn number_in_use(number: &ContractNumber) -> UseCaseError {
    conflict(
        "service_contract_number_in_use",
        &format!(
            "Já existe um contrato de serviço com o número {}.",
            number.as_str()
        ),
    )
}

pub fn in_use() -> UseCaseError {
    rule("service_contract_in_use", IN_USE)
}

pub fn in_use_on(field: &'static str) -> UseCaseError {
    in_use().on_field(field)
}

pub fn billed_on(field: &'static str) -> UseCaseError {
    rule("service_contract_billed", BILLED).on_field(field)
}

pub fn named(error: &RepositoryError, name: &str) -> bool {
    matches!(error, RepositoryError::Conflict(found)
        if found == name || found.strip_prefix("finance.") == Some(name) || name.strip_prefix("finance.") == Some(found.as_str()))
}

pub fn write_error(error: RepositoryError, typed: Option<&ContractNumber>) -> UseCaseError {
    if let Some(number) = typed
        && named(&error, NUMBER_KEY)
    {
        return number_in_use(number);
    }
    if named(&error, WAIVER_CHECK) {
        return invalid("delivery_until", WAIVER_DATE_MISSING);
    }
    if named(&error, WAIVER_START_CHECK) {
        return invalid("delivery_from", WAIVER_BEFORE_PERIOD);
    }
    if named(&error, WAIVER_END_CHECK) {
        return invalid("delivery_until", WAIVER_TOO_LATE);
    }
    error.into()
}

pub fn closed() -> UseCaseError {
    rule(
        "service_contract_closed",
        crate::enterprise::entities::service_contract::CLOSED,
    )
}

/// After a contract's version compare-and-swap failed: 404 when it is gone, 422 when it was
/// closed, otherwise the conflict as it came.
pub async fn explain(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
    open_only: bool,
    error: RepositoryError,
) -> UseCaseError {
    if !named(&error, CONTRACT_VERSION) {
        return error.into();
    }
    match repositories.service_contracts.find(company_id, id).await {
        Ok(None) => UseCaseError::NotFound("service_contract"),
        Ok(Some(contract)) if open_only && !contract.is_open() => closed(),
        Ok(Some(_)) => error.into(),
        Err(found) => found.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkView {
    pub link: crate::enterprise::entities::service_ticket_link::ServiceTicketLink,
    pub ticket: Option<ServiceTicketInfo>,
    pub changed_after_billing: bool,
}

pub fn stale() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict(CONTRACT_VERSION.to_string()))
}

pub async fn find_contract(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
) -> Result<ServiceContract, UseCaseError> {
    repositories
        .service_contracts
        .find(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("service_contract"))
}

pub fn check_version(contract: &ServiceContract, version: i64) -> Result<(), UseCaseError> {
    if contract.version() != version {
        return Err(stale());
    }
    Ok(())
}

pub fn contract_json(contract: &ServiceContract) -> serde_json::Value {
    let payment = contract.payment();
    json!({
        "id": contract.id(),
        "company_id": contract.company_id(),
        "number": contract.number().as_str(),
        "partner_id": contract.partner_id(),
        "product_id": contract.product_id(),
        "harvest_id": contract.harvest_id(),
        "estimated_quantity": contract.estimated_quantity(),
        "billing_basis": contract.billing_basis().as_str(),
        "payment_modality": payment.modality().as_str(),
        "payment_term_days": payment.term_days(),
        "payment_due_on": payment.due_on(),
        "delivery_from": contract.delivery_from(),
        "delivery_until": contract.delivery_until(),
        "notes": contract.notes(),
        "lines": contract.lines().iter().map(|line| json!({
            "service_type": line.service_type().as_str(),
            "pricing": line.pricing().kind().as_str(),
            "price": line.pricing().price(),
            "base_moisture": line.pricing().base_moisture().map(|moisture| moisture.to_string()),
        })).collect::<Vec<_>>(),
        "closed_at": contract.closed_at(),
        "created_at": contract.created_at(),
        "deleted_at": contract.deleted_at(),
    })
}

pub fn audited(
    actor: &Actor,
    action: &str,
    before: Option<&ServiceContract>,
    after: &ServiceContract,
) -> ActionPerformed {
    let mut subjects = vec![after.partner_id()];
    if let Some(before) = before
        && before.partner_id() != after.partner_id()
    {
        subjects.push(before.partner_id());
    }
    let performed = ActionPerformed::new(actor, action, "service_contract", after.id());
    let performed = match before {
        Some(before) => performed.before(contract_json(before)),
        None => performed,
    };
    performed
        .after(contract_json(after))
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids(subjects)
}

pub fn basis_grams(contract: &ServiceContract, ticket: &ServiceTicketInfo) -> Option<i64> {
    use crate::enterprise::value_objects::billing_basis::BillingBasis;
    let grams = match contract.billing_basis() {
        BillingBasis::NetBeforeDiscounts => Some(i64::from(ticket.net_weight_kg) * 1_000),
        BillingBasis::FinalAfterDiscounts => ticket.final_weight_grams,
    };
    grams.filter(|grams| *grams > 0)
}

pub fn changed_after_billing(
    contract: &ServiceContract,
    ticket: Option<&ServiceTicketInfo>,
    billed_grams: i64,
) -> bool {
    use crate::application::ports::ticket_directory::TicketStockStatus;
    match ticket {
        None => true,
        Some(ticket) => {
            ticket.stock_status != TicketStockStatus::Posted
                || basis_grams(contract, ticket) != Some(billed_grams)
        }
    }
}

pub async fn service_tickets(
    ports: &Ports,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, ServiceTicketInfo>, UseCaseError> {
    let mut found = HashMap::new();
    for batch in ids.chunks(TICKET_BATCH) {
        for ticket in ports.tickets.service_tickets(company_id, batch).await? {
            found.insert(ticket.id, ticket);
        }
    }
    Ok(found)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ServiceFigures {
    pub billed_grams: i64,
    pub billed_amount: i64,
    pub received: i64,
    /// The part of `received` settled by an encontro de contas.
    pub received_by_encontro: i64,
    pub open: i64,
    pub progress: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlaggedTicket {
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub statement_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Flagged {
    pub tickets: Vec<FlaggedTicket>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceContractView {
    pub contract: ServiceContract,
    pub figures: ServiceFigures,
    pub signed: bool,
    pub attachments: Option<Vec<ContractAttachment>>,
    pub flagged: Option<Flagged>,
    pub waiver: Option<ContractWaiver>,
}

/// The contract's withdrawal fee waiver (ADR 0034 D15.1, D15.5), in grams: `remaining` is
/// `measured − waived`, signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContractWaiver {
    pub measured: i64,
    pub waived: i64,
    pub until: NaiveDate,
    pub pending_charges: usize,
}

impl ContractWaiver {
    pub fn remaining(&self) -> i64 {
        self.measured.saturating_sub(self.waived)
    }
}

fn figures_of(
    contract: &ServiceContract,
    statements: &[&ServiceStatement],
    labels: &Labels,
) -> ServiceFigures {
    let billed_grams = statements.iter().fold(0_i64, |sum, statement| {
        sum.saturating_add(statement.billed_grams())
    });
    let billed_amount = statements.iter().fold(0_i64, |sum, statement| {
        sum.saturating_add(statement.total())
    });
    let received = statements.iter().fold(0_i64, |sum, statement| {
        sum.saturating_add(
            labels
                .title_of(statement.id())
                .map(|title| title.settled())
                .unwrap_or(0),
        )
    });
    let received_by_encontro = statements.iter().fold(0_i64, |sum, statement| {
        sum.saturating_add(
            labels
                .title_of(statement.id())
                .map(|title| labels.encontro_share(title.id(), None))
                .unwrap_or(0),
        )
    });
    ServiceFigures {
        received_by_encontro,
        billed_grams,
        billed_amount,
        received,
        open: billed_amount.saturating_sub(received),
        progress: contract
            .estimated_quantity()
            .filter(|estimate| *estimate > 0)
            .map(|estimate| (Decimal::from(billed_grams) / Decimal::from(estimate)).round_dp(4)),
    }
}

async fn flagged_of(
    repositories: &Repositories,
    ports: &Ports,
    contract: &ServiceContract,
    statements: &[&ServiceStatement],
) -> Result<Flagged, UseCaseError> {
    let mut links = repositories
        .service_contracts
        .first_links(
            contract.company_id(),
            contract.id(),
            true,
            FLAGGED_LIMIT + 1,
        )
        .await?;
    let truncated = links.len() > FLAGGED_LIMIT;
    links.truncate(FLAGGED_LIMIT);
    let ids: Vec<Uuid> = links.iter().map(|link| link.ticket_id()).collect();
    let tickets = service_tickets(ports, contract.company_id(), &ids).await?;
    let mut flagged = Vec::new();
    for link in &links {
        let Some(statement_id) = link.statement_id() else {
            continue;
        };
        let Some(item) = statements
            .iter()
            .find(|statement| statement.id() == statement_id)
            .and_then(|statement| {
                statement
                    .items()
                    .iter()
                    .find(|item| item.ticket_id == link.ticket_id())
            })
        else {
            continue;
        };
        if changed_after_billing(
            contract,
            tickets.get(&link.ticket_id()),
            item.basis_weight_grams,
        ) {
            flagged.push(FlaggedTicket {
                ticket_id: link.ticket_id(),
                scale_code: item.scale_code.clone(),
                statement_id,
            });
        }
    }
    Ok(Flagged {
        tickets: flagged,
        truncated,
    })
}

pub async fn views(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contracts: Vec<ServiceContract>,
    detailed: bool,
) -> Result<(Vec<ServiceContractView>, Labels), UseCaseError> {
    let ids: Vec<Uuid> = contracts.iter().map(ServiceContract::id).collect();
    let statements = repositories
        .service_contracts
        .confirmed_statements(company_id, &ids)
        .await?;
    let attachments = repositories
        .service_contract_attachments
        .of_contracts(company_id, &ids)
        .await?;
    let mut label_ids = LabelIds::default();
    for contract in &contracts {
        label_ids.partners.push(contract.partner_id());
        label_ids.products.push(contract.product_id());
        label_ids.harvests.push(contract.harvest_id());
    }
    for statement in &statements {
        label_ids
            .titles
            .push(TitleOrigin::ServiceStatement(statement.id()));
    }
    if detailed {
        for attachment in &attachments {
            label_ids.members.push(attachment.uploaded_by());
            label_ids
                .members
                .extend(attachment.removal().map(|removal| removal.removed_by));
        }
    }
    let labels = load_labels(repositories, ports, company_id, label_ids).await?;
    let (amounts, charges) = if detailed {
        (
            repositories
                .service_contracts
                .waiver_amounts(company_id, &ids)
                .await?,
            repositories
                .service_contracts
                .shortfall_charges(company_id, &ids)
                .await?,
        )
    } else {
        (HashMap::new(), Vec::new())
    };
    let mut views = Vec::with_capacity(contracts.len());
    for contract in contracts {
        let own: Vec<&ServiceStatement> = statements
            .iter()
            .filter(|statement| statement.service_contract_id() == contract.id())
            .collect();
        let own_attachments: Vec<ContractAttachment> = attachments
            .iter()
            .filter(|attachment| attachment.contract_id() == contract.id())
            .cloned()
            .collect();
        let flagged = if detailed {
            Some(flagged_of(repositories, ports, &contract, &own).await?)
        } else {
            None
        };
        views.push(ServiceContractView {
            figures: figures_of(&contract, &own, &labels),
            signed: own_attachments
                .iter()
                .any(|attachment| !attachment.is_removed()),
            attachments: detailed.then_some(own_attachments),
            flagged,
            waiver: detailed.then(|| {
                let amounts = amounts.get(&contract.id()).copied().unwrap_or_default();
                ContractWaiver {
                    measured: amounts.measured,
                    waived: amounts.waived,
                    until: contract.waiver_window_until(),
                    pending_charges: charges
                        .iter()
                        .filter(|charge| {
                            charge.service_contract_id() == contract.id()
                                && charge.status() == ShortfallChargeStatus::Pending
                        })
                        .count(),
                }
            }),
            contract,
        });
    }
    Ok((views, labels))
}

pub async fn view_one(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: ServiceContract,
) -> Result<(ServiceContractView, Labels), UseCaseError> {
    let (mut views, labels) = views(repositories, ports, company_id, vec![contract], true).await?;
    let view = views
        .pop()
        .ok_or(UseCaseError::NotFound("service_contract"))?;
    Ok((view, labels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::DomainError;

    #[test]
    fn an_old_waiver_check_points_to_the_period_never_to_the_waiver_fields() {
        for (constraint, field) in [
            (WAIVER_CHECK, "delivery_until"),
            (WAIVER_START_CHECK, "delivery_from"),
            (WAIVER_END_CHECK, "delivery_until"),
        ] {
            let error = write_error(RepositoryError::Conflict(constraint.to_owned()), None);
            assert!(
                matches!(
                    &error,
                    UseCaseError::Domain(DomainError::Invalid { field: found, .. }) if *found == field
                ),
                "{constraint}: {error:?}"
            );
        }
    }
}
