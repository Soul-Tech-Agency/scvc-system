use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, PeriodScope, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::account::transfer::{
    TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
};
use shared_kernel::events::ActionPerformed;

use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::account::register::{
    RegisterAccountRequest, RegisterAccountUseCase,
};
use crate::application::usecases::account::update::{UpdateAccountRequest, UpdateAccountUseCase};
use crate::application::usecases::commercial::PaidFromInput;
use crate::application::usecases::employee_payment::register::{
    RegisterEmployeePaymentRequest, RegisterEmployeePaymentUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::input_purchase::register::{
    InputItemInput, RegisterInputPurchaseRequest, RegisterInputPurchaseUseCase,
};
use crate::application::usecases::period_lock::refusal_of;
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
use crate::application::usecases::transaction::register::{
    RegisterTransactionRequest, RegisterTransactionUseCase,
};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::application::usecases::transaction::update::{
    UpdateTransactionRequest, UpdateTransactionUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::settlement::IntercompanySettlementDraft;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period_touch::ClosedPeriod;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const LOCKED_TEXT: &str = "A conta Caixa está fechada em 10/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.";

const OPENING_TEXT: &str = "Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura.";

fn refusal<T>(result: Result<T, UseCaseError>) -> (String, PeriodScope, NaiveDate, Option<Uuid>) {
    match result {
        Err(UseCaseError::PeriodClosed {
            message,
            scope,
            month,
            account_id,
        }) => (message, scope, month, account_id),
        Err(other) => panic!("expected period_closed, got {other:?}"),
        Ok(_) => panic!("expected period_closed, got a success"),
    }
}

fn refused_text<T>(result: Result<T, UseCaseError>) -> String {
    refusal(result).0
}

struct Locked {
    kit: Kit,
    cash: Account,
}

impl Locked {
    fn new() -> Self {
        let kit = Kit::new();
        let cash = kit.account("Caixa", 100_000);
        Self { kit, cash }
    }

    fn close(&self, account: &Account, month: &str) {
        self.kit
            .store
            .close_period(self.kit.company_id, account.id(), date(month));
    }

    fn owner(&self) -> Actor {
        self.kit.owner()
    }

    fn commits(&self) -> usize {
        self.kit.store.commits()
    }

    fn register_request(&self, occurred_on: &str) -> RegisterTransactionRequest {
        RegisterTransactionRequest {
            card_id: None,
            installments: None,
            retry: None,
            account_id: self.cash.id(),
            direction: "out".to_string(),
            amount: 5_000,
            occurred_on: date(occurred_on),
            description: "Conta de luz".to_string(),
            category_id: self.kit.expense().id(),
            planting_id: None,
        }
    }

    async fn register(&self, occurred_on: &str) -> Result<(), UseCaseError> {
        RegisterTransactionUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(&self.owner(), self.register_request(occurred_on))
            .await
            .map(drop)
    }

    fn update_request(&self, id: Uuid, version: i64) -> UpdateTransactionRequest {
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

    async fn update(&self, request: UpdateTransactionRequest) -> Result<(), UseCaseError> {
        UpdateTransactionUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(&self.owner(), request)
            .await
            .map(drop)
    }

    async fn transfer(&self, to: &Account, occurred_on: &str) -> Result<Uuid, UseCaseError> {
        TransferBetweenAccountsUseCase::new(self.kit.repositories.clone())
            .handle(
                &self.owner(),
                TransferBetweenAccountsRequest {
                    retry: None,
                    from_account_id: self.cash.id(),
                    to_account_id: to.id(),
                    amount: 1_000,
                    occurred_on: date(occurred_on),
                    description: "Troco".to_string(),
                },
            )
            .await
            .map(|response| response.data.outgoing.id())
    }

    async fn settle(&self, title: &Title, settled_on: &str) -> Result<Settlement, UseCaseError> {
        RegisterSettlementUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: self.cash.id(),
                    amount: 1_000,
                    interest: 0,
                    discount: 0,
                    settled_on: date(settled_on),
                },
            )
            .await
            .map(|response| response.data)
    }

    fn title(&self) -> Title {
        self.kit
            .manual_title(TitleKind::Payable, "2026-10-10", 1_000)
    }

    fn title_request(&self, id: Uuid) -> UpdateTitleRequest {
        UpdateTitleRequest {
            id,
            version: None,
            description: None,
            category_id: None,
            installments: None,
            planting_id: None,
            partner_id: None,
        }
    }

    async fn update_title(&self, request: UpdateTitleRequest) -> Result<(), UseCaseError> {
        UpdateTitleUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(&self.owner(), request)
            .await
            .map(drop)
    }

    fn account_request(&self) -> UpdateAccountRequest {
        UpdateAccountRequest {
            id: self.cash.id(),
            name: None,
            kind: None,
            bank: None,
            opening_balance: None,
            opening_on: None,
        }
    }

    async fn update_account(&self, request: UpdateAccountRequest) -> Result<(), UseCaseError> {
        UpdateAccountUseCase::new(self.kit.repositories.clone())
            .handle(&self.owner(), request)
            .await
            .map(drop)
    }
}

#[tokio::test]
async fn a_manual_transaction_on_a_closed_month_is_refused_with_the_account_text() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked.register("2026-10-31").await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.commits(), 0);
    assert!(locked.kit.store.state().transactions.is_empty());
}

#[tokio::test]
async fn a_manual_transaction_before_the_first_closed_month_is_refused_too() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked.register("2026-08-15").await;

    assert_eq!(
        refused_text(refused),
        "A conta Caixa está fechada em 08/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn a_manual_transaction_after_the_last_closed_month_passes() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    locked.register("2026-11-01").await.unwrap();

    assert_eq!(locked.kit.store.state().transactions.len(), 1);
}

#[tokio::test]
async fn an_account_with_no_close_is_free() {
    let locked = Locked::new();

    locked.register("2026-10-31").await.unwrap();

    assert_eq!(locked.commits(), 1);
}

#[tokio::test]
async fn another_company_s_close_locks_nothing_here() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_period(Uuid::now_v7(), locked.cash.id(), date("2026-10-01"));

    locked.register("2026-10-10").await.unwrap();

    assert_eq!(locked.commits(), 1);
}

#[tokio::test]
async fn the_permission_is_checked_before_the_lock() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    let refused =
        RegisterTransactionUseCase::new(locked.kit.repositories.clone(), locked.kit.ports.clone())
            .handle(
                &locked.kit.member(&["transaction:read"]),
                locked.register_request("2026-10-10"),
            )
            .await;

    assert!(matches!(refused, Err(UseCaseError::Forbidden(_))));
}

#[tokio::test]
async fn moving_a_manual_transaction_into_a_closed_month_is_refused() {
    let locked = Locked::new();
    let open = locked
        .kit
        .manual_transaction(&locked.cash, CashDirection::Out, 5_000, "2026-11-10");
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked
        .update(UpdateTransactionRequest {
            occurred_on: Some(date("2026-10-20")),
            ..locked.update_request(open.id(), open.version())
        })
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn moving_a_manual_transaction_out_of_a_closed_month_is_refused() {
    let locked = Locked::new();
    let closed =
        locked
            .kit
            .manual_transaction(&locked.cash, CashDirection::Out, 5_000, "2026-10-10");
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked
        .update(UpdateTransactionRequest {
            occurred_on: Some(date("2026-11-10")),
            ..locked.update_request(closed.id(), closed.version())
        })
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn changing_the_amount_of_a_manual_transaction_in_a_closed_month_is_refused() {
    let locked = Locked::new();
    let closed =
        locked
            .kit
            .manual_transaction(&locked.cash, CashDirection::Out, 5_000, "2026-10-10");
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked
        .update(UpdateTransactionRequest {
            amount: Some(6_000),
            ..locked.update_request(closed.id(), closed.version())
        })
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.kit.store.state().transactions[0].amount(), 5_000);
}

#[tokio::test]
async fn removing_a_manual_transaction_in_a_closed_month_is_refused() {
    let locked = Locked::new();
    let closed =
        locked
            .kit
            .manual_transaction(&locked.cash, CashDirection::Out, 5_000, "2026-10-10");
    locked.close(&locked.cash, "2026-10-01");

    let refused = RemoveTransactionUseCase::new(locked.kit.repositories.clone())
        .handle(
            &locked.owner(),
            RemoveTransactionRequest { id: closed.id() },
        )
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert!(!locked.kit.store.state().transactions[0].is_removed());
}

#[tokio::test]
async fn a_transfer_into_a_closed_account_is_refused() {
    let locked = Locked::new();
    let bank = locked.kit.account("Sicredi", 0);
    locked.close(&bank, "2026-10-01");

    let refused = locked.transfer(&bank, "2026-10-05").await;

    assert_eq!(
        refused_text(refused),
        "A conta Sicredi está fechada em 10/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn correcting_a_transfer_with_a_closed_side_is_refused() {
    let locked = Locked::new();
    let bank = locked.kit.account("Sicredi", 0);
    let outgoing = locked.transfer(&bank, "2026-10-05").await.unwrap();
    locked.close(&bank, "2026-10-01");
    let version = locked.kit.store.state().transactions[0].version();

    let refused = locked
        .update(UpdateTransactionRequest {
            amount: Some(2_000),
            ..locked.update_request(outgoing, version)
        })
        .await;

    assert_eq!(
        refused_text(refused),
        "A conta Sicredi está fechada em 10/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(locked.commits(), 1);
}

#[tokio::test]
async fn removing_a_transfer_with_a_closed_side_is_refused() {
    let locked = Locked::new();
    let bank = locked.kit.account("Sicredi", 0);
    let outgoing = locked.transfer(&bank, "2026-10-05").await.unwrap();
    locked.close(&bank, "2026-10-01");

    let refused = RemoveTransactionUseCase::new(locked.kit.repositories.clone())
        .handle(&locked.owner(), RemoveTransactionRequest { id: outgoing })
        .await;

    refused_text(refused);
    assert!(
        locked
            .kit
            .store
            .state()
            .transactions
            .iter()
            .all(|transaction| !transaction.is_removed())
    );
}

#[tokio::test]
async fn a_settlement_on_a_closed_month_is_refused_and_leaves_the_title_open() {
    let locked = Locked::new();
    let title = locked.title();
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked.settle(&title, "2026-10-10").await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    let state = locked.kit.store.state();
    assert!(state.settlements.is_empty());
    assert!(!state.titles[0].has_settlements());
}

#[tokio::test]
async fn correcting_a_settlement_into_a_closed_month_is_refused() {
    let locked = Locked::new();
    let title = locked.title();
    let settlement = locked.settle(&title, "2026-11-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");

    let refused =
        UpdateSettlementUseCase::new(locked.kit.repositories.clone(), locked.kit.ports.clone())
            .handle(
                &locked.owner(),
                UpdateSettlementRequest {
                    card_id: None,
                    id: settlement.id(),
                    version: None,
                    account_id: None,
                    amount: None,
                    interest: None,
                    discount: None,
                    settled_on: Some(date("2026-10-30")),
                },
            )
            .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(
        locked.kit.store.state().settlements[0].settled_on(),
        date("2026-11-10")
    );
}

#[tokio::test]
async fn the_estorno_of_a_settlement_in_a_closed_month_is_refused() {
    let locked = Locked::new();
    let title = locked.title();
    let settlement = locked.settle(&title, "2026-10-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");

    let refused =
        RemoveSettlementUseCase::new(locked.kit.repositories.clone(), locked.kit.ports.clone())
            .handle(
                &locked.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    let state = locked.kit.store.state();
    assert!(state.settlements[0].deleted_at().is_none());
    assert!(!state.transactions[0].is_removed());
}

#[tokio::test]
async fn an_input_purchase_paid_from_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");
    let kit = &locked.kit;

    let refused = RegisterInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &locked.owner(),
            RegisterInputPurchaseRequest {
                retry: None,
                supplier_id: kit.supplier,
                invoice_number: None,
                purchased_on: date("2026-10-10"),
                category_id: kit.category("Combustível").id(),
                items: vec![InputItemInput {
                    product_id: kit.diesel.id,
                    quantity: 2_000_000,
                    cost: 1_200_000,
                }],
                installments: None,
                paid_from: Some(PaidFromInput {
                    card_id: None,
                    installments: None,
                    account_id: locked.cash.id(),
                    settled_on: date("2026-10-10"),
                }),
                freight: None,
                purchase_request_id: None,
                purchase_request_version: None,
            },
        )
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn an_employee_payment_paid_from_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");
    let kit = &locked.kit;
    let jose = kit.employee("José");

    let refused = RegisterEmployeePaymentUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &locked.owner(),
            RegisterEmployeePaymentRequest {
                retry: None,
                employee_id: jose,
                kind: Some("salary".to_string()),
                reference_month: Some("2026-09".to_string()),
                amount: 250_000,
                days: None,
                category_id: kit.category("Salários").id(),
                notes: None,
                due_on: None,
                paid_from: Some(PaidFromInput {
                    card_id: None,
                    installments: None,
                    account_id: locked.cash.id(),
                    settled_on: date("2026-10-05"),
                }),
            },
        )
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert!(kit.store.state().employee_payments.is_empty());
}

#[tokio::test]
async fn the_opening_balance_of_an_account_with_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked
        .update_account(UpdateAccountRequest {
            opening_balance: Some(50_000),
            ..locked.account_request()
        })
        .await;

    assert_eq!(refused_text(refused), OPENING_TEXT);
    assert_eq!(
        locked.kit.store.state().accounts[0].opening_balance(),
        100_000
    );
}

#[tokio::test]
async fn the_opening_date_of_an_account_with_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    let refused = locked
        .update_account(UpdateAccountRequest {
            opening_on: Some(date("2026-02-01")),
            ..locked.account_request()
        })
        .await;

    assert_eq!(refused_text(refused), OPENING_TEXT);
    assert_eq!(locked.commits(), 0);
}

#[tokio::test]
async fn renaming_an_account_with_a_closed_month_stays_free() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");

    locked
        .update_account(UpdateAccountRequest {
            name: Some("Caixa da loja".to_string()),
            ..locked.account_request()
        })
        .await
        .unwrap();

    assert_eq!(locked.kit.store.state().accounts[0].name(), "Caixa da loja");
}

#[tokio::test]
async fn the_category_of_a_title_paid_in_a_closed_month_does_not_change() {
    let locked = Locked::new();
    let title = locked.title();
    locked.settle(&title, "2026-10-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");
    let taxes = locked.kit.category("Impostos");

    let refused = locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(
        locked.kit.store.state().titles[0].category_id(),
        title.category_id()
    );
}

#[tokio::test]
async fn the_planting_of_a_title_paid_in_a_closed_month_does_not_change() {
    let locked = Locked::new();
    let title = locked.title();
    locked.settle(&title, "2026-10-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");
    let planting = locked.kit.planting("Talhão 3", false);

    let refused = locked
        .update_title(UpdateTitleRequest {
            planting_id: Some(Some(planting)),
            ..locked.title_request(title.id())
        })
        .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(locked.kit.store.state().titles[0].planting_id(), None);
}

#[tokio::test]
async fn the_description_of_a_title_paid_in_a_closed_month_stays_free() {
    let locked = Locked::new();
    let title = locked.title();
    locked.settle(&title, "2026-10-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");

    locked
        .update_title(UpdateTitleRequest {
            description: Some("Conta de luz da sede".to_string()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();

    assert_eq!(
        locked.kit.store.state().titles[0].description(),
        "Conta de luz da sede"
    );
}

#[tokio::test]
async fn the_category_of_a_title_with_no_settlement_on_a_locked_date_stays_free() {
    let locked = Locked::new();
    let title = locked.title();
    locked.settle(&title, "2026-11-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");
    let taxes = locked.kit.category("Impostos");

    locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();

    assert_eq!(locked.kit.store.state().titles[0].category_id(), taxes.id());
}

#[tokio::test]
async fn a_title_with_no_settlement_stays_free_on_a_locked_due_date() {
    let locked = Locked::new();
    let title = locked.title();
    locked.close(&locked.cash, "2026-10-01");
    let taxes = locked.kit.category("Impostos");

    locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();

    assert_eq!(locked.kit.store.state().titles[0].category_id(), taxes.id());
}

#[test]
fn only_the_catalog_s_writers_create_or_change_a_transaction() {
    use std::path::Path;

    fn visit(dir: &Path, root: &Path, hits: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, root, hits);
                continue;
            }
            let name = path.to_string_lossy().to_string();
            if !name.ends_with(".rs") || name.ends_with("tests.rs") || name.contains("fixtures") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            let squashed = code.split_whitespace().collect::<Vec<_>>().join(" ");
            if squashed.contains(".transactions .push(")
                || squashed.contains(".transactions.push(")
                || squashed.contains(".transactions.extend(")
                || squashed.contains("transactions: vec![")
            {
                hits.push(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                );
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/application/usecases");
    let mut hits = Vec::new();
    visit(&root, &root, &mut hits);
    hits.sort();
    assert_eq!(
        hits,
        [
            "account/transfer.rs",
            "card/charge.rs",
            "card/pay_bill.rs",
            "card/refund.rs",
            "card/remove_entry.rs",
            "card/remove_payment.rs",
            "commercial.rs",
            "intercompany/refund.rs",
            "intercompany/register.rs",
            "intercompany/remove.rs",
            "intercompany/remove_refund.rs",
            "settlement/register.rs",
            "settlement/remove.rs",
            "settlement/update.rs",
            "transaction/register.rs",
            "transaction/remove.rs",
            "transaction/update.rs",
        ]
    );
}

#[test]
fn every_catalog_writer_commits_through_the_period_lock() {
    for (file, guard) in [
        ("account/transfer.rs", "period_lock::commit("),
        ("card/pay_bill.rs", "period_lock::commit("),
        ("card/remove_payment.rs", "period_lock::commit("),
        ("account/register.rs", "period_lock::commit_opening("),
        ("account/update.rs", "period_lock::commit_opening("),
        ("input_purchase/register.rs", "period_lock::commit("),
        ("employee_payment/register.rs", "period_lock::commit("),
        ("intercompany/register.rs", "counterparties.check("),
        ("intercompany/remove.rs", "counterparties.check("),
        ("intercompany/refund.rs", "counterparties.check("),
        ("intercompany/remove_refund.rs", "counterparties.check("),
        ("settlement/register.rs", "period_lock::commit("),
        ("settlement/remove.rs", "period_lock::commit("),
        ("settlement/update.rs", "period_lock::commit("),
        ("title/update.rs", "period_lock::commit("),
        ("transaction/register.rs", "period_lock::commit("),
        ("transaction/remove.rs", "period_lock::commit("),
        ("transaction/update.rs", "period_lock::commit("),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/application/usecases")
            .join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        assert!(code.contains(guard), "{file}");
        assert!(
            !code.contains("unit_of_work.commit(") || guard == "counterparties.check(",
            "{file} commits around the period lock"
        );
    }
}

#[tokio::test]
async fn correcting_a_settlement_out_of_a_closed_month_is_refused() {
    let locked = Locked::new();
    let title = locked.title();
    let settlement = locked.settle(&title, "2026-10-10").await.unwrap();
    locked.close(&locked.cash, "2026-10-01");

    let refused =
        UpdateSettlementUseCase::new(locked.kit.repositories.clone(), locked.kit.ports.clone())
            .handle(
                &locked.owner(),
                UpdateSettlementRequest {
                    card_id: None,
                    id: settlement.id(),
                    version: None,
                    account_id: None,
                    amount: None,
                    interest: None,
                    discount: None,
                    settled_on: Some(date("2026-11-10")),
                },
            )
            .await;

    assert_eq!(refused_text(refused), LOCKED_TEXT);
    assert_eq!(
        locked.kit.store.state().settlements[0].settled_on(),
        date("2026-10-10")
    );
}

fn register_account_request(opening_on: &str) -> RegisterAccountRequest {
    RegisterAccountRequest {
        name: "Sicredi Principal".to_string(),
        kind: "cash".to_string(),
        bank: None,
        opening_balance: 50_000,
        opening_on: date(opening_on),
    }
}

async fn register_account(locked: &Locked, opening_on: &str) -> Result<(), UseCaseError> {
    RegisterAccountUseCase::new(locked.kit.repositories.clone())
        .handle(&locked.owner(), register_account_request(opening_on))
        .await
        .map(drop)
}

#[tokio::test]
async fn a_new_account_in_a_closed_month_names_the_latest_closed_month() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-09-01"));
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));
    let accounts = locked.kit.store.state().accounts.len();

    let (message, scope, month, account_id) =
        refusal(register_account(&locked, "2026-09-15").await);

    assert_eq!(
        message,
        "O mês 10/2026 está fechado no financeiro. Escolha uma data de um mês aberto."
    );
    assert_eq!(
        (scope, month, account_id),
        (PeriodScope::Month, date("2026-10-01"), None)
    );
    assert_eq!(locked.kit.store.state().accounts.len(), accounts);
}

#[tokio::test]
async fn a_new_account_in_an_open_month_before_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));

    let (_, scope, month, _) = refusal(register_account(&locked, "2026-07-01").await);

    assert_eq!((scope, month), (PeriodScope::Month, date("2026-10-01")));
}

#[tokio::test]
async fn a_new_account_after_the_last_closed_month_passes() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));

    register_account(&locked, "2026-11-01").await.unwrap();
}

#[tokio::test]
async fn another_company_s_month_close_leaves_a_new_account_free() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(Uuid::now_v7(), date("2026-10-01"));

    register_account(&locked, "2026-10-01").await.unwrap();
}

#[tokio::test]
async fn the_new_account_holds_every_month_from_its_opening_to_now() {
    let locked = Locked::new();

    register_account(&locked, "2026-01-10").await.unwrap();

    assert_eq!(locked.commits(), 1);
}

#[tokio::test]
async fn moving_the_opening_date_into_a_closed_month_is_refused_with_the_month_text() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-03-01"));

    let refused = locked
        .update_account(UpdateAccountRequest {
            opening_on: Some(date("2026-03-10")),
            ..locked.account_request()
        })
        .await;

    let (message, scope, month, _) = refusal(refused);
    assert_eq!(
        message,
        "O mês 03/2026 está fechado no financeiro. Escolha uma data de um mês aberto."
    );
    assert_eq!((scope, month), (PeriodScope::Month, date("2026-03-01")));
}

#[tokio::test]
async fn moving_the_opening_date_out_of_a_closed_month_is_refused() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-01-01"));

    let refused = locked
        .update_account(UpdateAccountRequest {
            opening_on: Some(date("2026-02-01")),
            ..locked.account_request()
        })
        .await;

    assert_eq!(refusal(refused).1, PeriodScope::Month);
}

#[tokio::test]
async fn an_account_with_account_closes_answers_the_account_text_first() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));

    let refused = locked
        .update_account(UpdateAccountRequest {
            opening_balance: Some(1),
            ..locked.account_request()
        })
        .await;

    let (message, scope, month, account_id) = refusal(refused);
    assert_eq!(message, OPENING_TEXT);
    assert_eq!(
        (scope, month, account_id),
        (
            PeriodScope::Account,
            date("2026-10-01"),
            Some(locked.cash.id())
        )
    );
}

fn intercompany_settlement(locked: &Locked, title: &Title, settled_on: &str) {
    let settlement = Settlement::intercompany(IntercompanySettlementDraft {
        company_id: locked.kit.company_id,
        payment_id: Uuid::now_v7(),
        title_id: title.id(),
        installment_number: 1,
        amount: 1_000,
        interest: 0,
        discount: 0,
        settled_on: date(settled_on),
    })
    .unwrap();
    let paid = locked.kit.pay(title, 1_000);
    locked
        .kit
        .store
        .seed(|state| state.settlements.push(settlement));
    drop(paid);
}

const TITLE_TEXT: &str = "O mês 09/2026 está fechado no financeiro. Um dono precisa reabrir o mês para mudar a categoria ou o talhão.";

#[tokio::test]
async fn the_category_under_an_intercompany_payment_in_a_closed_month_does_not_change() {
    let locked = Locked::new();
    let title = locked.title();
    intercompany_settlement(&locked, &title, "2026-09-20");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-09-01"));
    let taxes = locked.kit.category("Impostos");

    let refused =
        UpdateTitleUseCase::new(locked.kit.repositories.clone(), locked.kit.ports.clone())
            .handle(
                &locked.kit.member(&["title:update"]),
                UpdateTitleRequest {
                    category_id: Some(taxes.id()),
                    ..locked.title_request(title.id())
                },
            )
            .await;

    let (message, scope, month, account_id) = refusal(refused);
    assert_eq!(message, TITLE_TEXT);
    assert_eq!(
        (scope, month, account_id),
        (PeriodScope::Month, date("2026-09-01"), None)
    );
    assert_eq!(
        locked.kit.store.state().titles[0].category_id(),
        title.category_id()
    );
}

#[tokio::test]
async fn an_owner_reads_reabra_for_the_planting_under_an_intercompany_payment() {
    let locked = Locked::new();
    let title = locked.title();
    intercompany_settlement(&locked, &title, "2026-09-20");
    intercompany_settlement(&locked, &title, "2026-08-05");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-08-01"));
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-09-01"));
    let planting = locked.kit.planting("Talhão 3", false);

    let refused = locked
        .update_title(UpdateTitleRequest {
            planting_id: Some(Some(planting)),
            ..locked.title_request(title.id())
        })
        .await;

    let (message, _, month, _) = refusal(refused);
    assert_eq!(
        message,
        "Reabra o mês 08/2026 para mudar a categoria ou o talhão."
    );
    assert_eq!(month, date("2026-08-01"));
}

#[tokio::test]
async fn the_settlement_s_month_decides_not_the_due_date() {
    let locked = Locked::new();
    let title = locked.title();
    intercompany_settlement(&locked, &title, "2026-11-05");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));
    let taxes = locked.kit.category("Impostos");

    locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn the_description_under_an_intercompany_payment_in_a_closed_month_stays_free() {
    let locked = Locked::new();
    let title = locked.title();
    intercompany_settlement(&locked, &title, "2026-09-20");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-09-01"));

    locked
        .update_title(UpdateTitleRequest {
            description: Some("Peças do secador".to_string()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn another_company_s_month_close_leaves_the_category_free() {
    let locked = Locked::new();
    let title = locked.title();
    intercompany_settlement(&locked, &title, "2026-09-20");
    locked
        .kit
        .store
        .close_month(Uuid::now_v7(), date("2026-09-01"));
    let taxes = locked.kit.category("Impostos");

    locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_settlement_with_an_account_under_a_closed_horizon_answers_the_account_text() {
    let locked = Locked::new();
    let title = locked.title();
    locked.settle(&title, "2026-10-10").await.unwrap();
    intercompany_settlement(&locked, &title, "2026-09-20");
    locked.close(&locked.cash, "2026-10-01");
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-09-01"));
    let taxes = locked.kit.category("Impostos");

    let refused = locked
        .update_title(UpdateTitleRequest {
            category_id: Some(taxes.id()),
            ..locked.title_request(title.id())
        })
        .await;

    let (message, scope, _, _) = refusal(refused);
    assert_eq!(message, LOCKED_TEXT);
    assert_eq!(scope, PeriodScope::Account);
}

#[tokio::test]
async fn a_writer_outside_the_period_lock_still_answers_period_closed() {
    let locked = Locked::new();
    locked.close(&locked.cash, "2026-10-01");
    let transaction = Transaction::new(TransactionDraft {
        company_id: locked.kit.company_id,
        account_id: locked.cash.id(),
        direction: CashDirection::Out,
        amount: 1_000,
        occurred_on: date("2026-10-10"),
        description: "Conta de luz",
        origin: TransactionOrigin::Manual(locked.kit.expense().id()),
    })
    .unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &locked.owner(),
        "finance.test",
        "transaction",
        transaction.id(),
    ));
    changes.transactions.push(Stored::New(transaction));

    let refused: Result<bool, UseCaseError> = locked
        .kit
        .repositories
        .unit_of_work
        .commit(changes)
        .await
        .map_err(UseCaseError::from);

    let (message, scope, month, account_id) = refusal(refused);
    assert_eq!(message, LOCKED_TEXT);
    assert_eq!(
        (scope, month, account_id),
        (
            PeriodScope::Account,
            date("2026-10-01"),
            Some(locked.cash.id())
        )
    );
}

#[test]
fn an_unknown_account_reads_a_neutral_sentence() {
    let account_id = Uuid::now_v7();

    let error = refusal_of(
        ClosedPeriod::Account {
            account_id,
            month: date("2026-10-01"),
        },
        None,
        false,
    );

    let (message, scope, _, id) = refusal::<()>(Err(error.into()));
    assert_eq!(
        message,
        "A conta está fechada em 10/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!((scope, id), (PeriodScope::Account, Some(account_id)));
}

#[tokio::test]
async fn a_closed_month_refuses_only_the_restored_account() {
    let locked = Locked::new();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));
    locked.register("2026-10-10").await.unwrap();
    locked.kit.store.seed(|state| {
        let account = state
            .accounts
            .iter_mut()
            .find(|account| account.id() == locked.cash.id())
            .unwrap();
        account.remove();
        account.bring_back();
    });
    let commits = locked.commits();

    let (message, scope, month, account_id) = refusal(locked.register("2026-10-10").await);

    assert_eq!(
        message,
        "O mês 10/2026 está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês."
    );
    assert_eq!(
        (scope, month, account_id),
        (PeriodScope::Month, date("2026-10-01"), None)
    );
    assert_eq!(locked.commits(), commits);
    locked.register("2026-11-10").await.unwrap();
}

#[tokio::test]
async fn an_entry_of_a_removed_account_is_not_undone_and_a_closed_month_answers_first() {
    let locked = Locked::new();
    locked.register("2026-10-10").await.unwrap();
    locked.register("2026-11-10").await.unwrap();
    locked
        .kit
        .store
        .close_month(locked.kit.company_id, date("2026-10-01"));
    locked.kit.store.seed(|state| {
        state
            .accounts
            .iter_mut()
            .find(|account| account.id() == locked.cash.id())
            .unwrap()
            .remove();
    });
    let id_on = |day: &str| {
        locked
            .kit
            .store
            .state()
            .transactions
            .iter()
            .find(|transaction| transaction.occurred_on() == date(day))
            .unwrap()
            .id()
    };
    let (in_closed, in_open) = (id_on("2026-10-10"), id_on("2026-11-10"));
    let undo = RemoveTransactionUseCase::new(locked.kit.repositories.clone());

    let refused = undo
        .handle(&locked.owner(), RemoveTransactionRequest { id: in_closed })
        .await;

    assert_eq!(refusal(refused).1, PeriodScope::Month);
    let refused = undo
        .handle(&locked.owner(), RemoveTransactionRequest { id: in_open })
        .await;
    assert!(
        matches!(
            &refused,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "account_id",
                ..
            }))
        ),
        "{:?}",
        refused.err()
    );
}
