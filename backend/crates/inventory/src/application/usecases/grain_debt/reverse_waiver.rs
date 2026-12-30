use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::history::GrainDebtHistoryResponse;
use super::waive::{ActionNames, owner_in_person};
use crate::application::ports::undo_check::UndoAccounts;
use crate::application::repositories::traits::grain_debt_repository::GrainDebtRepository;
use crate::application::repositories::traits::movement_repository::{
    MovementRecords, MovementRepository, NegativeBalance,
};
use crate::application::usecases::movement::reverse::not_reversible;
use crate::application::usecases::movement::{movement_json, movement_registered, registered};
use crate::enterprise::entities::grain_debt_action::GrainDebtAction;
use crate::enterprise::entities::movement::{Movement, NotReversible};
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::grain_debt_reason::{
    FORGOTTEN_REASON, WAIVE_REVERSAL, grain_debt_reason,
};

const ACTION: &str = "grain_debt_action";

pub struct ReverseGrainDebtWaiverRequest {
    pub action_id: Uuid,
    pub reason: String,
}

/// Undoes a "Não cobrar" (ADR 0046 D3.4): the grain goes back to the company and the debt opens again.
pub struct ReverseGrainDebtWaiverUseCase {
    grain_debt_repository: Arc<dyn GrainDebtRepository>,
    movement_repository: Arc<dyn MovementRepository>,
    names: ActionNames,
}

impl ReverseGrainDebtWaiverUseCase {
    pub fn new(
        grain_debt_repository: Arc<dyn GrainDebtRepository>,
        movement_repository: Arc<dyn MovementRepository>,
        names: ActionNames,
    ) -> Self {
        Self {
            grain_debt_repository,
            movement_repository,
            names,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReverseGrainDebtWaiverRequest,
    ) -> Result<GrainDebtHistoryResponse, UseCaseError> {
        let user_id = owner_in_person(actor)?;
        let reason = grain_debt_reason(&request.reason, WAIVE_REVERSAL)?;
        let company_id = actor.company_id();
        let action = self.waiver(company_id, request.action_id).await?;
        let known = self
            .names
            .partners
            .exists(company_id, action.owner_id())
            .await?;
        let reason = if known {
            reason
        } else {
            FORGOTTEN_REASON.to_string()
        };
        let original = self
            .movement_repository
            .find_by_id(company_id, action.movement_id())
            .await?
            .ok_or(UseCaseError::NotFound(ACTION))?;
        if original.reversed_by_id().is_some() {
            return Err(not_reversible(NotReversible::AlreadyReversed));
        }
        let product = self
            .names
            .products
            .find_many(company_id, &[action.product_id()])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("product"))?;
        let category = product.category().category();
        let reversal = Movement::reversal(&original, original.occurred_at())?
            .reversing_as(Some(user_id))
            .with_waiver_reversal_reason(reason.clone());
        let records = |saved: &[Movement], _: &[NegativeBalance]| MovementRecords {
            actions: saved
                .iter()
                .map(|reversal| reverse_action(actor, &action, reversal, &reason))
                .collect(),
            events: saved
                .iter()
                .map(|reversal| movement_registered(actor, reversal, category, Some(&original)))
                .collect(),
        };
        registered(
            self.movement_repository
                .register_reversal(
                    std::slice::from_ref(&reversal),
                    None,
                    &records,
                    &UndoAccounts::default(),
                )
                .await?,
        )?;
        let action = self.waiver(company_id, request.action_id).await?;
        self.names.entry(company_id, action).await
    }

    async fn waiver(&self, company_id: Uuid, id: Uuid) -> Result<GrainDebtAction, UseCaseError> {
        self.grain_debt_repository
            .find_action(company_id, id)
            .await?
            .filter(|action| action.kind() == GrainDebtActionKind::Waive)
            .ok_or(UseCaseError::NotFound(ACTION))
    }
}

fn reverse_action(
    actor: &Actor,
    action: &GrainDebtAction,
    reversal: &Movement,
    reason: &str,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "inventory.grain_debt.waive_reverse",
        ACTION,
        action.id(),
    )
    .after(json!({
        "id": action.id(),
        "kind": action.kind().as_str(),
        "owner_id": action.owner_id(),
        "product_id": action.product_id(),
        "harvest_id": action.harvest_id(),
        "quantity": action.quantity(),
        "reason": action.reason(),
        "reversal_reason": reason,
        "movement": movement_json(reversal),
    }))
    .personal_fields(["/reason", "/reversal_reason"])
    .subject_ids([action.owner_id()])
    .read_permission("stock_balance:read")
}
