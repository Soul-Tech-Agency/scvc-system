use std::collections::BTreeSet;

use chrono::{NaiveDate, Utc};
use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, EventEnvelope, InputPurchaseItem as EventItem, InputPurchaseRegistered,
};
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::get::{GetInputPurchaseRequest, GetInputPurchaseResponse, GetInputPurchaseUseCase};
use super::undo::purchase_changed;
use crate::application::repositories::traits::unit_of_work::{Changes, NewInputReceipt, Stored};
use crate::application::usecases::undo_check::live_receipts;
use crate::application::usecases::{
    Ports, Repositories, attempt_of, invalid, period_lock, record_removed, require_on_screen, rule,
};
use crate::enterprise::entities::input_delivery::{InputReceipt, InputReceiptItem};
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::settlement::input_excess_reason;
use crate::enterprise::value_objects::calendar::{start_of, today};
use crate::enterprise::value_objects::period_touch::PeriodTouch;

const ON_SCREEN: &str = "Só uma pessoa, na tela, pode registrar o recebimento de insumos.";

/// `line` is the item's place in the purchase, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceivedItemInput {
    pub line: i16,
    pub quantity: i64,
}

pub struct ReceiveInputPurchaseRequest {
    pub id: Uuid,
    pub version: i64,
    pub received_on: NaiveDate,
    /// Asked, and kept, only when more came than was missing.
    pub excess_reason: Option<String>,
    pub items: Vec<ReceivedItemInput>,
    pub retry: Option<RequestKey>,
}

pub struct ReceiveInputPurchaseResponse {
    pub data: GetInputPurchaseResponse,
    /// An earlier request with the same key saved the receipt; this one saved nothing.
    pub replayed: bool,
}

/// What came of a purchase that waits: it enters the stock, with its cost, on the day it came. No
/// bill changes.
pub struct ReceiveInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ReceiveInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ReceiveInputPurchaseRequest,
    ) -> Result<ReceiveInputPurchaseResponse, UseCaseError> {
        let user_id = require_on_screen(actor, "input_receipt:create", ON_SCREEN)?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        let replayed = match outcome {
            Outcome::Saved(()) => false,
            Outcome::Replayed(receipt_id) => {
                self.require_standing(actor, request.id, receipt_id).await?;
                true
            }
        };
        let data = GetInputPurchaseUseCase::new(self.repositories.clone(), self.ports.clone())
            .handle(actor, GetInputPurchaseRequest { id: request.id })
            .await?;
        Ok(ReceiveInputPurchaseResponse { data, replayed })
    }

    async fn require_standing(
        &self,
        actor: &Actor,
        id: Uuid,
        receipt_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let purchase = self
            .repositories
            .input_purchases
            .find(actor.company_id(), id)
            .await?
            .ok_or_else(record_removed)?;
        live_receipts(&self.repositories, &purchase)
            .await?
            .iter()
            .any(|receipt| receipt.id == receipt_id)
            .then_some(())
            .ok_or_else(record_removed)
    }

    async fn save(
        &self,
        actor: &Actor,
        received_by: Uuid,
        request: &ReceiveInputPurchaseRequest,
        attempt: Option<&Attempt>,
    ) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        let purchase = self
            .repositories
            .input_purchases
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        if purchase.version() != request.version {
            return Err(purchase_changed());
        }
        if purchase.is_undone() || purchase.undone().is_some() {
            return Err(not_waiting("Esta compra foi estornada."));
        }
        if !purchase.awaits_delivery() {
            return Err(not_waiting(
                "Esta compra entrou no estoque quando foi registrada.",
            ));
        }
        let deliveries = self
            .repositories
            .input_purchases
            .deliveries(company_id, &[purchase.id()])
            .await?
            .remove(&purchase.id())
            .unwrap_or_default();
        let arrived: Vec<(i16, i64)> = request
            .items
            .iter()
            .map(|item| (item.line, item.quantity))
            .collect();
        let items = deliveries.receive(&purchase, &arrived)?;
        let excess = items.iter().any(|item| item.excess > 0);
        let excess_reason =
            input_excess_reason(request.excess_reason.as_deref().unwrap_or_default())?
                .filter(|_| excess);
        if excess && excess_reason.is_none() {
            return Err(invalid(
                "excess_reason",
                "Informe o motivo do que veio a mais.",
            ));
        }
        if request.received_on > today() {
            return Err(invalid("received_on", "A data não pode ser no futuro."));
        }
        period_lock::check_stock_month(&self.repositories, company_id, request.received_on).await?;
        let goods = goods(&purchase, &items);
        let product_ids: Vec<Uuid> = goods
            .iter()
            .map(|(product_id, _)| *product_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let products = self
            .ports
            .products
            .find_even_removed(company_id, &product_ids)
            .await?;
        if products.len() != product_ids.len() {
            return Err(UseCaseError::NotFound("product"));
        }

        let receipt = InputReceipt {
            id: Uuid::now_v7(),
            received_on: request.received_on,
            received_by,
            created_at: Utc::now(),
            excess_reason,
            items,
            undone: None,
        };
        let mut changes = Changes::default();
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.input_receipt.register",
                "input_purchase",
                purchase.id(),
            )
            .after(json!({
                "input_receipt_id": receipt.id,
                "received_on": receipt.received_on,
                "items": goods
                    .iter()
                    .map(|(product_id, item)| json!({
                        "product_id": product_id,
                        "quantity": item.quantity,
                        "excess_quantity": item.excess,
                        "cost": item.cost,
                    }))
                    .collect::<Vec<_>>(),
                "excess_reason": receipt.excess_reason,
            }))
            .personal_fields(["/excess_reason"])
            .read_permission("input_purchase:read")
            .subject_ids([purchase.supplier_id()]),
        );
        changes.events.push(EventEnvelope::new(
            actor,
            &InputPurchaseRegistered {
                input_purchase_id: purchase.id(),
                input_receipt_id: Some(receipt.id),
                company_id,
                occurred_at: start_of(receipt.received_on),
                items: goods
                    .iter()
                    .map(|(product_id, item)| EventItem {
                        product_id: *product_id,
                        quantity: item.quantity,
                        cost: item.cost,
                    })
                    .collect(),
            },
        ));
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), receipt.id));
        changes
            .periods
            .extend(PeriodTouch::stock(company_id, receipt.received_on));
        changes.new_receipts.push(NewInputReceipt {
            company_id,
            input_purchase_id: purchase.id(),
            receipt,
        });
        changes.input_purchases.push(Stored::Changed(purchase));
        match period_lock::commit(&self.repositories, changes).await {
            Err(UseCaseError::Repository(RepositoryError::Conflict(_))) => Err(purchase_changed()),
            outcome => outcome.map(|_| ()),
        }
    }
}

fn not_waiting(message: &str) -> UseCaseError {
    rule("input_purchase_not_waiting", message)
}

/// Each item of the receipt, with its product.
fn goods(purchase: &InputPurchase, items: &[InputReceiptItem]) -> Vec<(Uuid, InputReceiptItem)> {
    (1_i16..)
        .zip(purchase.items())
        .filter_map(|(line, bought)| {
            let item = items.iter().find(|item| item.line == line)?;
            Some((bought.product_id(), *item))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::Days;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
    use crate::application::usecases::fixtures::{Kit, date, decode, personal_values};
    use crate::application::usecases::input_purchase::register::{
        InputItemInput, RegisterInputPurchaseRequest, RegisterInputPurchaseUseCase,
    };
    use crate::application::usecases::input_purchase::undo::{
        UndoInputPurchaseRequest, UndoInputPurchaseUseCase,
    };
    use crate::application::usecases::title::InstallmentInput;
    use crate::enterprise::entities::input_delivery::InputUndo;

    const TON: i64 = 1_000_000;
    const RECEIVER: &[&str] = &["input_receipt:create"];

    /// On 2026-02-20, 3.000 kg for R$ 10.000,00.
    async fn bought(kit: &Kit, awaits_delivery: bool) -> InputPurchase {
        RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .with_receipts()
            .handle(
                &kit.owner(),
                RegisterInputPurchaseRequest {
                    supplier_id: kit.supplier,
                    invoice_number: None,
                    purchased_on: date("2026-02-20"),
                    category_id: kit.category("Combustível").id(),
                    items: vec![InputItemInput {
                        product_id: kit.diesel.id,
                        quantity: 3 * TON,
                        cost: 1_000_000,
                    }],
                    installments: Some(vec![InstallmentInput {
                        due_on: date("2026-05-10"),
                        amount: 1_000_000,
                    }]),
                    paid_from: None,
                    freight: None,
                    retry: None,
                    purchase_request_id: None,
                    purchase_request_version: None,
                    awaits_delivery,
                },
            )
            .await
            .unwrap()
            .data
    }

    fn came(purchase: Uuid, version: i64, day: &str, quantity: i64) -> ReceiveInputPurchaseRequest {
        ReceiveInputPurchaseRequest {
            id: purchase,
            version,
            received_on: date(day),
            excess_reason: None,
            items: vec![ReceivedItemInput { line: 1, quantity }],
            retry: None,
        }
    }

    async fn receive(
        kit: &Kit,
        actor: &Actor,
        request: ReceiveInputPurchaseRequest,
    ) -> Result<ReceiveInputPurchaseResponse, UseCaseError> {
        ReceiveInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, request)
            .await
    }

    /// The field or the code of the refusal.
    fn refusal(result: Result<ReceiveInputPurchaseResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Conflict { code, .. }) => code,
            Err(UseCaseError::PeriodClosed { .. }) => "period_closed",
            Err(UseCaseError::NotFound(entity)) => entity,
            Err(UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. }) => "forbidden",
            Err(error) => panic!("{error:?}"),
            Ok(_) => "received",
        }
    }

    #[tokio::test]
    async fn each_load_enters_the_stock_on_its_day_with_its_share_and_no_bill_changes() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let bills = kit.store.titles();
        let receiver = kit.member(RECEIVER);

        for (version, day) in [(0, "2026-03-05"), (1, "2026-02-10"), (2, "2026-03-20")] {
            let answer = receive(&kit, &receiver, came(id, version, day, TON))
                .await
                .unwrap();
            assert!(!answer.replayed);
            assert_eq!(answer.data.data.version(), version + 1);
        }

        let told: Vec<InputPurchaseRegistered> = kit.store.events().iter().map(decode).collect();
        let costs: Vec<i64> = told.iter().map(|event| event.items[0].cost).collect();
        assert_eq!(costs, [333_333, 333_333, 333_334]);
        assert_eq!(told[0].occurred_at, start_of(date("2026-03-05")));
        assert_eq!(told[0].items[0].quantity, TON);
        let state = kit.store.state();
        let mut receipts: Vec<Option<Uuid>> = state.input_deliveries[&id]
            .receipts
            .iter()
            .map(|receipt| Some(receipt.id))
            .collect();
        receipts.sort();
        let mut sent: Vec<Option<Uuid>> = told.iter().map(|event| event.input_receipt_id).collect();
        sent.sort();
        assert_eq!(sent, receipts);
        assert_eq!(
            state.input_deliveries[&id].receipts[0].received_by,
            receiver.user_id().unwrap()
        );
        drop(state);
        assert_eq!(kit.store.titles(), bills);
    }

    #[tokio::test]
    async fn what_passes_the_purchase_needs_a_reason_kept_as_personal_data() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let with_reason = |quantity: i64, reason: &str| ReceiveInputPurchaseRequest {
            excess_reason: Some(reason.to_string()),
            ..came(id, 0, "2026-03-05", quantity)
        };
        let receiver = kit.member(RECEIVER);

        for refused in [
            came(id, 0, "2026-03-05", 3 * TON + 1),
            with_reason(3 * TON + 1, " \n "),
            with_reason(TON, &"a".repeat(10_001)),
        ] {
            assert_eq!(
                refusal(receive(&kit, &receiver, refused).await),
                "excess_reason"
            );
        }
        assert!(kit.store.state().input_deliveries.is_empty());
        let answer = receive(&kit, &receiver, with_reason(3 * TON + 1, " Veio\na mais "))
            .await
            .unwrap();

        let receipt = &answer.data.deliveries.receipts[0];
        assert_eq!(receipt.excess_reason.as_deref(), Some("Veio\na mais"));
        assert_eq!(
            (receipt.items[0].excess, receipt.items[0].cost),
            (1, 1_000_000)
        );
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.action, "finance.input_receipt.register");
        assert_eq!(personal_values(&action), ["Veio\na mais"]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("input_purchase:read")
        );
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn a_reason_with_nothing_in_excess_is_not_kept() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();

        let answer = receive(
            &kit,
            &kit.owner(),
            ReceiveInputPurchaseRequest {
                excess_reason: Some("Veio a mais".to_string()),
                ..came(id, 0, "2026-03-05", TON)
            },
        )
        .await
        .unwrap();

        assert_eq!(answer.data.deliveries.receipts[0].excess_reason, None);
    }

    #[tokio::test]
    async fn only_a_purchase_that_waits_as_the_person_saw_it_is_received() {
        let kit = Kit::new();
        let entered = bought(&kit, false).await.id();
        let id = bought(&kit, true).await.id();
        let undone = bought(&kit, true).await.id();
        kit.store.seed(|state| {
            for purchase in &mut state.input_purchases {
                if purchase.id() == undone {
                    purchase.record_undo(InputUndo {
                        at: Utc::now(),
                        by: None,
                        reason: None,
                    });
                }
            }
        });
        let commits = kit.store.commits();
        let owner = kit.owner();

        for purchase in [entered, undone] {
            assert_eq!(
                refusal(receive(&kit, &owner, came(purchase, 0, "2026-03-05", TON)).await),
                "input_purchase_not_waiting"
            );
        }
        assert_eq!(
            refusal(receive(&kit, &owner, came(id, 1, "2026-03-05", TON)).await),
            "conflict"
        );
        let nothing = ReceiveInputPurchaseRequest {
            items: Vec::new(),
            ..came(id, 0, "2026-03-05", TON)
        };
        assert_eq!(refusal(receive(&kit, &owner, nothing).await), "items");
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn the_day_is_not_after_today_nor_in_a_closed_month_and_the_purchase_s_may_be_closed() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        kit.store.close_month(kit.company_id, date("2026-02-01"));
        kit.store.close_month(kit.company_id, date("2026-03-01"));
        let owner = kit.owner();
        let tomorrow = ReceiveInputPurchaseRequest {
            received_on: today() + Days::new(1),
            ..came(id, 0, "2026-03-31", TON)
        };

        assert_eq!(
            refusal(receive(&kit, &owner, tomorrow).await),
            "received_on"
        );
        assert_eq!(
            refusal(receive(&kit, &owner, came(id, 0, "2026-03-31", TON)).await),
            "period_closed"
        );
        assert_eq!(
            refusal(receive(&kit, &owner, came(id, 0, "2026-04-01", TON)).await),
            "received"
        );
    }

    #[tokio::test]
    async fn a_removed_product_is_received_and_one_deleted_for_good_is_not() {
        let mut kit = Kit::new();
        let products =
            Arc::new(FakeProductCatalog::default().with(kit.company_id, kit.diesel.clone()));
        kit.ports.products = products.clone();
        let id = bought(&kit, true).await.id();
        let other = bought(&kit, true).await.id();
        let owner = kit.owner();

        products.remove(kit.diesel.id);
        let labels = receive(&kit, &owner, came(id, 0, "2026-03-05", TON))
            .await
            .unwrap()
            .data
            .labels;
        assert_eq!(
            labels
                .product(kit.diesel.id)
                .map(|product| product.name.as_str()),
            Some(kit.diesel.name.as_str())
        );
        assert!(labels.product_removed(kit.diesel.id));

        products.purge(kit.diesel.id);
        let commits = kit.store.commits();
        assert_eq!(
            refusal(receive(&kit, &owner, came(other, 0, "2026-03-05", TON)).await),
            "product"
        );
        assert_eq!(kit.store.commits(), commits);
        let undone = UndoInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &owner,
                UndoInputPurchaseRequest {
                    id: other,
                    version: 0,
                    reason: "Não vem mais".to_string(),
                },
            )
            .await;
        assert!(undone.is_ok());
    }

    #[tokio::test]
    async fn the_same_key_saves_one_receipt_until_it_is_undone() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let receiver = kit.member(RECEIVER);
        let retry = RequestKey {
            key: Uuid::now_v7(),
            request_hash: "same".to_string(),
        };
        let keyed = || ReceiveInputPurchaseRequest {
            retry: Some(retry.clone()),
            ..came(id, 0, "2026-03-05", TON)
        };

        receive(&kit, &receiver, keyed()).await.unwrap();
        let again = receive(&kit, &receiver, keyed()).await.unwrap();
        let keyless = receive(&kit, &receiver, came(id, 0, "2026-03-05", TON)).await;

        assert!(again.replayed);
        assert_eq!(again.data.deliveries.receipts.len(), 1);
        assert_eq!(refusal(keyless), "conflict");
        assert_eq!(kit.store.events().len(), 1);
        kit.store.seed(|state| {
            for receipt in &mut state.input_deliveries.get_mut(&id).unwrap().receipts {
                receipt.undone = Some(InputUndo {
                    at: Utc::now(),
                    by: None,
                    reason: None,
                });
            }
        });
        assert_eq!(
            refusal(receive(&kit, &receiver, keyed()).await),
            "idempotency_record_removed"
        );
    }

    #[tokio::test]
    async fn only_a_person_of_the_company_with_the_permission_receives() {
        let kit = Kit::new();
        let id = bought(&kit, true).await.id();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["input_receipt:create".to_string()].into(),
        );
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        let buyer = kit.member(&["input_purchase:create", "input_purchase:read"]);

        for refused in [key, assistant, buyer] {
            assert_eq!(
                refusal(receive(&kit, &refused, came(id, 0, "2026-03-05", TON)).await),
                "forbidden"
            );
        }
        let stranger = Kit::new().owner();
        assert_eq!(
            refusal(receive(&kit, &stranger, came(id, 0, "2026-03-05", TON)).await),
            "input_purchase"
        );
    }
}
