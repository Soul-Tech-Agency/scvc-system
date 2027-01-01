use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{hide_advances, label_ids, transaction_json};
use crate::application::repositories::traits::transaction_repository::TransactionEntry;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::card::{transaction_of_bill, transaction_on_card};
use crate::application::usecases::contract_advance::{
    refuse_entry_of_advance, refuse_planting_of_advance,
};
use crate::application::usecases::intercompany::transaction_from_payment;
use crate::application::usecases::partner_credit::transaction_of_credit;
use crate::application::usecases::period_lock;
use crate::application::usecases::{
    Labels, Ports, Repositories, load_labels, named_category, refuse_hidden_pay, require_planting,
    rule,
};
use crate::enterprise::entities::transaction::{Transaction, TransactionCorrection, other_shape};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

pub const MONEY_EDIT_ENDED: &str = "Conta, valor, data e entrada ou saída de um lançamento não são mais corrigidos. Estorne o lançamento e registre outro.";

/// What moves a balance is accepted only when equal to what is saved, for the screens of the
/// versions before, which send every field.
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
        refuse_hidden_pay(&self.repositories, actor, request.id, "transaction").await?;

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
                    "Este lançamento é de uma baixa: estorne a baixa e registre outra.",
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

        let mut entry = self
            .repositories
            .transactions
            .entry(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("transaction"))?;
        hide_advances(actor, std::slice::from_mut(&mut entry));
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
        check_money(
            request,
            &stored,
            [(request.account_id, stored.account_id())],
        )?;
        let stored_category = stored.origin().category_id().unwrap_or_default();
        let category_id = request.category_id.unwrap_or(stored_category);
        if category_id != stored_category {
            refuse_entry_of_advance(&self.repositories, actor.company_id(), stored.id()).await?;
            let category = named_category(&self.repositories, actor, category_id).await?;
            stored.direction().check_category(category.kind())?;
        }
        let planting_id = request.planting_id.unwrap_or(stored.planting_id());

        let mut corrected = stored.clone();
        let changed = corrected.correct(TransactionCorrection {
            account_id: stored.account_id(),
            amount: stored.amount(),
            occurred_on: stored.occurred_on(),
            description: request
                .description
                .as_deref()
                .unwrap_or(stored.description()),
            category_id,
            planting_id,
        })?;
        if planting_id != stored.planting_id() {
            if planting_id.is_some() {
                refuse_planting_of_advance(&self.repositories, actor.company_id(), stored.id())
                    .await?;
            }
            require_planting(
                self.ports.plantings.as_ref(),
                actor.company_id(),
                planting_id,
            )
            .await?;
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
        check_money(
            request,
            addressed,
            [
                (request.from_account_id, outgoing.account_id()),
                (request.to_account_id, incoming.account_id()),
            ],
        )?;
        let description = request
            .description
            .as_deref()
            .unwrap_or(outgoing.description());

        let mut out_after = outgoing.clone();
        let mut in_after = incoming.clone();
        let out_changed = out_after.correct_transfer_side(
            outgoing.account_id(),
            outgoing.amount(),
            outgoing.occurred_on(),
            description,
        )?;
        let in_changed = in_after.correct_transfer_side(
            incoming.account_id(),
            incoming.amount(),
            incoming.occurred_on(),
            description,
        )?;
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
}

fn check_money<const ACCOUNTS: usize>(
    request: &UpdateTransactionRequest,
    stored: &Transaction,
    accounts: [(Option<Uuid>, Uuid); ACCOUNTS],
) -> Result<(), UseCaseError> {
    let direction = request
        .direction
        .as_deref()
        .map(str::parse::<CashDirection>)
        .transpose()?;
    let moves = direction.is_some_and(|direction| direction != stored.direction())
        || request
            .amount
            .is_some_and(|amount| amount != stored.amount())
        || request
            .occurred_on
            .is_some_and(|occurred_on| occurred_on != stored.occurred_on())
        || accounts
            .into_iter()
            .any(|(sent, saved)| sent.is_some_and(|sent| sent != saved));
    if moves {
        return Err(rule("transaction_edit_ended", MONEY_EDIT_ENDED));
    }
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

    fn ended(result: Result<UpdateTransactionResponse, UseCaseError>) {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "transaction_edit_ended");
                assert_eq!(message, MONEY_EDIT_ENDED);
            }
            Err(other) => panic!("expected transaction_edit_ended, got {other:?}"),
            Ok(_) => panic!("expected transaction_edit_ended"),
        }
    }

    #[tokio::test]
    async fn what_moves_a_balance_is_never_corrected_on_a_manual_entry_or_a_transfer() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let brasil = kit.account("Banco do Brasil PF", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        let (outgoing, incoming) = transfer(&kit, &sicredi, &caixa).await;
        let before = kit.store.state().transactions.clone();

        for id in [out.id(), outgoing.id(), incoming.id()] {
            for request in [
                UpdateTransactionRequest {
                    amount: Some(900),
                    description: Some("Outra".to_string()),
                    ..change(id, 0)
                },
                UpdateTransactionRequest {
                    occurred_on: Some(date("2026-10-12")),
                    ..change(id, 0)
                },
            ] {
                ended(usecase(&kit).handle(&kit.owner(), request).await);
            }
        }
        for request in [
            UpdateTransactionRequest {
                direction: Some("in".to_string()),
                ..change(out.id(), 0)
            },
            UpdateTransactionRequest {
                account_id: Some(brasil.id()),
                ..change(out.id(), 0)
            },
            UpdateTransactionRequest {
                from_account_id: Some(brasil.id()),
                ..change(incoming.id(), 0)
            },
            UpdateTransactionRequest {
                to_account_id: Some(brasil.id()),
                ..change(outgoing.id(), 0)
            },
        ] {
            ended(usecase(&kit).handle(&kit.owner(), request).await);
        }
        assert_eq!(kit.store.state().transactions, before);
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn the_whole_form_of_an_old_screen_still_saves_the_description_and_the_category() {
        let kit = Kit::new();
        let sicredi = kit.account("Sicredi PJ", 0);
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        let (_, incoming) = transfer(&kit, &sicredi, &caixa).await;
        let repair = kit.category("Manutenção");
        remove_account(&kit, &caixa);

        let saved = usecase(&kit)
            .handle(
                &kit.member(&["transaction:update"]),
                UpdateTransactionRequest {
                    direction: Some("out".to_string()),
                    amount: Some(1_000),
                    occurred_on: Some(date("2026-10-10")),
                    account_id: Some(caixa.id()),
                    description: Some("Conserto do secador".to_string()),
                    category_id: Some(repair.id()),
                    ..change(out.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(saved.data.transaction.description(), "Conserto do secador");
        assert_eq!(saved.data.transaction.version(), 1);
        assert_eq!(saved.data.category_id, Some(repair.id()));

        let side = usecase(&kit)
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    amount: Some(500_000),
                    from_account_id: Some(sicredi.id()),
                    to_account_id: Some(caixa.id()),
                    description: Some("Retirada".to_string()),
                    ..change(incoming.id(), 0)
                },
            )
            .await
            .unwrap();
        assert_eq!(side.data.counterpart_account_id, Some(sicredi.id()));
        let state = kit.store.state();
        for side in &state.transactions {
            if side.origin() == incoming.origin() {
                assert_eq!(side.description(), "Retirada");
                assert_eq!((side.amount(), side.version()), (500_000, 1));
            }
        }
    }

    #[tokio::test]
    async fn the_description_and_the_category_follow_the_rules_of_register() {
        let kit = Kit::new();
        let caixa = kit.account("Caixa", 0);
        let out = kit.out_transaction(&caixa, 1_000, "2026-10-10", "Luz");
        let of_category = |category_id| UpdateTransactionRequest {
            category_id: Some(category_id),
            ..change(out.id(), 0)
        };

        let blank = UpdateTransactionRequest {
            description: Some("   ".to_string()),
            ..change(out.id(), 0)
        };
        let refused = usecase(&kit).handle(&kit.owner(), blank).await;
        assert_eq!(invalid_on(refused).0, "description");
        assert!(matches!(
            usecase(&kit)
                .handle(&kit.owner(), of_category(kit.income().id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
        let foreign = Kit::new().category("Manutenção");
        assert!(matches!(
            usecase(&kit)
                .handle(&kit.owner(), of_category(foreign.id()))
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
        assert_eq!(kit.store.commits(), 0);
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
                assert_eq!(
                    message,
                    "Este lançamento é de uma baixa: estorne a baixa e registre outra."
                );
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
                    description: Some("Luz do galpão".to_string()),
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
}
