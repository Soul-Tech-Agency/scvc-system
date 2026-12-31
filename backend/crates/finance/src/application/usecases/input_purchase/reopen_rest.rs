use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::close_rest::rest_action;
use super::get::{GetInputPurchaseRequest, GetInputPurchaseResponse, GetInputPurchaseUseCase};
use super::undo::purchase_changed;
use super::{find_waiting, told_as_changed};
use crate::application::repositories::traits::unit_of_work::{Changes, InputRestChange, Stored};
use crate::application::usecases::{Ports, Repositories, invalid, period_lock, require_on_screen};
use crate::enterprise::entities::input_delivery::InputUndo;
use crate::enterprise::entities::settlement::input_undo_reason;

const ON_SCREEN: &str = "Só uma pessoa, na tela, pode reabrir o que falta chegar.";

pub struct ReopenInputRestRequest {
    pub id: Uuid,
    pub closing_id: Uuid,
    pub version: i64,
    pub reason: String,
}

/// What a closing took is missing again, with its cost; the closing stays, as undone.
pub struct ReopenInputRestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReopenInputRestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReopenInputRestRequest,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        let user_id = require_on_screen(actor, "input_receipt:create", ON_SCREEN)?;
        let company_id = actor.company_id();
        let (purchase, deliveries) =
            find_waiting(&self.repositories, company_id, request.id, request.version).await?;
        let closing = deliveries
            .closings
            .iter()
            .find(|closing| closing.id == request.closing_id)
            .ok_or(UseCaseError::NotFound("input_purchase_closing"))?;
        if closing.reopened.is_some() {
            return Err(purchase_changed());
        }
        let reason = input_undo_reason(&request.reason)?
            .ok_or_else(|| invalid("reason", "Informe o motivo do estorno."))?;

        let action = rest_action(
            actor,
            "finance.input_purchase.reopen_rest",
            &purchase,
            std::slice::from_ref(closing),
            &reason,
        );
        let mut changes = Changes::audited(action);
        changes.input_rest.push(InputRestChange::Reopened {
            company_id,
            input_purchase_id: purchase.id(),
            closing_id: closing.id,
            reopened: InputUndo {
                at: Utc::now(),
                by: Some(user_id),
                reason: Some(reason),
            },
        });
        changes.input_purchases.push(Stored::Changed(purchase));
        told_as_changed(period_lock::commit(&self.repositories, changes).await)?;

        GetInputPurchaseUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(actor, GetInputPurchaseRequest { id: request.id })
            .await
    }
}
