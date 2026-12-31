use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::transaction_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{transaction_of_bill, transaction_on_card};
use crate::application::usecases::contract_advance::refuse_entry_of_advance;
use crate::application::usecases::intercompany::transaction_from_payment;
use crate::application::usecases::partner_credit::transaction_of_credit;
use crate::application::usecases::period_lock;
use crate::application::usecases::{Repositories, refuse_hidden_pay, rule};
use crate::enterprise::entities::settlement::explained_reversal;
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

/// Every reversal says why (FIN-16, user, 2026-12-29). Off, a call without the reason reverses all
/// the same.
pub const REVERSAL_REASON_REQUIRED: bool = true;

pub struct RemoveTransactionRequest {
    pub id: Uuid,
}

pub struct RemoveTransactionResponse {
    pub data: Transaction,
}

pub struct RemoveTransactionUseCase {
    repositories: Repositories,
    reason: Option<String>,
    reason_required: bool,
}

impl RemoveTransactionUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            reason: None,
            reason_required: REVERSAL_REASON_REQUIRED,
        }
    }

    /// Why the person reverses it (FIN-P6, user, 2026-12-29): it stays with the entry.
    pub fn explaining(mut self, reason: Option<String>) -> Self {
        self.reason = reason;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTransactionRequest,
    ) -> Result<RemoveTransactionResponse, UseCaseError> {
        actor.require("transaction:delete")?;
        let reason = match &self.reason {
            Some(reason) => Some(explained_reversal(reason)?),
            None if self.reason_required => Some(explained_reversal("")?),
            None => None,
        };
        refuse_hidden_pay(&self.repositories, actor, request.id, "transaction").await?;

        let transaction = self
            .repositories
            .transactions
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let removed = match transaction.origin() {
            TransactionOrigin::Settlement(_) => {
                return Err(rule(
                    "transaction_from_settlement",
                    "Este lançamento é de uma baixa: estorne a baixa para removê-lo.",
                ));
            }
            TransactionOrigin::Intercompany(_) => {
                return Err(transaction_from_payment());
            }
            TransactionOrigin::CardBill(_) => return Err(transaction_of_bill()),
            TransactionOrigin::CardRefund(_) => return Err(transaction_on_card()),
            TransactionOrigin::CreditReturn(_) => return Err(transaction_of_credit()),
            TransactionOrigin::Manual(_) => {
                if self
                    .repositories
                    .credit_cards
                    .is_interest(actor.company_id(), transaction.id())
                    .await?
                {
                    return Err(transaction_of_bill());
                }
                if self
                    .repositories
                    .credit_cards
                    .entry_of(actor.company_id(), transaction.id())
                    .await?
                    .is_some()
                {
                    return Err(transaction_on_card());
                }
                refuse_entry_of_advance(&self.repositories, actor.company_id(), transaction.id())
                    .await?;
                vec![transaction.clone()]
            }
            TransactionOrigin::Transfer(transfer_id) => {
                self.repositories
                    .transactions
                    .of_transfer(actor.company_id(), transfer_id)
                    .await?
            }
        };

        let mut changes = Changes::default();
        let mut data = transaction.clone();
        for mut side in removed {
            let before = transaction_json(&side);
            side.reverse(reason.clone());
            let mut after = transaction_json(&side);
            let mut personal = vec!["/description"];
            if let Some(reason) = &reason {
                after["reversal_reason"] = json!(reason);
                personal.push("/reversal_reason");
            }
            let mut action = ActionPerformed::new(
                actor,
                "finance.transaction.remove",
                "transaction",
                side.id(),
            )
            .before(before)
            .after(after)
            .personal_fields(personal);
            if reason.is_some() {
                action = action.read_permission("transaction:read");
            }
            changes.actions.push(action);
            if side.id() == transaction.id() {
                data = side.clone();
            }
            changes.transactions.push(Stored::Changed(side));
        }
        period_lock::commit(&self.repositories, changes).await?;

        Ok(RemoveTransactionResponse { data })
    }
}

#[cfg(test)]
impl RemoveTransactionUseCase {
    /// Reverses as the versions before the rule did.
    pub fn without_reason_required(mut self) -> Self {
        self.reason_required = false;
        self
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::account::transfer::{
        TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::entities::transaction::TransactionDraft;
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    const REASON: &str = "Lancei a conta de luz duas vezes.";

    #[tokio::test]
    async fn removes_a_manual_transaction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let transaction = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        let removed = RemoveTransactionUseCase::new(kit.repositories.clone())
            .explaining(Some(REASON.to_string()))
            .handle(
                &kit.member(&["transaction:delete"]),
                RemoveTransactionRequest {
                    id: transaction.id(),
                },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(kit.store.state().transactions[0].is_removed());
    }

    #[tokio::test]
    async fn removing_a_side_of_a_transfer_removes_both() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        let transfer = TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                TransferBetweenAccountsRequest {
                    retry: None,
                    from_account_id: cash.id(),
                    to_account_id: bank.id(),
                    amount: 100,
                    occurred_on: date("2026-03-10"),
                    description: "Depósito".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        reversed(&kit, transfer.incoming.id(), Some(REASON))
            .await
            .unwrap();

        assert!(
            kit.store
                .state()
                .transactions
                .iter()
                .all(|transaction| transaction.is_removed())
        );
    }

    async fn reversed(kit: &Kit, id: Uuid, reason: Option<&str>) -> Result<(), UseCaseError> {
        RemoveTransactionUseCase::new(kit.repositories.clone())
            .explaining(reason.map(str::to_string))
            .handle(&kit.owner(), RemoveTransactionRequest { id })
            .await
            .map(|_| ())
    }

    fn asks_the_reason(result: &Result<(), UseCaseError>) -> bool {
        matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "reason",
                ..
            }))
        )
    }

    #[tokio::test]
    async fn the_reason_stays_with_the_entry_and_in_the_audit() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let entry = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        reversed(&kit, entry.id(), Some(REASON)).await.unwrap();

        let saved = kit.store.state().transactions[0].clone();
        assert!(saved.is_removed());
        assert_eq!(saved.reversal_reason(), Some(REASON));
        let actions = kit.store.actions();
        assert_eq!(
            actions[0].after.as_ref().unwrap()["reversal_reason"],
            REASON
        );
        assert_typed_text_is_personal(&actions[0], &["Lançamento", REASON]);
        assert_eq!(
            actions[0].read_permission.as_deref(),
            Some("transaction:read")
        );
        assert!(matches!(
            reversed(&kit, entry.id(), Some(REASON)).await,
            Err(UseCaseError::NotFound("transaction"))
        ));
    }

    #[tokio::test]
    async fn no_reason_or_a_short_one_changes_nothing() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let entry = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");
        let commits = kit.store.commits();

        for reason in [None, Some(""), Some("engano"), Some("  engano!  ")] {
            let result = reversed(&kit, entry.id(), reason).await;
            assert!(asks_the_reason(&result), "{result:?}");
        }

        assert_eq!(kit.store.commits(), commits);
        assert!(!kit.store.state().transactions[0].is_removed());
    }

    #[tokio::test]
    async fn without_the_rule_an_entry_is_reversed_without_a_reason() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let entry = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        RemoveTransactionUseCase::new(kit.repositories.clone())
            .without_reason_required()
            .handle(&kit.owner(), RemoveTransactionRequest { id: entry.id() })
            .await
            .unwrap();

        let saved = kit.store.state().transactions[0].clone();
        assert!(saved.is_removed());
        assert_eq!(saved.reversal_reason(), None);
    }

    #[tokio::test]
    async fn a_closed_month_keeps_the_entry_whatever_the_reason() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let entry = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");
        kit.store
            .close_period(kit.company_id, account.id(), date("2026-03-01"));

        let result = reversed(&kit, entry.id(), Some(REASON)).await;

        assert!(
            matches!(result, Err(UseCaseError::PeriodClosed { .. })),
            "{result:?}"
        );
        assert!(!kit.store.state().transactions[0].is_removed());
    }

    #[tokio::test]
    async fn a_settlement_transaction_is_removed_only_with_its_settlement() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let transaction = Transaction::new(TransactionDraft {
            company_id: kit.company_id,
            account_id: account.id(),
            direction: CashDirection::In,
            amount: 100,
            occurred_on: date("2026-03-10"),
            description: "Baixa",
            origin: TransactionOrigin::Settlement(Uuid::now_v7()),
        })
        .unwrap();
        kit.store
            .seed(|state| state.transactions.push(transaction.clone()));

        assert!(matches!(
            reversed(&kit, transaction.id(), Some(REASON)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "transaction_from_settlement",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn requires_transaction_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveTransactionUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["transaction:create"]),
                    RemoveTransactionRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("transaction:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_before_and_after() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let transaction = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        reversed(&kit, transaction.id(), Some(REASON))
            .await
            .unwrap();

        let actions = kit.store.actions();
        assert_eq!(actions.len(), 1);
        assert!(actions[0].before.is_some() && actions[0].after.is_some());
        assert_typed_text_is_personal(&actions[0], &["Lançamento"]);
        assert!(actions[0].subject_ids.is_empty());
    }

    #[tokio::test]
    async fn removing_a_transfer_audits_the_description_of_each_side() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        let transfer = TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                TransferBetweenAccountsRequest {
                    retry: None,
                    from_account_id: cash.id(),
                    to_account_id: bank.id(),
                    amount: 100,
                    occurred_on: date("2026-03-10"),
                    description: "Depósito do caixa".to_string(),
                },
            )
            .await
            .unwrap()
            .data;
        let registered = kit.store.actions().len();

        reversed(&kit, transfer.incoming.id(), Some(REASON))
            .await
            .unwrap();

        let removals = kit.store.actions().split_off(registered);
        assert_eq!(removals.len(), 2);
        for removal in &removals {
            assert_eq!(removal.action, "finance.transaction.remove");
            assert_typed_text_is_personal(removal, &["Depósito do caixa"]);
            assert!(removal.subject_ids.is_empty());
        }
    }

    #[tokio::test]
    async fn both_sides_of_a_transfer_keep_the_reason() {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 0);
        let bank = kit.account("Sicredi", 0);
        let transfer = TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                TransferBetweenAccountsRequest {
                    retry: None,
                    from_account_id: cash.id(),
                    to_account_id: bank.id(),
                    amount: 100,
                    occurred_on: date("2026-03-10"),
                    description: "Depósito".to_string(),
                },
            )
            .await
            .unwrap()
            .data;

        reversed(
            &kit,
            transfer.outgoing.id(),
            Some("Transferi para a conta errada."),
        )
        .await
        .unwrap();

        let state = kit.store.state();
        assert_eq!(state.transactions.len(), 2);
        assert!(state.transactions.iter().all(|side| {
            side.is_removed() && side.reversal_reason() == Some("Transferi para a conta errada.")
        }));
        let removals: Vec<_> = state
            .actions
            .iter()
            .filter(|action| action.action == "finance.transaction.remove")
            .collect();
        assert_eq!(removals.len(), 2);
        assert!(
            removals
                .iter()
                .all(|action| action.read_permission.as_deref() == Some("transaction:read"))
        );
    }
}
