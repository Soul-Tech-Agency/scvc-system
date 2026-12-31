use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::get::{GetInputPurchaseRequest, GetInputPurchaseResponse, GetInputPurchaseUseCase};
use super::input_purchase_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{title_of, undo_title};
use crate::application::usecases::freight::freight_json;
use crate::application::usecases::purchase_request_expense::input_purchase_changed;
use crate::application::usecases::reversal::{asked_by, reversals_json};
use crate::application::usecases::undo_check::{
    UndoTargets, UndoneInputPurchase, check_operations,
};
use crate::application::usecases::{Ports, Repositories, conflict, invalid, period_lock, rule};
use crate::enterprise::entities::input_delivery::InputUndo;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::settlement::{REVERSAL_REASON_MISSING, input_undo_reason};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct UndoInputPurchaseRequest {
    pub id: Uuid,
    pub version: i64,
    pub reason: String,
}

pub type UndoInputPurchaseResponse = GetInputPurchaseResponse;

/// A purchase the stock has nothing of. One with goods there is undone by its entries, in
/// `inventory`, which asks `check_undo`.
pub struct UndoInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

pub(super) fn purchase_changed() -> UseCaseError {
    conflict(
        "conflict",
        "Esta compra mudou desde que você abriu. Atualize e tente de novo.",
    )
}

impl UndoInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoInputPurchaseRequest,
    ) -> Result<UndoInputPurchaseResponse, UseCaseError> {
        actor.require("movement:create")?;
        actor.require("input_purchase:read")?;

        let mut purchase = self
            .repositories
            .input_purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        if purchase.version() != request.version {
            return Err(purchase_changed());
        }
        if purchase.is_undone() || purchase.undone().is_some() {
            return Err(rule(
                "input_purchase_not_waiting",
                "Esta compra foi estornada.",
            ));
        }
        if !purchase.awaits_delivery() {
            return Err(conflict(
                "input_purchase_awaiting_stock",
                "O estoque ainda não deu entrada nesta compra. Tente de novo em instantes; se continuar assim, fale com o suporte.",
            ));
        }
        if input_undo_reason(&request.reason)?.is_none() {
            return Err(invalid("reason", REVERSAL_REASON_MISSING));
        }
        let targets = UndoTargets {
            input_purchase: Some(UndoneInputPurchase {
                id: purchase.id(),
                receipt_ids: Vec::new(),
                whole: true,
                reason: Some(request.reason),
            }),
            ..UndoTargets::default()
        };
        let hold = check_operations(&self.repositories, actor, &targets)
            .await?
            .input_purchase
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        purchase.record_undo(InputUndo {
            at: Utc::now(),
            by: actor.user_id(),
            reason: hold.reason,
        });

        let mut changes = Changes::default();
        changes.periods.push(PeriodTouch::month(
            purchase.company_id(),
            purchase.purchased_on(),
        ));
        let money_stays = undo_purchase(
            &self.repositories,
            actor,
            &purchase,
            asked_by(actor, ReversalReason::InputPurchaseUndone),
            hold.action,
            "finance.freight.remove",
            &mut changes,
        )
        .await?;
        if money_stays {
            return Err(purchase_changed());
        }
        period_lock::commit(&self.repositories, changes).await?;

        GetInputPurchaseUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(actor, GetInputPurchaseRequest { id: request.id })
            .await
    }
}

/// Reverses the bills of a purchase undone and frees its purchase request. Answers whether one of
/// the bills is kept because it has money. `action` may already have the reason in its `after`.
pub async fn undo_purchase(
    repositories: &Repositories,
    actor: &Actor,
    stored: &InputPurchase,
    cause: ReversalCause,
    action: ActionPerformed,
    freight_action: &str,
    changes: &mut Changes,
) -> Result<bool, UseCaseError> {
    let title = title_of(
        repositories,
        actor.company_id(),
        TitleOrigin::InputPurchase(stored.id()),
    )
    .await?;
    let freight_kept =
        undo_carrier_freight(repositories, actor, stored, cause, freight_action, changes).await?;
    let kept = undo_title(title, cause, changes)?;
    let mut purchase = stored.clone();
    purchase.undo(kept);
    let mut after = json!({
        "input_purchase": input_purchase_json(&purchase),
        "title_kept": kept,
        "freight_kept": freight_kept,
        "reversals": reversals_json(changes),
    });
    if let Some(reason) = action.after.as_ref().and_then(|after| after.get("reason")) {
        after["reason"] = reason.clone();
    }
    changes.actions.push(
        action
            .before(input_purchase_json(stored))
            .after(after)
            .subject_ids([purchase.supplier_id()]),
    );
    if !kept {
        changes
            .events
            .extend(input_purchase_changed(actor, &purchase, false));
    }
    changes.input_purchases.push(Stored::Changed(purchase));
    Ok(kept || freight_kept)
}

/// Removes the freight a carrier was to be paid for, or tells that its payable has money and
/// both stay.
async fn undo_carrier_freight(
    repositories: &Repositories,
    actor: &Actor,
    purchase: &InputPurchase,
    cause: ReversalCause,
    action: &str,
    changes: &mut Changes,
) -> Result<bool, UseCaseError> {
    let Some(freight_id) = purchase.freight_id() else {
        return Ok(false);
    };
    let Some(stored) = repositories
        .freights
        .find(actor.company_id(), freight_id)
        .await?
    else {
        return Ok(false);
    };
    let title = title_of(
        repositories,
        actor.company_id(),
        TitleOrigin::Freight(freight_id),
    )
    .await?;
    if undo_title(title, cause.because(ReversalReason::FreightUndone), changes)? {
        return Ok(true);
    }
    let mut freight = stored.clone();
    freight.remove();
    changes.actions.push(
        ActionPerformed::new(actor, action, "freight", freight_id)
            .before(freight_json(&stored))
            .after(json!({
                "freight": freight_json(&freight),
                "input_purchase_id": purchase.id(),
                "reversals": reversals_json(changes),
            }))
            .subject_ids([freight.carrier_id()]),
    );
    changes.freights.push(Stored::Changed(freight));
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, member, owner};
    use crate::enterprise::entities::input_delivery::{Deliveries, InputReceipt};
    use crate::enterprise::entities::input_purchase::{InputPurchaseItem, InputPurchaseRecord};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::calendar::today;
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn waiting(kit: &Kit) -> InputPurchase {
        bought(kit, true)
    }

    /// On 2026-02-20 for R$ 100,00, with a purchase request and a carrier to pay.
    fn bought(kit: &Kit, awaits_delivery: bool) -> InputPurchase {
        let freight = kit.freight(true);
        let purchase = InputPurchase::restore(InputPurchaseRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-02-20"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 10_000).unwrap()],
            status: InputPurchaseStatus::Registered,
            purchase_request_id: Some(kit.purchase_request("012/2026", "bought")),
            freight_value: Some(80_000),
            freight_id: Some(freight.id()),
            awaits_delivery,
            undone: None,
            version: 3,
            created_at: Utc::now(),
        })
        .unwrap();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Compra de insumos",
            category_id: kit.expense().id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 10_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        purchase
    }

    async fn undo(
        kit: &Kit,
        actor: &Actor,
        purchase: &InputPurchase,
        reason: &str,
    ) -> Result<UndoInputPurchaseResponse, UseCaseError> {
        UndoInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                UndoInputPurchaseRequest {
                    id: purchase.id(),
                    version: purchase.version(),
                    reason: reason.to_string(),
                },
            )
            .await
    }

    fn code(result: Result<UndoInputPurchaseResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Conflict { code, .. }) => code,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, .. })) => field,
            Err(UseCaseError::PeriodClosed { .. }) => "period_closed",
            Err(UseCaseError::NotFound(entity)) => entity,
            Err(UseCaseError::Forbidden(_)) => "forbidden",
            Err(UseCaseError::Detailed(_)) => "detailed",
            Err(error) => panic!("{error:?}"),
            Ok(_) => "undone",
        }
    }

    #[tokio::test]
    async fn the_bill_the_freight_and_the_request_go_back_on_the_day_of_the_undo() {
        let kit = Kit::new();
        let purchase = waiting(&kit);
        let actor = kit.owner();

        let answer = undo(&kit, &actor, &purchase, " Pedido\nrepetido ")
            .await
            .unwrap();

        assert_eq!(answer.data.status(), InputPurchaseStatus::Canceled);
        assert_eq!(answer.data.version(), 4);
        let undone = answer.data.undone().unwrap();
        assert_eq!(undone.by, actor.user_id());
        assert_eq!(undone.reason.as_deref(), Some("Pedido\nrepetido"));
        assert!(kit.store.active_titles().is_empty());
        assert!(kit.store.state().freights[0].is_removed());
        let days: Vec<_> = kit
            .store
            .state()
            .offsets
            .iter()
            .map(|offset| offset.settled_on())
            .collect();
        assert_eq!(days, [today(), today()]);
        let told: Vec<String> = kit
            .store
            .events()
            .iter()
            .map(|event| event.event_type.clone())
            .collect();
        assert_eq!(told, ["PurchaseRequestExpenseChanged"]);
        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.input_purchase.undo")
            .unwrap();
        assert_eq!(action.after.as_ref().unwrap()["reason"], "Pedido\nrepetido");
        assert_eq!(action.personal_fields, ["/reason"]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("input_purchase:read")
        );
    }

    #[tokio::test]
    async fn a_closed_month_of_the_purchase_keeps_everything() {
        let kit = Kit::new();
        let purchase = waiting(&kit);
        kit.store.close_month(kit.company_id, date("2026-02-01"));

        let refused = undo(&kit, &kit.owner(), &purchase, "Pedido repetido").await;

        assert_eq!(code(refused), "period_closed");
        assert_eq!(kit.store.active_titles().len(), 2);
    }

    #[tokio::test]
    async fn a_purchase_with_a_payment_is_not_undone() {
        let kit = Kit::new();
        let purchase = waiting(&kit);
        let bill = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::InputPurchase(purchase.id()))
            .unwrap();
        kit.pay(&bill, 10_000);

        let Err(UseCaseError::Detailed(refused)) =
            undo(&kit, &kit.owner(), &purchase, "Pedido repetido").await
        else {
            panic!("undone with its bill paid");
        };

        assert_eq!(refused.code, "title_has_settlements");
        assert_eq!(kit.store.active_titles().len(), 2);
    }

    #[tokio::test]
    async fn the_reason_is_required() {
        let kit = Kit::new();
        let purchase = waiting(&kit);

        for reason in ["", " \n ", "Nota\u{7}trocada"] {
            let refused = undo(&kit, &kit.owner(), &purchase, reason).await;
            assert_eq!(code(refused), "reason", "{reason:?}");
        }
    }

    #[tokio::test]
    async fn goods_in_the_stock_or_on_their_way_stop_the_undo() {
        let kit = Kit::new();
        let received = waiting(&kit);
        kit.store.seed(|state| {
            state.input_deliveries.insert(
                received.id(),
                Deliveries {
                    receipts: vec![InputReceipt {
                        id: Uuid::now_v7(),
                        received_on: date("2026-03-05"),
                        received_by: Uuid::now_v7(),
                        created_at: Utc::now(),
                        excess_reason: None,
                        items: Vec::new(),
                        undone: None,
                    }],
                    closings: Vec::new(),
                },
            );
        });
        let entered = bought(&kit, false);

        for purchase in [&received, &entered] {
            let refused = undo(&kit, &kit.owner(), purchase, "Pedido repetido").await;
            assert_eq!(code(refused), "input_purchase_awaiting_stock");
        }
    }

    #[tokio::test]
    async fn an_old_version_and_a_second_undo_are_refused() {
        let kit = Kit::new();
        let purchase = waiting(&kit);
        let undone = undo(&kit, &kit.owner(), &purchase, "Pedido repetido")
            .await
            .unwrap()
            .data;

        let stale = undo(&kit, &kit.owner(), &purchase, "Pedido repetido").await;
        let again = undo(&kit, &kit.owner(), &undone, "Pedido repetido").await;

        assert_eq!(code(stale), "conflict");
        assert_eq!(code(again), "input_purchase_not_waiting");
    }

    #[tokio::test]
    async fn it_asks_for_both_permissions_in_the_company_of_the_purchase() {
        let kit = Kit::new();
        let purchase = waiting(&kit);
        let both = ["movement:create", "input_purchase:read"];

        for alone in both {
            let refused = undo(&kit, &kit.member(&[alone]), &purchase, "Repetido").await;
            assert_eq!(code(refused), "forbidden", "{alone}");
        }
        for other in [member(Uuid::now_v7(), &both), owner(Uuid::now_v7())] {
            let refused = undo(&kit, &other, &purchase, "Repetido").await;
            assert_eq!(code(refused), "input_purchase");
        }
        let undone = undo(&kit, &kit.member(&both), &purchase, "Repetido").await;
        assert_eq!(code(undone), "undone");
    }
}
