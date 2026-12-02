pub mod approve;
pub mod dismiss;
pub mod get;
pub mod list;

use chrono::{NaiveDate, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::service_contract_repository::WaiverGuard;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{LabelIds, Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::waiver_shortfall_charge::{
    LevelingSubject, ShortfallReduction, WaiverChange, WaiverContract, WaiverShortfallCharge, level,
};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::waiver_shortfall::{LevelingCause, ShortfallChargeStatus};

pub const ENTITY: &str = "waiver_shortfall_charge";
pub const READ: &str = "withdrawal:read";

/// A charge as the reads answer it (ADR 0034 D15.3, Reads): its reductions on `get` only, and
/// the approval's proposed due date while pending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortfallChargeView {
    pub charge: WaiverShortfallCharge,
    pub reductions: Option<Vec<ShortfallReduction>>,
    pub proposed_due_on: Option<NaiveDate>,
}

pub async fn views(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    charges: Vec<WaiverShortfallCharge>,
    detailed: bool,
) -> Result<(Vec<ShortfallChargeView>, Labels), UseCaseError> {
    let ids: Vec<Uuid> = charges.iter().map(WaiverShortfallCharge::id).collect();
    let reductions = if detailed {
        repositories
            .service_contracts
            .shortfall_reductions(company_id, &ids)
            .await?
    } else {
        Vec::new()
    };
    let proposal = if charges
        .iter()
        .any(|charge| charge.status() == ShortfallChargeStatus::Pending)
    {
        let term = repositories
            .settings
            .get(company_id)
            .await?
            .shortfall_charge_term_business_days();
        Some(approve::proposed_due_on(today(), term))
    } else {
        None
    };
    let mut label_ids = LabelIds::default();
    for charge in &charges {
        label_ids.partners.push(charge.partner_id());
        label_ids.products.push(charge.product_id());
        label_ids
            .service_contracts
            .push(charge.service_contract_id());
        label_ids.tickets.push(charge.ticket_id());
        label_ids.tickets.extend(
            charge
                .cancel_subject()
                .and_then(|subject| subject.ticket_id),
        );
        label_ids.members.extend(charge.created_by());
        label_ids.members.extend(charge.decided_by());
        if charge.title_id().is_some() {
            label_ids
                .titles
                .push(TitleOrigin::WaiverShortfallCharge(charge.id()));
        }
    }
    for reduction in &reductions {
        label_ids.tickets.extend(reduction.ticket_id);
        label_ids.members.extend(reduction.created_by);
    }
    let labels = load_labels(repositories, ports, company_id, label_ids).await?;
    let views = charges
        .into_iter()
        .map(|charge| ShortfallChargeView {
            reductions: detailed.then(|| {
                reductions
                    .iter()
                    .filter(|reduction| reduction.charge_id == charge.id())
                    .cloned()
                    .collect()
            }),
            proposed_due_on: proposal.filter(|_| charge.status() == ShortfallChargeStatus::Pending),
            charge,
        })
        .collect();
    Ok((views, labels))
}

pub async fn view_one(
    repositories: &Repositories,
    ports: &Ports,
    company_id: Uuid,
    charge: WaiverShortfallCharge,
) -> Result<(ShortfallChargeView, Labels), UseCaseError> {
    let (mut views, labels) = views(repositories, ports, company_id, vec![charge], true).await?;
    let view = views
        .pop()
        .ok_or(UseCaseError::NotFound("waiver_shortfall_charge"))?;
    Ok((view, labels))
}

/// A change of one contract's measured or waived quantity, in grams (ADR 0034 D15.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaiverDelta {
    pub contract: WaiverContract,
    pub measured: i64,
    pub waived: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leveled {
    pub created: Vec<WaiverShortfallCharge>,
    pub canceled: Vec<Uuid>,
    pub reduced: Vec<ShortfallReduction>,
}

/// A waived withdrawal canceled or reverted gives its sacks back to each contract that covered
/// it (ADR 0034 D15.2, Q-W15).
pub async fn return_waiver(
    repositories: &Repositories,
    actor: &Actor,
    withdrawal: &Withdrawal,
    cause: LevelingCause,
    movement_id: Option<Uuid>,
    changes: &mut Changes,
) -> Result<Leveled, UseCaseError> {
    let deltas: Vec<WaiverDelta> = withdrawal
        .waiver()
        .active()
        .iter()
        .map(|share| WaiverDelta {
            contract: WaiverContract {
                company_id: withdrawal.company_id(),
                service_contract_id: share.target_id(),
                partner_id: withdrawal.producer_id(),
                product_id: withdrawal.product_id(),
            },
            measured: 0,
            waived: -share.quantity(),
        })
        .collect();
    level_contracts(
        repositories,
        actor,
        &deltas,
        WaiverChange::Rose(LevelingSubject {
            cause,
            ticket_id: None,
            withdrawal_id: Some(withdrawal.id()),
            movement_id,
        }),
        changes,
    )
    .await
}

pub fn charge_json(charge: &WaiverShortfallCharge) -> Value {
    let cancel = charge.cancel_subject();
    json!({
        "id": charge.id(),
        "service_contract_id": charge.service_contract_id(),
        "partner_id": charge.partner_id(),
        "product_id": charge.product_id(),
        "quantity": charge.quantity(),
        "original_quantity": charge.original_quantity(),
        "origin": charge.origin().as_str(),
        "ticket_id": charge.ticket_id(),
        "fee_per_sack": charge.fee_per_sack(),
        "status": charge.status().as_str(),
        "due_on": charge.due_on(),
        "decided_by": charge.decided_by(),
        "decided_at": charge.decided_at(),
        "reason": charge.reason(),
        "title_id": charge.title_id(),
        "cancel_cause": cancel.map(|subject| subject.cause.as_str()),
        "cancel_ticket_id": cancel.and_then(|subject| subject.ticket_id),
        "cancel_withdrawal_id": cancel.and_then(|subject| subject.withdrawal_id),
        "cancel_movement_id": cancel.and_then(|subject| subject.movement_id),
        "created_by": charge.created_by(),
        "version": charge.version(),
    })
}

fn reduction_json(reduction: &ShortfallReduction) -> Value {
    json!({
        "id": reduction.id,
        "charge_id": reduction.charge_id,
        "quantity_before": reduction.quantity_before,
        "quantity_after": reduction.quantity_after,
        "cause": reduction.cause.as_str(),
        "ticket_id": reduction.ticket_id,
        "withdrawal_id": reduction.withdrawal_id,
        "movement_id": reduction.movement_id,
    })
}

pub fn action(
    actor: &Actor,
    name: &'static str,
    charge: &WaiverShortfallCharge,
) -> ActionPerformed {
    ActionPerformed::new(actor, name, ENTITY, charge.id())
        .personal_fields(["/reason"])
        .subject_ids([charge.partner_id()])
}

/// ADR 0034 D15.3: levels each contract's shortfall charges in the commit that changes its
/// measured or waived quantity, guarding what it read (D15.6).
pub async fn level_contracts(
    repositories: &Repositories,
    actor: &Actor,
    deltas: &[WaiverDelta],
    change: WaiverChange,
    changes: &mut Changes,
) -> Result<Leveled, UseCaseError> {
    let mut leveled = Leveled::default();
    if deltas.is_empty() {
        return Ok(leveled);
    }
    let company_id = actor.company_id();
    let ids: Vec<Uuid> = deltas
        .iter()
        .map(|delta| delta.contract.service_contract_id)
        .collect();
    let amounts = repositories
        .service_contracts
        .waiver_amounts(company_id, &ids)
        .await?;
    let charges = repositories
        .service_contracts
        .shortfall_charges(company_id, &ids)
        .await?;
    let fee = match change {
        WaiverChange::Fell { .. } => repositories
            .settings
            .get(company_id)
            .await?
            .drying_cleaning_fee_per_sack(),
        WaiverChange::Rose(_) => None,
    };
    let now = Utc::now();
    for delta in deltas {
        let before = amounts
            .get(&delta.contract.service_contract_id)
            .ok_or(UseCaseError::NotFound("service_contract"))?;
        changes.service.waiver_guards.push(WaiverGuard {
            company_id,
            service_contract_id: delta.contract.service_contract_id,
            partner_id: delta.contract.partner_id,
            product_id: delta.contract.product_id,
            amounts: *before,
        });
        let leveling = level(
            &delta.contract,
            before.measured + delta.measured,
            before.waived + delta.waived,
            &charges,
            &change,
            fee,
            actor.user_id(),
            now,
        );
        if let Some(created) = leveling.created {
            changes.actions.push(
                action(actor, "finance.waiver_shortfall_charge.register", &created)
                    .after(charge_json(&created)),
            );
            changes
                .service
                .shortfall_charges
                .push(Stored::New(created.clone()));
            leveled.created.push(created);
        }
        for canceled in leveling.canceled {
            let stored = charges
                .iter()
                .find(|charge| charge.id() == canceled.id())
                .map(charge_json);
            changes.actions.push(
                action(actor, "finance.waiver_shortfall_charge.cancel", &canceled)
                    .before(stored.unwrap_or(Value::Null))
                    .after(charge_json(&canceled)),
            );
            leveled.canceled.push(canceled.id());
            changes
                .service
                .shortfall_charges
                .push(Stored::Changed(canceled));
        }
        for (reduced, reduction) in leveling.reduced {
            let stored = charges
                .iter()
                .find(|charge| charge.id() == reduced.id())
                .map(charge_json);
            changes.actions.push(
                action(actor, "finance.waiver_shortfall_charge.reduce", &reduced)
                    .before(stored.unwrap_or(Value::Null))
                    .after(json!({
                        "charge": charge_json(&reduced),
                        "reduction": reduction_json(&reduction),
                    })),
            );
            changes
                .service
                .shortfall_charges
                .push(Stored::Changed(reduced));
            changes.service.shortfall_reductions.push(reduction.clone());
            leveled.reduced.push(reduction);
        }
    }
    Ok(leveled)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, moment};
    use crate::enterprise::entities::withdrawal::{WaiverBalance, WithdrawalDraft};
    use crate::enterprise::value_objects::waiver_shortfall::{
        ShortfallChargeStatus, ShortfallOrigin,
    };

    /// A withdrawal of `grams` waived whole by the contract.
    pub fn waived(kit: &Kit, contract_id: Uuid, grams: i64) -> Withdrawal {
        let mut withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: grams,
            occurred_at: moment("2026-11-10T15:00:00Z"),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        withdrawal
            .waive(&[WaiverBalance {
                service_contract_id: contract_id,
                remaining: i64::MAX,
            }])
            .unwrap();
        kit.store
            .seed(|state| state.withdrawals.push(withdrawal.clone()));
        withdrawal
    }

    pub fn charges(kit: &Kit) -> Vec<(i64, ShortfallChargeStatus)> {
        kit.store
            .state()
            .shortfall_charges
            .iter()
            .map(|charge| (charge.quantity(), charge.status()))
            .collect()
    }

    pub fn pending(kit: &Kit, grams: i64, fee_per_sack: Option<i64>) -> WaiverShortfallCharge {
        pending_on(kit, Uuid::now_v7(), grams, fee_per_sack)
    }

    pub fn pending_on(
        kit: &Kit,
        contract_id: Uuid,
        grams: i64,
        fee_per_sack: Option<i64>,
    ) -> WaiverShortfallCharge {
        let charge = WaiverShortfallCharge::new(
            WaiverContract {
                company_id: kit.company_id,
                service_contract_id: contract_id,
                partner_id: kit.producer,
                product_id: kit.soybean.id,
            },
            grams,
            ShortfallOrigin::TicketUnlinked,
            Uuid::now_v7(),
            fee_per_sack,
            None,
            Utc::now(),
        );
        kit.store
            .seed(|state| state.shortfall_charges.push(charge.clone()));
        charge
    }
}
