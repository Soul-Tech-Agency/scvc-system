use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{label_ids, transaction_json};
use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{transaction_of_bill, transaction_on_card};
use crate::application::usecases::intercompany::transaction_from_payment;
use crate::application::usecases::period_lock;
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, require_planting, rule,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::transaction::{Transaction, TransactionCorrection, other_shape};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::text::DESCRIPTION;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub struct UpdateTransactionRequest {
    pub id: Uuid,
    pub version: i64,
    pub direction: Option<String>,
    pub amount: Option<i64>,
    pub occurred_on: Option<NaiveDate>,
    pub description: Option<String>,
    pub account_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub planting_id: Option<Option<Uuid>>,
    pub from_account_id: Option<Uuid>,
    pub to_account_id: Option<Uuid>,
}

pub struct UpdateTransactionResponse {
    pub data: TransactionEntry,
    pub labels: Labels,
}

pub struct UpdateTransactionUseCase {
    repositories: Repositories,
    ports: Ports,
}

fn stale() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict(
        "finance.transactions".to_string(),
    ))
}

impl UpdateTransactionUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTransactionRequest,
    ) -> Result<UpdateTransactionResponse, UseCaseError> {
        actor.require("transaction:update")?;

        let stored = self
            .repositories
            .transactions
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let changes = match stored.origin() {
            TransactionOrigin::Settlement(_) => {
                return Err(rule(
                    "transaction_from_settlement",
                    "Este lançamento é de uma baixa: corrija a baixa.",
                ));
            }
            TransactionOrigin::Intercompany(_) => {
                return Err(transaction_from_payment());
            }
            TransactionOrigin::CardBill(_) => return Err(transaction_of_bill()),
            TransactionOrigin::CardRefund(_) => return Err(transaction_on_card()),
            TransactionOrigin::Manual(_) => {
                if self
                    .repositories
                    .credit_cards
                    .is_interest(actor.company_id(), stored.id())
                    .await?
                {
                    return Err(transaction_of_bill());
                }
                if self
                    .repositories
                    .credit_cards
                    .entry_of(actor.company_id(), stored.id())
                    .await?
                    .is_some()
                {
                    return Err(transaction_on_card());
                }
                self.manual(actor, &request, stored).await?
            }
            TransactionOrigin::Transfer(transfer_id) => {
                self.transfer(actor, &request, transfer_id).await?
            }
        };
        if let Some(changes) = changes {
            period_lock::commit(&self.repositories, changes).await?;
        }

        let entry = self
            .repositories
            .transactions
            .entry(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&entry)),
        )
        .await?;
        Ok(UpdateTransactionResponse {
            data: entry,
            labels,
        })
    }

    async fn manual(
        &self,
        actor: &Actor,
        request: &UpdateTransactionRequest,
        stored: Transaction,
    ) -> Result<Option<Changes>, UseCaseError> {
        if request.version != stored.version() {
            return Err(stale());
        }
        if request.from_account_id.is_some() {
            return Err(other_shape("from_account_id").into());
        }
        if request.to_account_id.is_some() {
            return Err(other_shape("to_account_id").into());
        }
        check_direction(request, stored.direction())?;
        let amount = request.amount.unwrap_or(stored.amount());
        let description = request
            .description
            .clone()
            .unwrap_or_else(|| stored.description().to_string());
        check_values(amount, &description)?;

        let account_id = request.account_id.unwrap_or(stored.account_id());
        let saved = self.saved_account(actor, stored.account_id()).await?;
        let account = if account_id == saved.id() {
            saved.clone()
        } else {
            self.live_account(actor, account_id).await?
        };
        let stored_category = stored.origin().category_id().unwrap_or_default();
        let category_id = request.category_id.unwrap_or(stored_category);
        if category_id != stored_category {
            let category = self
                .repositories
                .categories
                .find(actor.company_id(), category_id)
                .await?
                .ok_or(UseCaseError::NotFound("category"))?;
            stored.direction().check_category(category.kind())?;
        }
        saved.check_balance_kept(account_id != saved.id() || amount != stored.amount())?;
        let planting_id = request.planting_id.unwrap_or(stored.planting_id());
        let occurred_on = request.occurred_on.unwrap_or(stored.occurred_on());

        let mut corrected = stored.clone();
        let changed = corrected.correct(TransactionCorrection {
            account_id: account.id(),
            amount,
            occurred_on,
            description: &description,
            category_id,
            planting_id,
        })?;
        if planting_id != stored.planting_id() {
            require_planting(&self.ports, actor.company_id(), planting_id).await?;
        }
        // C5(a): a legacy row dated before its account's opening can still be
        // corrected in other fields; the opening is re-checked only when the
        // date or the account moves (the infra writer does the same).
        if account.id() != stored.account_id() || occurred_on != stored.occurred_on() {
            account.check_date(occurred_on, "occurred_on")?;
        }
        if !changed {
            return Ok(None);
        }

        let action = ActionPerformed::new(
            actor,
            "finance.transaction.update",
            "transaction",
            stored.id(),
        )
        .before(transaction_json(&stored))
        .after(transaction_json(&corrected))
        .personal_fields(["/description"]);
        let mut changes = Changes::audited(action);
        changes.transactions.push(Stored::Changed(corrected));
        Ok(Some(changes))
    }

    async fn transfer(
        &self,
        actor: &Actor,
        request: &UpdateTransactionRequest,
        transfer_id: Uuid,
    ) -> Result<Option<Changes>, UseCaseError> {
        let sides = self
            .repositories
            .transactions
            .of_transfer(actor.company_id(), transfer_id)
            .await?;
        let (Some(outgoing), Some(incoming)) = (
            sides
                .iter()
                .find(|side| side.direction() == CashDirection::Out),
            sides
                .iter()
                .find(|side| side.direction() == CashDirection::In),
        ) else {
            return Err(UseCaseError::NotFound("transaction"));
        };
        if sides.len() != 2 || sides.iter().any(|side| side.version() != request.version) {
            return Err(stale());
        }
        for (field, present) in [
            ("account_id", request.account_id.is_some()),
            ("category_id", request.category_id.is_some()),
            ("planting_id", request.planting_id.is_some()),
        ] {
            if present {
                return Err(other_shape(field).into());
            }
        }
        let addressed = if request.id == outgoing.id() {
            outgoing
        } else {
            incoming
        };
        check_direction(request, addressed.direction())?;
        let amount = request.amount.unwrap_or(outgoing.amount());
        let description = request
            .description
            .clone()
            .unwrap_or_else(|| outgoing.description().to_string());
        check_values(amount, &description)?;

        let from_id = request.from_account_id.unwrap_or(outgoing.account_id());
        let to_id = request.to_account_id.unwrap_or(incoming.account_id());
        let saved_from = self.saved_account(actor, outgoing.account_id()).await?;
        let saved_to = self.saved_account(actor, incoming.account_id()).await?;
        let moves_money =
            amount != outgoing.amount() || from_id != saved_from.id() || to_id != saved_to.id();
        let from = if from_id == saved_from.id() {
            saved_from.clone()
        } else {
            self.live_account(actor, from_id).await?
        };
        let to = if to_id == saved_to.id() {
            saved_to.clone()
        } else {
            self.live_account(actor, to_id).await?
        };
        saved_from.check_balance_kept(moves_money)?;
        saved_to.check_balance_kept(moves_money)?;
        if from.id() == to.id() {
            return Err(invalid(
                "to_account_id",
                "Escolha uma conta de destino diferente da de origem.",
            ));
        }
        let occurred_on = request.occurred_on.unwrap_or(outgoing.occurred_on());
        // C5(a): each side re-checks its account's opening only when the date
        // or that side's account moves.
        if occurred_on != outgoing.occurred_on() || from.id() != outgoing.account_id() {
            from.check_date(occurred_on, "occurred_on")?;
        }
        if occurred_on != incoming.occurred_on() || to.id() != incoming.account_id() {
            to.check_date(occurred_on, "occurred_on")?;
        }

        let mut out_after = outgoing.clone();
        let mut in_after = incoming.clone();
        let out_changed =
            out_after.correct_transfer_side(from.id(), amount, occurred_on, &description)?;
        let in_changed =
            in_after.correct_transfer_side(to.id(), amount, occurred_on, &description)?;
        if !out_changed && !in_changed {
            return Ok(None);
        }

        let action =
            ActionPerformed::new(actor, "finance.transfer.update", "transfer", transfer_id)
                .before(json!({
                    "transfer_id": transfer_id,
                    "out": transaction_json(outgoing),
                    "in": transaction_json(incoming),
                }))
                .after(json!({
                    "transfer_id": transfer_id,
                    "out": transaction_json(&out_after),
                    "in": transaction_json(&in_after),
                }))
                .personal_fields(["/out/description", "/in/description"]);
        let mut changes = Changes::audited(action);
        let mut corrected = vec![out_after, in_after];
        corrected.sort_by_key(Transaction::id);
        changes
            .transactions
            .extend(corrected.into_iter().map(Stored::Changed));
        Ok(Some(changes))
    }

    async fn saved_account(&self, actor: &Actor, id: Uuid) -> Result<Account, UseCaseError> {
        self.repositories
            .accounts
            .find_any(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))
    }

    async fn live_account(&self, actor: &Actor, id: Uuid) -> Result<Account, UseCaseError> {
        self.repositories
            .accounts
            .find(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("account"))
    }
}

fn check_direction(
    request: &UpdateTransactionRequest,
    direction: CashDirection,
) -> Result<(), UseCaseError> {
    if let Some(requested) = &request.direction
        && requested.parse::<CashDirection>()? != direction
    {
        return Err(invalid(
            "direction",
            "Não é possível trocar entrada por saída. Remova o lançamento e lance de novo.",
        ));
    }
    Ok(())
}

fn check_values(amount: i64, description: &str) -> Result<(), UseCaseError> {
    capped_money("amount", amount)?;
    if amount <= 0 {
        return Err(invalid("amount", "O valor deve ser maior que zero."));
    }
    DESCRIPTION.required(description)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::account::transfer::{
        TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, date, personal_values};
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::value_objects::account_kind::AccountKind;

    fn change(id: Uuid, version: i64) -> UpdateTransactionRequest {
        UpdateTransactionRequest {
            id,
            version,
            direction: None,
            amount: None,
            occurred_on: None,
            description: None,
            account_id: None,
            category_id: None,
            planting_id: None,
            from_account_id: None,
            to_account_id: None,
        }
    }

    fn usecase(kit: &Kit) -> UpdateTransactionUseCase {
        UpdateTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn balance(kit: &Kit, account: &Account) -> i64 {
        account.opening_balance()
            + kit
                .store
                .state()
                .transactions
                .iter()
                .filter(|transaction| {
                    transaction.account_id() == account.id() && !transaction.is_removed()
                })
                .map(|transaction| transaction.signed_amount())
                .sum::<i64>()
    }

    fn remove_account(kit: &Kit, account: &Account) {
        let mut removed = account.clone();
        removed.remove();
        kit.store.seed(|state| {
            state.accounts.retain(|stored| stored.id() != removed.id());
            state.accounts.push(removed.clone());
        });
    }

    fn invalid_on(
        result: Result<UpdateTransactionResponse, UseCaseError>,
    ) -> (&'static str, String) {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
            Err(other) => panic!("expected invalid, got {other:?}"),
            Ok(_) => panic!("expected invalid"),
        }
    }

    async fn transfer(kit: &Kit, from: &Account, to: &Account) -> (Transaction, Transaction) {
        let made = TransferBetweenAccountsUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                TransferBetweenAccountsRequest {
                    retry: None,
                    from_account_id: from.id(),
                    to_account_id: to.id(),
                    amount: 500_000,
                    occurred_on: date("2026-10-10"),
                    description: "Transferência".to_string(),
                },
            )
            .await
            .unwrap()
            .data;
        (made.outgoing, made.incoming)
    }

    #[tokio::test]
    async fn ac_1_a_manual_out_is_corrected_in_place_and_both_balances_follow() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 100_000);
        let caixa = kit.account("Caixa", 0);
        let energy = kit.out_transaction(&sicredi, 85_000, "2026-10-10", "Conta de energia");
        let repair = kit.category("Manutenção");

        let response = usecase(&kit)
            .handle(
                &kit.member(&["transaction:update"]),
                UpdateTransactionRequest {
                    amount: Some(58_000),
                    occurred_on: Some(date("2026-10-12")),
                    description: Some("Conserto do secador".to_string()),
                    category_id: Some(repair.id()),
                    account_id: Some(caixa.id()),
                    ..change(energy.id(), 0)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.transaction.id(), energy.id());
        assert_eq!(response.data.transaction.version(), 1);
        assert_eq!(response.data.transaction.amount(), 58_000);
        assert_eq!(response.data.category_id, Some(repair.id()));
        assert_eq!(response.labels.account(caixa.id()), Some("Caixa"));
        assert_eq!(balance(&kit, &sicredi), 100_000);
        assert_eq!(balance(&kit, &caixa), -58_000);
        assert_eq!(kit.store.state().transactions.len(), 1);
    }

    #[tokio::test]
    async fn ac_2_the_planting_of_a_manual_out_is_set_and_cleared_never_on_an_in() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Pulverização");
        let planting = kit.planting("Talhão A", false);
        let gone = kit.planting("Talhão B", true);

        let set = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    planting_id: Some(Some(planting)),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(set.data.transaction.planting_id(), Some(planting));
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        planting_id: Some(Some(gone)),
                        ..change(out.id(), 1)
                    },
                )
                .await,
            Err(UseCaseError::NotFound("planting"))
        ));
        let cleared = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    planting_id: Some(None),
                    ..change(out.id(), 1)
                },
            )
            .await
            .unwrap();
        assert_eq!(cleared.data.transaction.planting_id(), None);

        let incoming = kit.manual_transaction(&caixa, CashDirection::In, 1_000, "2026-10-10");
        assert_eq!(
            invalid_on(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        UpdateTransactionRequest {
                            planting_id: Some(Some(planting)),
                            ..change(incoming.id(), 0)
                        },
                    )
                    .await
            )
            .0,
            "planting_id"
        );
    }

    #[tokio::test]
    async fn ac_3_the_direction_never_changes_and_the_category_keeps_its_kind() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");

        let (field, message) = invalid_on(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        direction: Some("in".to_string()),
                        ..change(out.id(), 0)
                    },
                )
                .await,
        );
        assert_eq!(field, "direction");
        assert_eq!(
            message,
            "Não é possível trocar entrada por saída. Remova o lançamento e lance de novo."
        );
        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    direction: Some("out".to_string()),
                    description: Some("Luz de outubro".to_string()),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        category_id: Some(kit.income().id()),
                        ..change(out.id(), 1)
                    },
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn ac_4_the_new_values_follow_the_rules_of_register() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        let late = Account::new(
            kit.company_id,
            "Conta nova",
            AccountKind::Cash,
            None,
            0,
            date("2026-10-11"),
        )
        .unwrap();
        kit.store.seed(|state| state.accounts.push(late.clone()));
        let other = Kit::new();
        let foreign_account = other.account("Outra", 0);
        let foreign_category = other.category("Manutenção");

        for (request, field) in [
            (
                UpdateTransactionRequest {
                    amount: Some(0),
                    ..change(out.id(), 0)
                },
                "amount",
            ),
            (
                UpdateTransactionRequest {
                    amount: Some(10_000_000_000_001),
                    ..change(out.id(), 0)
                },
                "amount",
            ),
            (
                UpdateTransactionRequest {
                    description: Some("   ".to_string()),
                    ..change(out.id(), 0)
                },
                "description",
            ),
            (
                UpdateTransactionRequest {
                    occurred_on: Some(date("2025-12-31")),
                    ..change(out.id(), 0)
                },
                "occurred_on",
            ),
            (
                UpdateTransactionRequest {
                    account_id: Some(late.id()),
                    ..change(out.id(), 0)
                },
                "occurred_on",
            ),
        ] {
            assert_eq!(
                invalid_on(usecase(&kit).handle(&kit.owner(), request).await).0,
                field
            );
        }
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        account_id: Some(foreign_account.id()),
                        ..change(out.id(), 0)
                    },
                )
                .await,
            Err(UseCaseError::NotFound("account"))
        ));
        assert!(matches!(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        category_id: Some(foreign_category.id()),
                        ..change(out.id(), 0)
                    },
                )
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn ac_5_a_transfer_is_corrected_from_its_in_side_both_rows_in_one_commit() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let brasil = kit.account("Banco do Brasil PF", 0);
        let (outgoing, incoming) = transfer(&kit, &sicredi, &caixa).await;

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    amount: Some(450_000),
                    occurred_on: Some(date("2026-10-11")),
                    description: Some("Retirada".to_string()),
                    to_account_id: Some(brasil.id()),
                    ..change(incoming.id(), 0)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.transaction.id(), incoming.id());
        assert_eq!(response.data.counterpart_account_id, Some(sicredi.id()));
        assert_eq!(kit.store.commits(), 2);
        {
            let state = kit.store.state();
            assert_eq!(state.transactions.len(), 2);
            for side in &state.transactions {
                assert_eq!(side.origin(), outgoing.origin());
                assert_eq!(side.amount(), 450_000);
                assert_eq!(side.occurred_on(), date("2026-10-11"));
                assert_eq!(side.description(), "Retirada");
                assert_eq!(side.version(), 1);
            }
        }
        assert_eq!(balance(&kit, &sicredi), -450_000);
        assert_eq!(balance(&kit, &caixa), 0);
        assert_eq!(balance(&kit, &brasil), 450_000);

        let (field, message) = invalid_on(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        from_account_id: Some(brasil.id()),
                        ..change(outgoing.id(), 1)
                    },
                )
                .await,
        );
        assert_eq!(field, "to_account_id");
        assert_eq!(
            message,
            "Escolha uma conta de destino diferente da de origem."
        );
    }

    #[tokio::test]
    async fn ac_5_a_field_of_the_other_shape_is_refused_on_either_kind() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let (outgoing, _) = transfer(&kit, &sicredi, &caixa).await;
        let manual = kit.out_transaction(&caixa, 1, "2026-10-10", "Luz");

        for (request, field) in [
            (
                UpdateTransactionRequest {
                    account_id: Some(caixa.id()),
                    ..change(outgoing.id(), 0)
                },
                "account_id",
            ),
            (
                UpdateTransactionRequest {
                    category_id: Some(kit.expense().id()),
                    ..change(outgoing.id(), 0)
                },
                "category_id",
            ),
            (
                UpdateTransactionRequest {
                    planting_id: Some(None),
                    ..change(outgoing.id(), 0)
                },
                "planting_id",
            ),
            (
                UpdateTransactionRequest {
                    from_account_id: Some(caixa.id()),
                    ..change(manual.id(), 0)
                },
                "from_account_id",
            ),
            (
                UpdateTransactionRequest {
                    to_account_id: Some(caixa.id()),
                    ..change(manual.id(), 0)
                },
                "to_account_id",
            ),
        ] {
            let (got, message) = invalid_on(usecase(&kit).handle(&kit.owner(), request).await);
            assert_eq!(got, field);
            assert_eq!(message, "Este campo não vale para este tipo de lançamento.");
        }
    }

    #[tokio::test]
    async fn ac_6_a_settlements_transaction_is_corrected_through_its_settlement() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let settled =
            Transaction::new(crate::enterprise::entities::transaction::TransactionDraft {
                company_id: kit.company_id,
                account_id: caixa.id(),
                direction: CashDirection::In,
                amount: 100,
                occurred_on: date("2026-10-10"),
                description: "Venda",
                origin: TransactionOrigin::Settlement(Uuid::now_v7()),
            })
            .unwrap();
        kit.store
            .seed(|state| state.transactions.push(settled.clone()));

        match usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    version: 9,
                    amount: Some(1),
                    ..change(settled.id(), 9)
                },
            )
            .await
        {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "transaction_from_settlement");
                assert_eq!(message, "Este lançamento é de uma baixa: corrija a baixa.");
            }
            Err(other) => panic!("expected transaction_from_settlement, got {other:?}"),
            Ok(_) => panic!("expected transaction_from_settlement"),
        }
    }

    #[tokio::test]
    async fn ac_7_a_removed_unknown_or_foreign_transaction_is_not_found() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let mut removed = kit.out_transaction(&caixa, 1, "2026-10-10", "Luz");
        removed.remove();
        kit.store.seed(|state| {
            state
                .transactions
                .retain(|stored| stored.id() != removed.id());
            state.transactions.push(removed.clone());
        });
        let other = Kit::new();
        let foreign = other.out_transaction(&other.account("Outra", 0), 1, "2026-10-10", "Luz");

        for id in [removed.id(), Uuid::now_v7(), foreign.id()] {
            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        UpdateTransactionRequest {
                            amount: Some(2),
                            ..change(id, 0)
                        },
                    )
                    .await,
                Err(UseCaseError::NotFound("transaction"))
            ));
        }
        assert_eq!(other.store.state().transactions[0].amount(), 1);
    }

    #[tokio::test]
    async fn ac_8_a_stale_version_is_a_conflict_on_either_shape() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let manual = kit.out_transaction(&caixa, 1, "2026-10-10", "Luz");
        let (_, incoming) = transfer(&kit, &sicredi, &caixa).await;

        for id in [manual.id(), incoming.id()] {
            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.owner(),
                        UpdateTransactionRequest {
                            amount: Some(0),
                            ..change(id, 1)
                        },
                    )
                    .await,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ));
        }
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn ac_9_requires_transaction_update_and_the_owner_always_can() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1, "2026-10-10", "Luz");

        for granted in [
            &["transaction:create"][..],
            &["transaction:delete"][..],
            &["transaction:read", "settlement:update"][..],
        ] {
            assert!(matches!(
                usecase(&kit)
                    .handle(
                        &kit.member(granted),
                        UpdateTransactionRequest {
                            amount: Some(2),
                            ..change(Uuid::now_v7(), 0)
                        },
                    )
                    .await,
                Err(UseCaseError::Forbidden("transaction:update"))
            ));
        }
        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    amount: Some(2),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn ac_10_one_audit_record_per_correction_with_both_snapshots() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let manual = kit.out_transaction(&caixa, 1, "2026-10-10", "Luz");
        let (outgoing, incoming) = transfer(&kit, &sicredi, &caixa).await;

        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    description: Some("Luz do galpão".to_string()),
                    ..change(manual.id(), 0)
                },
            )
            .await
            .unwrap();
        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    description: Some("Retirada".to_string()),
                    ..change(outgoing.id(), 0)
                },
            )
            .await
            .unwrap();

        let actions = kit.store.actions();
        let manual_action = actions
            .iter()
            .find(|action| action.action == "finance.transaction.update")
            .unwrap();
        assert_eq!(manual_action.entity, "transaction");
        assert_eq!(manual_action.entity_id, manual.id());
        assert_eq!(manual_action.personal_fields, ["/description"]);
        assert_eq!(manual_action.before.as_ref().unwrap()["description"], "Luz");
        assert_eq!(
            manual_action.after.as_ref().unwrap()["description"],
            "Luz do galpão"
        );
        assert!(manual_action.subject_ids.is_empty());
        let transfers: Vec<_> = actions
            .iter()
            .filter(|action| action.action == "finance.transfer.update")
            .collect();
        assert_eq!(transfers.len(), 1);
        let transfer_action = transfers[0];
        assert_eq!(transfer_action.entity, "transfer");
        assert_eq!(
            Some(transfer_action.entity_id),
            outgoing.origin().origin_id()
        );
        assert_eq!(
            transfer_action.personal_fields,
            ["/out/description", "/in/description"]
        );
        let after = transfer_action.after.as_ref().unwrap();
        assert_eq!(after["out"]["id"], json!(outgoing.id()));
        assert_eq!(after["in"]["id"], json!(incoming.id()));
        assert_eq!(after["in"]["description"], "Retirada");
        assert!(personal_values(transfer_action).contains(&json!("Retirada")));
    }

    #[tokio::test]
    async fn a_body_that_changes_nothing_writes_nothing() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    amount: Some(1_000),
                    description: Some("Luz".to_string()),
                    account_id: Some(caixa.id()),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.transaction.version(), 0);
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn ac_34_a_manual_row_on_a_removed_account_keeps_that_balance() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let sicredi = kit.account("Sicredi PJ", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        remove_account(&kit, &caixa);

        for request in [
            UpdateTransactionRequest {
                amount: Some(900),
                ..change(out.id(), 0)
            },
            UpdateTransactionRequest {
                account_id: Some(sicredi.id()),
                ..change(out.id(), 0)
            },
        ] {
            let (field, message) = invalid_on(usecase(&kit).handle(&kit.owner(), request).await);
            assert_eq!(field, "account_id");
            assert_eq!(
                message,
                "A conta Caixa foi removida. Para mudar o valor ou a conta, restaure a conta antes."
            );
        }
        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    occurred_on: Some(date("2026-10-12")),
                    description: Some("Luz de outubro".to_string()),
                    category_id: Some(kit.category("Manutenção").id()),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.account(caixa.id()), Some("Caixa"));
        assert_eq!(balance(&kit, &caixa), -1_000);
    }

    #[tokio::test]
    async fn ac_34_a_transfer_with_a_removed_side_changes_only_date_and_description() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let brasil = kit.account("Banco do Brasil PF", 0);
        let (outgoing, incoming) = transfer(&kit, &sicredi, &caixa).await;
        remove_account(&kit, &caixa);

        for request in [
            UpdateTransactionRequest {
                amount: Some(1),
                ..change(outgoing.id(), 0)
            },
            UpdateTransactionRequest {
                from_account_id: Some(brasil.id()),
                ..change(outgoing.id(), 0)
            },
            UpdateTransactionRequest {
                to_account_id: Some(brasil.id()),
                ..change(incoming.id(), 0)
            },
        ] {
            let (field, message) = invalid_on(usecase(&kit).handle(&kit.owner(), request).await);
            assert_eq!(field, "account_id");
            assert!(message.starts_with("A conta Caixa foi removida."));
        }
        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    occurred_on: Some(date("2026-10-11")),
                    description: Some("Retirada".to_string()),
                    ..change(outgoing.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.account(caixa.id()), Some("Caixa"));
        assert_eq!(balance(&kit, &caixa), 500_000);
        assert_eq!(balance(&kit, &sicredi), -500_000);
    }

    /// Moves the stored opening of an account past its rows, as legacy data
    /// written before the opening rule can be.
    fn reopen(kit: &Kit, account: &Account, opening_on: &str) {
        let mut legacy = account.clone();
        legacy
            .reshape(
                legacy.kind(),
                legacy.bank().cloned(),
                legacy.opening_balance(),
                date(opening_on),
            )
            .unwrap();
        kit.store.seed(|state| {
            state.accounts.retain(|stored| stored.id() != legacy.id());
            state.accounts.push(legacy.clone());
        });
    }

    #[tokio::test]
    async fn c5_a_a_legacy_row_before_the_opening_keeps_its_date_while_other_fields_change() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        reopen(&kit, &caixa, "2026-11-01");

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    description: Some("Luz de outubro".to_string()),
                    amount: Some(1_200),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.transaction.description(), "Luz de outubro");
        assert_eq!(response.data.transaction.occurred_on(), date("2026-10-10"));

        let (field, message) = invalid_on(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        occurred_on: Some(date("2026-10-11")),
                        ..change(out.id(), 1)
                    },
                )
                .await,
        );
        assert_eq!(field, "occurred_on");
        assert_eq!(
            message,
            "A data não pode ser antes da abertura da conta (01/11/2026)."
        );
        usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    occurred_on: Some(date("2026-11-01")),
                    ..change(out.id(), 1)
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn c5_a_a_legacy_transfer_before_an_opening_keeps_its_date_while_other_fields_change() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let brasil = kit.account("Banco do Brasil PF", 0);
        let (outgoing, incoming) = transfer(&kit, &sicredi, &caixa).await;
        reopen(&kit, &caixa, "2026-11-01");

        let response = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    description: Some("Retirada".to_string()),
                    from_account_id: Some(brasil.id()),
                    ..change(incoming.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.transaction.description(), "Retirada");
        assert_eq!(balance(&kit, &brasil), -500_000);
        assert_eq!(balance(&kit, &caixa), 500_000);

        let (field, _) = invalid_on(
            usecase(&kit)
                .handle(
                    &kit.owner(),
                    UpdateTransactionRequest {
                        occurred_on: Some(date("2026-10-11")),
                        ..change(outgoing.id(), 1)
                    },
                )
                .await,
        );
        assert_eq!(field, "occurred_on");
    }
}
