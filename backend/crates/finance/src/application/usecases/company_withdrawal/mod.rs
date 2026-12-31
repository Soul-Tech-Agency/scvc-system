pub mod list;
#[cfg(test)]
mod tests;
pub mod update;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::company_withdrawal_repository::CompanyWithdrawalGroup;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, load_labels, require_partners,
};
use crate::enterprise::entities::company_withdrawal::{CompanyWithdrawal, WithdrawalAnswer};
use crate::enterprise::value_objects::money::value_of;

/// What was typed about the grain that left, as it came in the request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypedAnswer {
    pub purpose: Option<String>,
    pub reason: Option<String>,
    pub recipient_id: Option<Uuid>,
}

impl TypedAnswer {
    pub async fn check(
        &self,
        actor: &Actor,
        ports: &Ports,
    ) -> Result<WithdrawalAnswer, UseCaseError> {
        let answer = WithdrawalAnswer::new(
            self.purpose.as_deref(),
            self.reason.as_deref(),
            self.recipient_id,
            actor.user_id(),
        )?;
        require_partners(ports, actor.company_id(), self.recipient_id.as_slice()).await?;
        Ok(answer)
    }
}

pub fn company_withdrawal_json(withdrawal: &CompanyWithdrawal) -> serde_json::Value {
    let answer = withdrawal.answer.as_ref();
    json!({
        "id": withdrawal.id,
        "company_id": withdrawal.company_id,
        "movement_id": withdrawal.movement_id,
        "ticket_id": withdrawal.ticket_id,
        "product_id": withdrawal.product_id,
        "harvest_id": withdrawal.harvest_id,
        "quantity": withdrawal.quantity,
        "withdrawn_on": withdrawal.withdrawn_on,
        "status": withdrawal.status.as_str(),
        "purpose": answer.map(|answer| answer.purpose.as_str()),
        "reason": answer.map(|answer| answer.reason.as_str()),
        "recipient_id": recipient(withdrawal),
        "answered_by": answer.and_then(|answer| answer.answered_by),
        "answered_at": answer.map(|answer| answer.answered_at),
        "created_at": withdrawal.created_at,
    })
}

pub fn recipient(withdrawal: &CompanyWithdrawal) -> Option<Uuid> {
    withdrawal
        .answer
        .as_ref()
        .and_then(|answer| answer.recipient_id)
}

pub fn changed(
    actor: &Actor,
    action: &'static str,
    before: &CompanyWithdrawal,
    after: &CompanyWithdrawal,
) -> ActionPerformed {
    ActionPerformed::new(actor, action, "company_withdrawal", after.id)
        .before(company_withdrawal_json(before))
        .after(company_withdrawal_json(after))
        .personal_fields(["/reason"])
        .read_permission("sale:read")
        .subject_ids(recipient(before).into_iter().chain(recipient(after)))
}

pub struct CompanyWithdrawalView {
    pub withdrawal: CompanyWithdrawal,
    pub cost: Option<i64>,
    /// The reason, who received it and who answered are shown to people only, never to an
    /// integration key nor to the assistant.
    pub shows_answer: bool,
}

/// `groups` must cover the rows' products and harvests. The cost is only for who reads the
/// reports.
async fn views(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    rows: Vec<CompanyWithdrawal>,
    groups: &[CompanyWithdrawalGroup],
) -> Result<(Vec<CompanyWithdrawalView>, Labels), UseCaseError> {
    let shows_answer =
        actor.user_id().is_some() && actor.caller().assistant_connection_id().is_none();
    let mut ids = LabelIds::default();
    for row in &rows {
        ids.products.push(row.product_id);
        ids.harvests.extend(row.harvest_id);
        ids.tickets.extend(row.ticket_id);
        if let Some(answer) = row.answer.as_ref().filter(|_| shows_answer) {
            ids.partners.extend(answer.recipient_id);
            ids.members.extend(answer.answered_by);
        }
    }
    let labels = load_labels(repositories, ports, actor.company_id(), ids).await?;
    let views = rows
        .into_iter()
        .map(|withdrawal| {
            let price = groups
                .iter()
                .find(|group| {
                    (group.product_id, group.harvest_id)
                        == (withdrawal.product_id, withdrawal.harvest_id)
                })
                .filter(|_| actor.has("finance_report:read"))
                .and_then(|group| group.average_price);
            let cost = price
                .map(|price| value_of(withdrawal.quantity, price))
                .transpose()?;
            Ok(CompanyWithdrawalView {
                withdrawal,
                cost,
                shows_answer,
            })
        })
        .collect::<Result<Vec<_>, UseCaseError>>()?;
    Ok((views, labels))
}
