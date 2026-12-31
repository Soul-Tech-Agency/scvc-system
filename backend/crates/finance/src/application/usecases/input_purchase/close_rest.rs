use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::get::{GetInputPurchaseRequest, GetInputPurchaseResponse, GetInputPurchaseUseCase};
use super::{find_waiting, told_as_changed};
use crate::application::repositories::traits::unit_of_work::{Changes, InputRestChange, Stored};
use crate::application::usecases::{Ports, Repositories, invalid, period_lock, require_on_screen};
use crate::enterprise::entities::input_delivery::InputPurchaseClosing;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::settlement::input_undo_reason;

const ON_SCREEN: &str = "Só uma pessoa, na tela, pode encerrar o que falta chegar.";

pub struct CloseInputRestRequest {
    pub id: Uuid,
    pub version: i64,
    /// Each item's place in the purchase, from 1.
    pub lines: Vec<i16>,
    pub reason: String,
}

/// What won't come of a purchase that waits. No stock, no bill, and no month is touched.
pub struct CloseInputRestUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl CloseInputRestUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseInputRestRequest,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        let closed_by = require_on_screen(actor, "input_receipt:create", ON_SCREEN)?;
        let company_id = actor.company_id();
        let (purchase, deliveries) =
            find_waiting(&self.repositories, company_id, request.id, request.version).await?;
        let rest = deliveries.rest_of(&purchase, &request.lines)?;
        let reason = input_undo_reason(&request.reason)?
            .ok_or_else(|| invalid("reason", "Informe o motivo."))?;
        let closed_at = Utc::now();
        let closings: Vec<InputPurchaseClosing> = rest
            .into_iter()
            .map(|(line, rest)| InputPurchaseClosing {
                id: Uuid::now_v7(),
                line,
                quantity: rest.missing,
                cost: rest.missing_cost,
                reason: Some(reason.clone()),
                closed_by,
                closed_at,
                reopened: None,
            })
            .collect();

        let action = rest_action(
            actor,
            "finance.input_purchase.close_rest",
            &purchase,
            &closings,
            &reason,
        );
        let mut changes = Changes::audited(action);
        changes.input_rest.push(InputRestChange::Closed {
            company_id,
            input_purchase_id: purchase.id(),
            closings,
        });
        changes.input_purchases.push(Stored::Changed(purchase));
        told_as_changed(period_lock::commit(&self.repositories, changes).await)?;

        GetInputPurchaseUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(actor, GetInputPurchaseRequest { id: request.id })
            .await
    }
}

pub(super) fn rest_action(
    actor: &Actor,
    action: &str,
    purchase: &InputPurchase,
    closings: &[InputPurchaseClosing],
    reason: &str,
) -> ActionPerformed {
    let product_of = |line: i16| {
        (1_i16..)
            .zip(purchase.items())
            .find(|(number, _)| *number == line)
            .map(|(_, item)| item.product_id())
    };
    ActionPerformed::new(actor, action, "input_purchase", purchase.id())
        .after(json!({
            "items": closings
                .iter()
                .map(|closing| json!({
                    "closing_id": closing.id,
                    "product_id": product_of(closing.line),
                    "quantity": closing.quantity,
                    "cost": closing.cost,
                }))
                .collect::<Vec<_>>(),
            "reason": reason,
        }))
        .personal_fields(["/reason"])
        .read_permission("input_purchase:read")
        .subject_ids([purchase.supplier_id()])
}

#[cfg(test)]
mod tests {
    use super::super::receive::tests::{bought, came, receive, refusal};
    use super::super::reopen_rest::{ReopenInputRestRequest, ReopenInputRestUseCase};
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, personal_values};
    use crate::enterprise::entities::input_delivery::{Delivered, InputDelivery, InputUndo};

    const RECEIVER: &[&str] = &["input_receipt:create"];

    async fn close(
        kit: &Kit,
        actor: &Actor,
        id: Uuid,
        version: i64,
        reason: &str,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        CloseInputRestUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                CloseInputRestRequest {
                    id,
                    version,
                    lines: vec![1],
                    reason: reason.to_string(),
                },
            )
            .await
    }

    async fn reopen(
        kit: &Kit,
        actor: &Actor,
        (id, closing_id): (Uuid, Uuid),
        version: i64,
        reason: &str,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        ReopenInputRestUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                ReopenInputRestRequest {
                    id,
                    closing_id,
                    version,
                    reason: reason.to_string(),
                },
            )
            .await
    }

    fn told(answer: &GetInputPurchaseResponse) -> (Option<InputDelivery>, i64, i64) {
        let delivered = Delivered::of(&answer.data, &answer.deliveries);
        let line = delivered.lines[0];
        (delivered.delivery, line.missing, line.missing_cost)
    }

    #[tokio::test]
    async fn the_rest_is_closed_with_its_cost_and_reopened_and_only_the_purchase_changes() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let receiver = kit.member(RECEIVER);
        receive(&kit, &receiver, came(id, 0, "2026-03-05", 1_000_000))
            .await
            .unwrap();
        let (bills, events) = (kit.store.titles(), kit.store.events().len());
        for month in ["2026-02-01", "2026-03-01"] {
            kit.store.close_month(kit.company_id, date(month));
        }

        let closed = close(&kit, &receiver, id, 1, " Acabou.\nNão vem mais. ")
            .await
            .unwrap();

        let closing = closed.deliveries.closings[0].clone();
        assert_eq!((closing.quantity, closing.cost), (2_000_000, 666_667));
        assert_eq!(closing.reason.as_deref(), Some("Acabou.\nNão vem mais."));
        assert_eq!(closing.closed_by, receiver.user_id().unwrap());
        assert_eq!(
            told(&closed),
            (Some(InputDelivery::ReceivedWithDifference), 0, 0)
        );
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.input_purchase.close_rest");
        assert_eq!(personal_values(&action), ["Acabou.\nNão vem mais."]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("input_purchase:read")
        );
        assert_eq!(action.subject_ids, [kit.supplier]);

        let reopened = reopen(&kit, &receiver, (id, closing.id), 2, "Chegou")
            .await
            .unwrap();

        assert_eq!(
            told(&reopened),
            (Some(InputDelivery::Partial), 2_000_000, 666_667)
        );
        let undone = reopened.deliveries.closings[0].reopened.clone().unwrap();
        assert_eq!(undone.by, receiver.user_id());
        assert_eq!(undone.reason.as_deref(), Some("Chegou"));
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.input_purchase.reopen_rest");
        assert_eq!(personal_values(&action), ["Chegou"]);
        assert_eq!(reopened.data.version(), 3);
        assert_eq!(kit.store.titles(), bills);
        assert_eq!(kit.store.events().len(), events);
        let again = reopen(&kit, &receiver, (id, closing.id), 3, "Chegou").await;
        assert_eq!(refusal(again), "conflict");
    }

    #[tokio::test]
    async fn the_reason_is_required_and_has_a_limit() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let owner = kit.owner();
        let long = "a".repeat(10_001);
        for reason in [" \n ", long.as_str()] {
            assert_eq!(refusal(close(&kit, &owner, id, 0, reason).await), "reason");
        }
        let closed = close(&kit, &owner, id, 0, "Não vem mais").await.unwrap();
        assert_eq!(told(&closed), (Some(InputDelivery::NotReceived), 0, 0));
        let closing_id = closed.deliveries.closings[0].id;

        for reason in [" \n ", long.as_str()] {
            assert_eq!(
                refusal(reopen(&kit, &owner, (id, closing_id), 1, reason).await),
                "reason"
            );
        }
        assert_eq!(
            refusal(close(&kit, &owner, id, 1, "Não vem mais").await),
            "lines"
        );
    }

    #[tokio::test]
    async fn only_a_purchase_that_waits_as_the_person_saw_it_is_closed_or_reopened() {
        let kit = Kit::new();
        let owner = kit.owner();
        let entered = bought(&kit, false).await.id();
        let (id, other) = (bought(&kit, true).await.id(), bought(&kit, true).await.id());
        let closed = close(&kit, &owner, id, 0, "Não vem mais").await.unwrap();
        let closing_id = closed.deliveries.closings[0].id;

        assert_eq!(
            refusal(close(&kit, &owner, entered, 0, "x").await),
            "input_purchase_not_waiting"
        );
        assert_eq!(
            refusal(close(&kit, &owner, other, 1, "x").await),
            "conflict"
        );
        assert_eq!(
            refusal(reopen(&kit, &owner, (id, closing_id), 0, "x").await),
            "conflict"
        );
        assert_eq!(
            refusal(reopen(&kit, &owner, (other, closing_id), 0, "x").await),
            "input_purchase_closing"
        );
        kit.store.seed(|state| {
            for purchase in &mut state.input_purchases {
                purchase.record_undo(InputUndo {
                    at: Utc::now(),
                    by: None,
                    reason: None,
                });
            }
        });
        assert_eq!(
            refusal(reopen(&kit, &owner, (id, closing_id), 1, "x").await),
            "input_purchase_not_waiting"
        );
    }

    #[tokio::test]
    async fn only_a_person_of_the_company_with_the_permission_closes_and_reopens() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let closed = close(&kit, &kit.owner(), id, 0, "Não vem mais")
            .await
            .unwrap();
        let closing_id = closed.deliveries.closings[0].id;
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["input_receipt:create".to_string()].into(),
        );
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        let buyer = kit.member(&["input_purchase:create", "input_purchase:read"]);

        for (actor, expected) in [
            (key, "forbidden"),
            (assistant, "forbidden"),
            (buyer, "forbidden"),
            (Kit::new().owner(), "input_purchase"),
        ] {
            assert_eq!(refusal(close(&kit, &actor, id, 1, "x").await), expected);
            assert_eq!(
                refusal(reopen(&kit, &actor, (id, closing_id), 1, "x").await),
                expected
            );
        }
    }
}
