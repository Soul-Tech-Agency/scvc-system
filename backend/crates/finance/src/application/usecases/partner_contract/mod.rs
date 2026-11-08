pub mod attachment;
pub mod close;
pub mod eligible_sellers;
pub mod get;
pub mod linkable;
pub mod list;
pub mod next_number;
pub mod register;
pub mod remove;
pub mod reopen;
pub mod seller_balance;
pub mod sellers;
pub mod update;

#[cfg(test)]
pub(crate) mod fixtures;

use std::collections::HashMap;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::partner_contract_repository::PartnerContractLoad;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, conflict, load_labels, rule,
};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::value_objects::contract_number::ContractNumber;

pub const READ: &str = "partner_contract:read";
pub const CREATE: &str = "partner_contract:create";
pub const UPDATE: &str = "partner_contract:update";

pub const NOT_SHAREHOLDER: &str = "Só um sócio cadastrado nas configurações pode ser o vendedor.";
pub const HAS_LOADS: &str =
    "Este contrato tem cargas ligadas. Encerre o contrato em vez de remover.";

const PERSONAL_FIELDS: [&str; 3] = ["/notes", "/price_per_sack", "/quantity"];

pub fn require_member(actor: &Actor, permission: &'static str) -> Result<(), UseCaseError> {
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden(permission));
    }
    actor.require(permission)
}

pub fn require_any(actor: &Actor, permissions: &[&'static str]) -> Result<(), UseCaseError> {
    let first = permissions.first().copied().unwrap_or(CREATE);
    if actor.caller().assistant_connection_id().is_some()
        || !permissions.iter().any(|permission| actor.has(permission))
    {
        return Err(UseCaseError::Forbidden(first));
    }
    Ok(())
}

pub fn number_in_use(number: &ContractNumber) -> UseCaseError {
    conflict(
        "partner_contract_number_in_use",
        &format!(
            "Já existe um contrato de sócio com o número {}.",
            number.as_str()
        ),
    )
}

pub fn not_shareholder() -> UseCaseError {
    UseCaseError::Domain(shared_kernel::DomainError::Rule {
        code: "partner_contract_seller_not_shareholder",
        message: NOT_SHAREHOLDER.to_string(),
    })
}

pub fn has_loads() -> UseCaseError {
    rule("partner_contract_has_loads", HAS_LOADS)
}

pub fn is_conflict_on(error: &RepositoryError, table: &str) -> bool {
    matches!(error, RepositoryError::Conflict(name) if name == &format!("finance.{table}"))
}

pub async fn ensure_number_free(
    repositories: &Repositories,
    company_id: Uuid,
    number: &ContractNumber,
    except: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if repositories
        .partner_contracts
        .number_taken(company_id, number, except)
        .await?
    {
        return Err(number_in_use(number));
    }
    Ok(())
}

pub async fn is_eligible_seller(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    seller_id: Uuid,
) -> Result<bool, UseCaseError> {
    let settings = repositories.settings.get(company_id).await?;
    if !settings.shareholder_ids().contains(&seller_id) {
        return Ok(false);
    }
    ports.partners.exists(company_id, seller_id).await
}

pub async fn find_contract(
    repositories: &Repositories,
    company_id: Uuid,
    id: Uuid,
) -> Result<PartnerContract, UseCaseError> {
    repositories
        .partner_contracts
        .find(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("partner_contract"))
}

pub fn check_version(contract: &PartnerContract, version: i64) -> Result<(), UseCaseError> {
    if contract.version() != version {
        return Err(UseCaseError::Repository(RepositoryError::Conflict(
            "finance.partner_contracts".to_string(),
        )));
    }
    Ok(())
}

pub fn contract_json(contract: &PartnerContract) -> serde_json::Value {
    json!({
        "id": contract.id(),
        "company_id": contract.company_id(),
        "number": contract.number().as_str(),
        "seller_id": contract.seller_id(),
        "buyer_id": contract.buyer_id(),
        "product_id": contract.product_id(),
        "harvest_id": contract.harvest_id(),
        "quantity": contract.quantity(),
        "price_per_sack": contract.price_per_sack(),
        "delivery_from": contract.delivery_from(),
        "delivery_until": contract.delivery_until(),
        "notes": contract.notes(),
        "closed_at": contract.closed().map(|stamp| stamp.at),
        "closed_by": contract.closed().map(|stamp| stamp.by),
        "removed_at": contract.removed().map(|stamp| stamp.at),
        "removed_by": contract.removed().map(|stamp| stamp.by),
        "created_at": contract.created().at,
        "created_by": contract.created().by,
    })
}

pub fn audited(
    actor: &Actor,
    action: &str,
    before: Option<&PartnerContract>,
    after: &PartnerContract,
) -> ActionPerformed {
    let mut subjects = after.subject_ids();
    if let Some(before) = before {
        subjects.extend(before.subject_ids());
    }
    subjects.sort();
    subjects.dedup();
    let performed = ActionPerformed::new(actor, action, "partner_contract", after.id());
    let performed = match before {
        Some(before) => performed.before(contract_json(before)),
        None => performed,
    };
    performed
        .after(contract_json(after))
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids(subjects)
        .read_permission(READ)
}

pub fn changed(
    actor: &Actor,
    action: &str,
    before: &PartnerContract,
    after: &PartnerContract,
) -> Changes {
    let mut changes = Changes::audited(audited(actor, action, Some(before), after));
    changes
        .partner_contracts
        .push(Stored::Changed(after.clone()));
    changes
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerContractView {
    pub contract: PartnerContract,
    pub delivered: i64,
    pub seller_is_shareholder: bool,
    pub loads: Option<Vec<PartnerContractLoad>>,
    /// Every attachment, removed ones included, in the order sent; with `loads`, not in lists.
    pub attachments: Option<Vec<attachment::PartnerAttachmentView>>,
}

impl PartnerContractView {
    pub fn to_deliver(&self) -> i64 {
        self.contract
            .quantity()
            .saturating_sub(self.delivered)
            .max(0)
    }

    pub fn over_delivered(&self) -> i64 {
        self.delivered
            .saturating_sub(self.contract.quantity())
            .max(0)
    }
}

pub struct Viewed {
    pub views: Vec<PartnerContractView>,
    pub labels: Labels,
}

pub async fn views(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contracts: Vec<PartnerContract>,
    with_loads: bool,
) -> Result<Viewed, UseCaseError> {
    let ids: Vec<Uuid> = contracts.iter().map(PartnerContract::id).collect();
    let delivered: HashMap<Uuid, i64> = repositories
        .partner_contracts
        .delivered(company_id, &ids)
        .await?;
    let shareholders = repositories.settings.get(company_id).await?;
    let mut label_ids = LabelIds::default();
    let mut views = Vec::with_capacity(contracts.len());
    for contract in contracts {
        label_ids.partners.push(contract.seller_id());
        label_ids.partners.push(contract.buyer_id());
        label_ids.products.push(contract.product_id());
        label_ids.harvests.push(contract.harvest_id());
        let loads = if with_loads {
            let loads = repositories
                .partner_contracts
                .loads(company_id, contract.id())
                .await?;
            for load in &loads {
                label_ids.tickets.extend(load.ticket_id);
                label_ids.harvests.extend(load.harvest_id);
            }
            Some(loads)
        } else {
            None
        };
        let attachments = if with_loads {
            let all = repositories
                .partner_contract_attachments
                .of_contracts(company_id, &[contract.id()])
                .await?;
            Some(attachment::views_of(repositories, ports, company_id, &contract, &all).await?)
        } else {
            None
        };
        views.push(PartnerContractView {
            attachments,
            delivered: delivered.get(&contract.id()).copied().unwrap_or(0),
            seller_is_shareholder: shareholders
                .shareholder_ids()
                .contains(&contract.seller_id()),
            loads,
            contract,
        });
    }
    let labels = load_labels(repositories, ports, company_id, label_ids).await?;
    Ok(Viewed { views, labels })
}

pub async fn view_one(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: PartnerContract,
) -> Result<(PartnerContractView, Labels), UseCaseError> {
    let mut viewed = views(repositories, ports, company_id, vec![contract], true).await?;
    let view = viewed
        .views
        .pop()
        .ok_or(UseCaseError::NotFound("partner_contract"))?;
    Ok((view, viewed.labels))
}
