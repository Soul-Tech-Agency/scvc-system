pub mod cancel;
pub mod get;
pub mod list;
pub mod partner_contract_link;
pub mod update;

use serde_json::json;
use shared_kernel::{PageRequest, UseCaseError};

use crate::application::repositories::traits::withdrawal_repository::WithdrawalFilter;
use crate::application::usecases::{LabelIds, Repositories};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The withdrawals of the same ticket, `withdrawal` included when it is stored; none without a
/// ticket.
pub async fn of_the_same_ticket(
    repositories: &Repositories,
    withdrawal: &Withdrawal,
) -> Result<Vec<Withdrawal>, UseCaseError> {
    let Some(ticket_id) = withdrawal.ticket_id() else {
        return Ok(Vec::new());
    };
    let filter = WithdrawalFilter {
        ticket_id: Some(ticket_id),
        status: Some(CommercialStatus::Priced),
        ..WithdrawalFilter::default()
    };
    Ok(repositories
        .withdrawals
        .list(
            withdrawal.company_id(),
            &filter,
            &PageRequest::new(None, Some(100))?,
        )
        .await?
        .items)
}

pub fn withdrawal_json(withdrawal: &Withdrawal) -> serde_json::Value {
    json!({
        "id": withdrawal.id(),
        "company_id": withdrawal.company_id(),
        "movement_id": withdrawal.movement_id(),
        "ticket_id": withdrawal.ticket_id(),
        "producer_id": withdrawal.producer_id(),
        "product_id": withdrawal.product_id(),
        "quantity": withdrawal.quantity(),
        "withdrawn_on": withdrawal.withdrawn_on(),
        "harvest_id": withdrawal.harvest_id(),
        "charge": withdrawal.charge().map(|charge| json!({
            "fee_per_sack": charge.fee_per_sack(),
            "value": charge.value(),
        })),
        "status": withdrawal.status().as_str(),
        "created_at": withdrawal.created_at(),
        "waived_by_service_contract_id": withdrawal.waived_by_service_contract_id(),
        "waived_quantity": withdrawal.waived_quantity(),
        "covered_quantity": withdrawal.covered_quantity(),
        "charged_quantity": withdrawal.charged_quantity(),
        "waiver_allocations": withdrawal.waiver().active().iter().map(|share| json!({
            "id": share.id(),
            "service_contract_id": share.target_id(),
            "quantity": share.quantity(),
            "position": share.position(),
        })).collect::<Vec<_>>(),
        "fee_exemption": withdrawal.fee_exemption().map(|exemption| exemption.as_str()),
    })
}

pub fn label_ids<'a>(withdrawals: impl Iterator<Item = &'a Withdrawal>) -> LabelIds {
    let mut ids = LabelIds::default();
    let mut pairs = Vec::new();
    for withdrawal in withdrawals {
        ids.partners.push(withdrawal.producer_id());
        ids.products.push(withdrawal.product_id());
        ids.harvests.extend(withdrawal.harvest_id());
        ids.tickets.extend(withdrawal.ticket_id());
        ids.titles.push(TitleOrigin::Withdrawal(withdrawal.id()));
        ids.partner_contracts
            .extend(withdrawal.partner_contract_id());
        ids.service_contracts
            .extend(withdrawal.waived_by_service_contract_id());
        ids.service_contracts.extend(
            withdrawal
                .waiver()
                .active()
                .iter()
                .map(|share| share.target_id()),
        );
        pairs.push((withdrawal.producer_id(), withdrawal.product_id()));
    }
    ids.linkable_pairs = Some(pairs);
    ids
}
