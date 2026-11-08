pub mod get_file;
pub mod name_load;
pub mod remove;
pub mod send;
#[cfg(test)]
mod usecase_tests;

use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::READ;
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::partner_contract::PartnerContract;
use crate::enterprise::entities::partner_contract_attachment::{
    PartnerContractAttachment, position_of,
};

/// An attachment with what the answer needs besides its own fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerAttachmentView {
    pub attachment: PartnerContractAttachment,
    pub file_name: String,
    /// The load's ticket code, whether or not the load is still linked (ADR 0019, D1-2).
    pub withdrawal_ticket_scale_code: Option<String>,
    /// Whether the named load is still linked to this contract; `None` without a load.
    pub withdrawal_linked: Option<bool>,
    pub names: HashMap<Uuid, String>,
}

pub fn system_name(
    contract: &PartnerContract,
    all: &[PartnerContractAttachment],
    attachment: &PartnerContractAttachment,
) -> String {
    attachment.file_name(contract.number(), position_of(all, attachment.id()))
}

/// The views of every attachment of a contract, removed ones included, in the order sent. The
/// loads they name are looked up once each; their ticket codes in one batch.
pub async fn views_of(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: &PartnerContract,
    all: &[PartnerContractAttachment],
) -> Result<Vec<PartnerAttachmentView>, UseCaseError> {
    let mut load_ids: Vec<Uuid> = all
        .iter()
        .filter_map(PartnerContractAttachment::withdrawal_id)
        .collect();
    load_ids.sort();
    load_ids.dedup();
    let mut loads = HashMap::new();
    for id in load_ids {
        if let Some(withdrawal) = repositories.withdrawals.find(company_id, id).await? {
            loads.insert(id, withdrawal);
        }
    }
    let ticket_ids: Vec<Uuid> = loads
        .values()
        .filter_map(|withdrawal| withdrawal.ticket_id())
        .collect();
    let codes: HashMap<Uuid, String> = if ticket_ids.is_empty() {
        HashMap::new()
    } else {
        ports
            .tickets
            .find(company_id, &ticket_ids)
            .await?
            .into_iter()
            .map(|ticket| (ticket.id, ticket.scale_code))
            .collect()
    };
    let mut user_ids: Vec<Uuid> = all
        .iter()
        .flat_map(|attachment| {
            std::iter::once(attachment.file().uploaded_by())
                .chain(attachment.removal().map(|removal| removal.removed_by))
        })
        .collect();
    user_ids.sort();
    user_ids.dedup();
    let names = if user_ids.is_empty() {
        HashMap::new()
    } else {
        ports.members.names(company_id, &user_ids).await?
    };
    Ok(all
        .iter()
        .map(|attachment| {
            let load = attachment.withdrawal_id().and_then(|id| loads.get(&id));
            PartnerAttachmentView {
                file_name: system_name(contract, all, attachment),
                withdrawal_ticket_scale_code: load
                    .and_then(|withdrawal| withdrawal.ticket_id())
                    .and_then(|ticket| codes.get(&ticket))
                    .cloned(),
                withdrawal_linked: attachment
                    .withdrawal_id()
                    .map(|_| load.is_some_and(|w| w.partner_contract_id() == Some(contract.id()))),
                names: names.clone(),
                attachment: attachment.clone(),
            }
        })
        .collect())
}

pub async fn view_of(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    contract: &PartnerContract,
    attachment_id: Uuid,
) -> Result<PartnerAttachmentView, UseCaseError> {
    let all = repositories
        .partner_contract_attachments
        .of_contracts(company_id, &[contract.id()])
        .await?;
    views_of(repositories, ports, company_id, contract, &all)
        .await?
        .into_iter()
        .find(|view| view.attachment.id() == attachment_id)
        .ok_or(UseCaseError::NotFound("attachment"))
}

pub fn attachment_state(attachment: &PartnerContractAttachment, file_name: &str) -> Value {
    let file = attachment.file();
    let removal = attachment.removal();
    json!({
        "id": attachment.id(),
        "partner_contract_id": attachment.partner_contract_id(),
        "withdrawal_id": attachment.withdrawal_id(),
        "file_name": file_name,
        "kind": file.kind().as_str(),
        "content_type": file.content_type(),
        "size_bytes": file.size_bytes(),
        "sha256": file.sha256(),
        "uploaded_by": file.uploaded_by(),
        "uploaded_at": file.uploaded_at(),
        "removed_by": removal.map(|removal| removal.removed_by),
        "removed_at": removal.map(|removal| removal.removed_at),
    })
}

/// The audit record of an attachment (ADR 0019, Decision 9 and D2-2): readable with
/// `partner_contract:read`, about the contract's seller and buyer. Never the content or the key.
pub fn action(
    actor: &Actor,
    name: &str,
    contract: &PartnerContract,
    before: Option<Value>,
    after: Value,
    attachment_id: Uuid,
) -> ActionPerformed {
    let performed = ActionPerformed::new(actor, name, "partner_contract_attachment", attachment_id);
    let performed = match before {
        Some(before) => performed.before(before),
        None => performed,
    };
    performed
        .after(after)
        .read_permission(READ)
        .subject_ids(contract.subject_ids())
}

pub fn removal_action(
    actor: &Actor,
    contract: &PartnerContract,
    all: &[PartnerContractAttachment],
    before: &PartnerContractAttachment,
    after: &PartnerContractAttachment,
) -> ActionPerformed {
    let file_name = system_name(contract, all, before);
    action(
        actor,
        "finance.partner_contract_attachment.remove",
        contract,
        Some(attachment_state(before, &file_name)),
        attachment_state(after, &file_name),
        after.id(),
    )
}

pub async fn delete_objects(
    file_storage: &dyn shared_kernel::storage::FileStorage,
    attachment: &PartnerContractAttachment,
) {
    for key in attachment.file().keys() {
        if file_storage.delete(&key).await.is_err() {
            tracing::warn!(attachment_id = %attachment.id(), "could not delete a removed partner contract attachment's object");
        }
    }
}
