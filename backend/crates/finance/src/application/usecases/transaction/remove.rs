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
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct RemoveTransactionRequest {
    pub id: Uuid,
}

pub struct RemoveTransactionResponse {
    pub data: Transaction,
}

pub struct RemoveTransactionUseCase {
    repositories: Repositories,
}

impl RemoveTransactionUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTransactionRequest,
    ) -> Result<RemoveTransactionResponse, UseCaseError> {
        actor.require("transaction:delete")?;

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
            side.remove();
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.transaction.remove",
                    "transaction",
                    side.id(),
                )
                .before(before)
                .after(transaction_json(&side))
                .personal_fields(["/description"]),
            );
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
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::account::transfer::{
        TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::entities::transaction::TransactionDraft;
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn removes_a_manual_transaction() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let transaction = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-03-10");

        let removed = RemoveTransactionUseCase::new(kit.repositories.clone())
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

        RemoveTransactionUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveTransactionRequest {
                    id: transfer.incoming.id(),
                },
            )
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
            RemoveTransactionUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.owner(),
                    RemoveTransactionRequest {
                        id: transaction.id()
                    }
                )
                .await,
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

        RemoveTransactionUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveTransactionRequest {
                    id: transaction.id(),
                },
            )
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

        RemoveTransactionUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                RemoveTransactionRequest {
                    id: transfer.incoming.id(),
                },
            )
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
}
