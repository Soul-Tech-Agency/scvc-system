use std::path::Path;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::transaction_repository::TransactionFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::account::remove::{RemoveAccountRequest, RemoveAccountUseCase};
use crate::application::usecases::account::transfer::{
    TransferBetweenAccountsRequest, TransferBetweenAccountsUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::application::usecases::transaction::update::{
    UpdateTransactionRequest, UpdateTransactionUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{
    Transaction, TransactionCorrection, TransactionDraft,
};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const ROUNDS: usize = 12;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
    expense: Category,
    repair: Category,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        repositories
            .categories
            .ensure_defaults(
                kit.company_id,
                &defaults,
                &ActionPerformed::new(
                    &Caller::system(None),
                    "finance.test",
                    "company",
                    kit.company_id,
                ),
            )
            .await
            .unwrap();
        let find = |name: &str| {
            defaults
                .iter()
                .find(|category| category.name() == name)
                .unwrap()
                .clone()
        };
        let (expense, repair) = (find("Energia"), find("Manutenção"));
        Self {
            pool: pool.clone(),
            kit,
            repositories,
            expense,
            repair,
        }
    }

    fn owner(&self) -> Actor {
        self.kit.owner()
    }

    fn audited(&self, entity_id: Uuid) -> Changes {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            entity_id,
        ))
    }

    async fn account(&self, name: &str, opening_balance: i64) -> Account {
        self.account_opened(name, opening_balance, "2026-01-01")
            .await
    }

    async fn account_opened(&self, name: &str, opening_balance: i64, on: &str) -> Account {
        let account = Account::new(
            self.kit.company_id,
            name,
            AccountKind::Cash,
            None,
            opening_balance,
            date(on),
        )
        .unwrap();
        let mut changes = self.audited(account.id());
        changes.accounts.push(Stored::New(account.clone()));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap();
        account
    }

    async fn spend(&self, account: &Account, amount: i64, occurred_on: &str) -> Transaction {
        let transaction = Transaction::new(TransactionDraft {
            company_id: self.kit.company_id,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date(occurred_on),
            description: "Conta de energia",
            origin: TransactionOrigin::Manual(self.expense.id()),
        })
        .unwrap();
        let mut changes = self.audited(transaction.id());
        changes.transactions.push(Stored::New(transaction.clone()));
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap();
        transaction
    }

    async fn transfer(&self, from: &Account, to: &Account) -> (Transaction, Transaction) {
        let made = TransferBetweenAccountsUseCase::new(self.repositories.clone())
            .handle(
                &self.owner(),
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

    fn correction(&self) -> UpdateTransactionUseCase {
        UpdateTransactionUseCase::new(self.repositories.clone(), self.kit.ports.clone())
    }

    async fn balance(&self, account: &Account) -> i64 {
        let view = self
            .repositories
            .accounts
            .view(self.kit.company_id, account.id())
            .await
            .unwrap();
        match view {
            Some(view) => view.balance,
            None => sqlx::query_scalar(
                "SELECT (a.opening_balance + COALESCE(SUM(CASE WHEN t.direction = 'in'
                          THEN t.amount ELSE -t.amount END) FILTER (WHERE t.deleted_at IS NULL), 0))::bigint
                 FROM finance.accounts a LEFT JOIN finance.transactions t ON t.account_id = a.id
                 WHERE a.id = $1 GROUP BY a.opening_balance",
            )
            .bind(account.id())
            .fetch_one(&self.pool)
            .await
            .unwrap(),
        }
    }

    async fn row(&self, id: Uuid) -> (Uuid, i64, chrono::NaiveDate, String, i64) {
        sqlx::query_as(
            "SELECT account_id, amount, occurred_on, description, version
             FROM finance.transactions WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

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

fn is_conflict<T>(result: &Result<T, UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

#[sqlx::test(migrations = false)]
async fn a_correction_changes_the_description_and_the_category_and_no_balance(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 100_000).await;
    let energy = pg.spend(&sicredi, 85_000, "2026-10-10").await;

    let response = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                description: Some("Conserto do secador".to_string()),
                category_id: Some(pg.repair.id()),
                ..change(energy.id(), 0)
            },
        )
        .await
        .unwrap();

    assert_eq!(response.data.balance_after, 15_000);
    assert_eq!(response.data.category_id, Some(pg.repair.id()));
    assert_eq!(
        pg.row(energy.id()).await,
        (
            sicredi.id(),
            85_000,
            date("2026-10-10"),
            "Conserto do secador".to_string(),
            1
        )
    );
    assert_eq!(pg.balance(&sicredi).await, 15_000);
}

/// The database guards what a balance is made of, whatever the use cases allow.
#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_date_before_the_opening_and_moving_a_removed_balance(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let late = pg.account_opened("Conta nova", 0, "2026-11-01").await;
    let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
    let save = |account: Uuid, amount: i64, occurred_on: &str| {
        let mut corrected = row.clone();
        corrected
            .correct(TransactionCorrection {
                account_id: account,
                amount,
                occurred_on: date(occurred_on),
                description: "Conta de energia",
                category_id: pg.expense.id(),
                planting_id: None,
            })
            .unwrap();
        let mut changes = pg.audited(corrected.id());
        changes.transactions.push(Stored::Changed(corrected));
        pg.repositories.unit_of_work.commit(changes)
    };

    assert!(matches!(
        save(late.id(), 1_000, "2026-10-10").await,
        Err(RepositoryError::Conflict(_))
    ));
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(caixa.id())
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        save(caixa.id(), 900, "2026-10-10").await,
        Err(RepositoryError::Conflict(_))
    ));
    save(caixa.id(), 1_000, "2026-10-12").await.unwrap();
    assert_eq!(pg.balance(&caixa).await, -1_000);
}

#[sqlx::test(migrations = false)]
async fn period_balances_count_every_live_transaction_of_the_company_s_accounts_by_date(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 100_000).await;
    pg.account("Caixa", 0).await;
    pg.spend(&sicredi, 1_000, "2026-09-30").await;
    pg.spend(&sicredi, 2_000, "2026-10-01").await;
    let removed = pg.spend(&sicredi, 4_000, "2026-10-15").await;
    pg.spend(&sicredi, 8_000, "2026-10-31").await;
    pg.spend(&sicredi, 16_000, "2026-11-01").await;
    sqlx::query("UPDATE finance.transactions SET deleted_at = now() WHERE id = $1")
        .bind(removed.id())
        .execute(&pool)
        .await
        .unwrap();
    let other = Account::new(
        Uuid::now_v7(),
        "Outra empresa",
        AccountKind::Cash,
        None,
        5,
        date("2026-01-01"),
    )
    .unwrap();
    let mut changes = pg.audited(other.id());
    changes.accounts.push(Stored::New(other));
    pg.repositories.unit_of_work.commit(changes).await.unwrap();

    let october = DatePeriod::new(Some(date("2026-10-01")), Some(date("2026-10-31"))).unwrap();
    let balances = pg
        .repositories
        .transactions
        .period_balances(pg.kit.company_id, None, &october)
        .await
        .unwrap();
    let seen: Vec<(&str, i64, i64)> = balances
        .iter()
        .map(|balance| {
            (
                balance.account_name.as_str(),
                balance.opening,
                balance.closing,
            )
        })
        .collect();
    assert_eq!(seen, [("Caixa", 0, 0), ("Sicredi PJ", 99_000, 89_000)]);

    let open = pg
        .repositories
        .transactions
        .period_balances(
            pg.kit.company_id,
            Some(sicredi.id()),
            &DatePeriod::default(),
        )
        .await
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].opening, open[0].closing), (100_000, 73_000));
}

#[sqlx::test(migrations = false)]
async fn period_balances_of_another_company_s_account_are_empty(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    pg.account("Caixa", 0).await;
    let other = Account::new(
        Uuid::now_v7(),
        "Outra empresa",
        AccountKind::Cash,
        None,
        5,
        date("2026-01-01"),
    )
    .unwrap();
    let other_id = other.id();
    let mut changes = pg.audited(other_id);
    changes.accounts.push(Stored::New(other));
    pg.repositories.unit_of_work.commit(changes).await.unwrap();

    let balances = pg
        .repositories
        .transactions
        .period_balances(
            pg.kit.company_id,
            Some(other_id),
            &DatePeriod::new(Some(date("2026-10-01")), Some(date("2026-10-31"))).unwrap(),
        )
        .await
        .unwrap();

    assert!(balances.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_reversed_entry_is_listed_only_when_asked_with_its_reason_and_counts_as_zero(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 1_000).await;
    let banco = pg.account("Banco", 0).await;
    let wrong = pg.spend(&caixa, 100, "2026-10-01").await;
    pg.spend(&caixa, 200, "2026-10-02").await;
    let (outgoing, _) = pg.transfer(&caixa, &banco).await;
    for (id, reason) in [
        (wrong.id(), Some("Lancei duas vezes.")),
        (outgoing.id(), None),
    ] {
        RemoveTransactionUseCase::new(pg.repositories.clone())
            .explaining(reason.map(str::to_string))
            .without_reason_required()
            .handle(&pg.owner(), RemoveTransactionRequest { id })
            .await
            .unwrap();
    }
    let list = async |company_id: Uuid, reversed: bool| {
        pg.repositories
            .transactions
            .list(
                company_id,
                &TransactionFilter {
                    account_id: Some(caixa.id()),
                    reversed,
                    ..TransactionFilter::default()
                },
                &PageRequest::new(Some(1), Some(10)).unwrap(),
            )
            .await
            .unwrap()
    };

    let shown = list(pg.kit.company_id, true).await;

    let rows: Vec<(i64, i64, bool, Option<&str>)> = shown
        .items
        .iter()
        .map(|entry| {
            (
                entry.transaction.amount(),
                entry.balance_after,
                entry.transaction.is_removed(),
                entry.transaction.reversal_reason(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (500_000, 800, true, None),
            (200, 800, false, None),
            (100, 1_000, true, Some("Lancei duas vezes.")),
        ]
    );
    assert_eq!(shown.total, 3);
    assert_eq!(shown.items[0].counterpart_account_id, Some(banco.id()));
    assert_eq!(list(pg.kit.company_id, false).await.total, 1);
    assert_eq!(list(Uuid::now_v7(), true).await.total, 0);
    assert_eq!(pg.balance(&caixa).await, 800);
}

#[sqlx::test(migrations = false)]
async fn ac_5_a_transfer_is_corrected_from_its_in_side_with_the_same_ids(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 0).await;
    let caixa = pg.account("Caixa", 0).await;
    let (outgoing, incoming) = pg.transfer(&sicredi, &caixa).await;

    pg.correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                description: Some("Retirada".to_string()),
                ..change(incoming.id(), 0)
            },
        )
        .await
        .unwrap();

    assert_eq!(
        pg.row(outgoing.id()).await,
        (
            sicredi.id(),
            500_000,
            date("2026-10-10"),
            "Retirada".to_string(),
            1
        )
    );
    assert_eq!(
        pg.row(incoming.id()).await,
        (
            caixa.id(),
            500_000,
            date("2026-10-10"),
            "Retirada".to_string(),
            1
        )
    );
    assert_eq!(pg.balance(&caixa).await, 500_000);
    assert_eq!(pg.balance(&sicredi).await, -500_000);
}

#[sqlx::test(migrations = false)]
async fn ac_8_a_stale_version_writes_nothing_and_two_corrections_never_mix(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let owner = pg.owner();
    let correction = pg.correction();

    for round in 0..ROUNDS {
        let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
        let (first, second) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    category_id: Some(pg.repair.id()),
                    description: Some("Conserto".to_string()),
                    ..change(row.id(), 0)
                },
            ),
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    description: Some("Outra".to_string()),
                    ..change(row.id(), 0)
                },
            ),
        );
        assert!(
            (first.is_ok() && is_conflict(&second)) || (second.is_ok() && is_conflict(&first)),
            "round {round}: {:?} {:?}",
            first.as_ref().map(drop),
            second.as_ref().map(drop)
        );
        let (_, _, _, description, version) = pg.row(row.id()).await;
        let category: Uuid =
            sqlx::query_scalar("SELECT category_id FROM finance.transactions WHERE id = $1")
                .bind(row.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(version, 1, "round {round}");
        assert!(
            (category, description.as_str()) == (pg.repair.id(), "Conserto")
                || (category, description.as_str()) == (pg.expense.id(), "Outra"),
            "round {round}: a mix"
        );
    }

    let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
    let stale = correction
        .handle(
            &owner,
            UpdateTransactionRequest {
                description: Some("Tarde demais".to_string()),
                ..change(row.id(), 3)
            },
        )
        .await;
    assert!(is_conflict(&stale));
    assert_eq!(pg.row(row.id()).await.3, "Conta de energia");
}

#[sqlx::test(migrations = false)]
async fn c3_two_transfer_corrections_from_opposite_sides_give_one_200_and_one_409(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 0).await;
    let caixa = pg.account("Caixa", 0).await;
    let owner = pg.owner();
    let correction = pg.correction();

    for round in 0..ROUNDS {
        let (outgoing, incoming) = pg.transfer(&sicredi, &caixa).await;
        let (from_out, from_in) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    description: Some("Retirada".to_string()),
                    ..change(outgoing.id(), 0)
                },
            ),
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    description: Some("Depósito".to_string()),
                    ..change(incoming.id(), 0)
                },
            ),
        );
        assert!(
            (from_out.is_ok() && is_conflict(&from_in))
                || (from_in.is_ok() && is_conflict(&from_out)),
            "round {round}: out={:?} in={:?}",
            from_out
                .as_ref()
                .map(drop)
                .map_err(|error| error.to_string()),
            from_in
                .as_ref()
                .map(drop)
                .map_err(|error| error.to_string()),
        );
        let (_, _, _, out_text, out_version) = pg.row(outgoing.id()).await;
        let (_, _, _, in_text, in_version) = pg.row(incoming.id()).await;
        assert_eq!(out_text, in_text, "round {round}");
        assert_eq!((out_version, in_version), (1, 1), "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_remove_racing_a_correction_never_overwrites_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveTransactionUseCase::new(pg.repositories.clone())
        .explaining(Some("Lancei duas vezes.".to_string()));

    for round in 0..ROUNDS {
        let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
        let (corrected, removed) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    description: Some("Luz".to_string()),
                    ..change(row.id(), 0)
                },
            ),
            remove.handle(&owner, RemoveTransactionRequest { id: row.id() }),
        );
        let (deleted, text, version): (Option<chrono::DateTime<chrono::Utc>>, String, i64) =
            sqlx::query_as(
                "SELECT deleted_at, description, version FROM finance.transactions WHERE id = $1",
            )
            .bind(row.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        let state = (corrected.is_ok(), removed.is_ok(), deleted.is_some());
        // Valid endings. The removal reads the row on its own, so when it reads
        // after the correction committed, both land in series and the removal
        // carries the corrected description (version 2). When the removal also
        // commits before the correction reads its answer back, the correction
        // landed but answers 404 (the row is gone now). The one forbidden
        // ending is a correction lost under the removal.
        let read_back_gone = matches!(corrected, Err(UseCaseError::NotFound("transaction")));
        let expected = match state {
            (true, false, false) => ("Luz", 1),
            (false, true, true) if read_back_gone && version == 2 => ("Luz", 2),
            (false, true, true) => ("Conta de energia", 1),
            (true, true, true) => ("Luz", 2),
            _ => panic!(
                "round {round}: corrected={:?} removed={:?} deleted={}",
                corrected.as_ref().map(drop),
                removed.as_ref().map(drop),
                deleted.is_some()
            ),
        };
        assert_eq!(
            (text.as_str(), version),
            expected,
            "round {round}: {state:?}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_version_is_bumped_by_every_changed_write_and_new_rows_start_at_zero(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
    assert_eq!(pg.row(row.id()).await.4, 0);

    RemoveTransactionUseCase::new(pg.repositories.clone())
        .explaining(Some("Lancei duas vezes.".to_string()))
        .handle(&pg.owner(), RemoveTransactionRequest { id: row.id() })
        .await
        .unwrap();
    assert_eq!(pg.row(row.id()).await.4, 1);
    let found = pg
        .repositories
        .transactions
        .entry(
            pg.kit.company_id,
            pg.spend(&caixa, 1, "2026-10-10").await.id(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.transaction.version(), 0);
}

// QA [Backend] additions (real Postgres): audit shape, removed-account scope
// and the stale transfer version, which the fakes can only approximate.

async fn audit_events(pool: &PgPool, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE payload::text LIKE $1")
        .bind(format!("%\"{action}\"%"))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn qa_a_transfer_correction_moves_both_sides_in_one_commit_with_one_audit_record(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 1_000_000).await;
    let caixa = pg.account("Caixa", 0).await;
    let (outgoing, incoming) = pg.transfer(&sicredi, &caixa).await;
    let before = audit_events(&pool, "finance.transfer.update").await;

    pg.correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                description: Some("Reposição de caixa".to_string()),
                ..change(incoming.id(), 0)
            },
        )
        .await
        .unwrap();

    for id in [outgoing.id(), incoming.id()] {
        let (_, amount, _, description, version) = pg.row(id).await;
        assert_eq!(
            (amount, description.as_str(), version),
            (500_000, "Reposição de caixa", 1)
        );
    }
    assert_eq!(pg.row(outgoing.id()).await.0, sicredi.id());
    assert_eq!(pg.row(incoming.id()).await.0, caixa.id());
    assert_eq!(pg.balance(&sicredi).await, 500_000);
    assert_eq!(pg.balance(&caixa).await, 500_000);
    assert_eq!(
        audit_events(&pool, "finance.transfer.update").await - before,
        1
    );
    assert_eq!(audit_events(&pool, "finance.transaction.update").await, 0);

    // The same version again is stale on both shapes and writes nothing.
    let stale = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                description: Some("Tarde demais".to_string()),
                ..change(outgoing.id(), 0)
            },
        )
        .await;
    assert!(is_conflict(&stale));
    assert_eq!(pg.row(outgoing.id()).await.3, "Reposição de caixa");
    assert_eq!(
        audit_events(&pool, "finance.transfer.update").await - before,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn qa_a_row_on_a_removed_account_accepts_category_and_description_but_not_a_balance_change(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let saved = pg.account("Antiga", 1_000).await;
    let row = pg.spend(&saved, 1_000, "2026-10-10").await;
    RemoveAccountUseCase::new(pg.repositories.clone())
        .handle(
            &pg.owner(),
            RemoveAccountRequest {
                id: saved.id(),
                confirm_closed_months: false,
            },
        )
        .await
        .unwrap();

    let refused = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                amount: Some(900),
                ..change(row.id(), 0)
            },
        )
        .await;
    assert!(refused.is_err());
    assert_eq!(pg.row(row.id()).await.4, 0);

    pg.correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                description: Some("Luz corrigida".to_string()),
                category_id: Some(pg.repair.id()),
                ..change(row.id(), 0)
            },
        )
        .await
        .unwrap();
    let (account, amount, on, description, version) = pg.row(row.id()).await;
    assert_eq!(account, saved.id());
    assert_eq!((amount, version), (1_000, 1));
    assert_eq!(on, date("2026-10-10"));
    assert_eq!(description, "Luz corrigida");
    assert_eq!(pg.balance(&saved).await, 0);
}

#[sqlx::test(migrations = false)]
async fn qa_period_balances_agree_with_the_listed_balance_after_at_every_edge(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 100_000).await;
    let caixa = pg.account("Caixa", -2_500).await;
    let removed_account = pg.account("Antiga", 7_000).await;
    pg.spend(&sicredi, 1_000, "2026-09-30").await;
    pg.spend(&sicredi, 2_000, "2026-10-01").await;
    pg.spend(&sicredi, 3_000, "2026-10-01").await;
    pg.spend(&caixa, 400, "2026-10-10").await;
    pg.transfer(&sicredi, &caixa).await;
    pg.spend(&sicredi, 8_000, "2026-10-31").await;
    pg.spend(&caixa, 16_000, "2026-11-01").await;
    pg.spend(&removed_account, 99, "2026-10-05").await;
    RemoveAccountUseCase::new(pg.repositories.clone())
        .handle(
            &pg.owner(),
            RemoveAccountRequest {
                id: removed_account.id(),
                confirm_closed_months: false,
            },
        )
        .await
        .ok();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(removed_account.id())
        .execute(&pool)
        .await
        .unwrap();

    let all = pg
        .repositories
        .transactions
        .list(
            pg.kit.company_id,
            &TransactionFilter::default(),
            &PageRequest::new(Some(1), Some(100)).unwrap(),
        )
        .await
        .unwrap()
        .items;
    let balance_before =
        |account: Uuid, opening: i64, until: &dyn Fn(chrono::NaiveDate) -> bool| {
            all.iter()
                .filter(|entry| entry.transaction.account_id() == account)
                .filter(|entry| until(entry.transaction.occurred_on()))
                .max_by_key(|entry| {
                    (
                        entry.transaction.occurred_on(),
                        entry.transaction.created_at(),
                        entry.transaction.id(),
                    )
                })
                .map_or(opening, |entry| entry.balance_after)
        };

    let days = [
        None,
        Some("2026-09-30"),
        Some("2026-10-01"),
        Some("2026-10-10"),
        Some("2026-10-31"),
        Some("2026-11-01"),
        Some("2026-12-31"),
    ];
    for from in days {
        for to in days {
            let (from, to) = (from.map(date), to.map(date));
            let Ok(period) = DatePeriod::new(from, to) else {
                continue;
            };
            let balances = pg
                .repositories
                .transactions
                .period_balances(pg.kit.company_id, None, &period)
                .await
                .unwrap();
            let names: Vec<&str> = balances.iter().map(|b| b.account_name.as_str()).collect();
            assert_eq!(names, ["Caixa", "Sicredi PJ"], "{from:?} {to:?}");
            for (account, opening) in [(&caixa, -2_500), (&sicredi, 100_000)] {
                let seen = balances
                    .iter()
                    .find(|balance| balance.account_id == account.id())
                    .unwrap();
                let expected_opening = balance_before(account.id(), opening, &|day| {
                    from.is_some_and(|from| day < from)
                });
                let expected_closing =
                    balance_before(account.id(), opening, &|day| to.is_none_or(|to| day <= to));
                assert_eq!(seen.opening, expected_opening, "opening {from:?} {to:?}");
                assert_eq!(seen.closing, expected_closing, "closing {from:?} {to:?}");
            }
        }
    }

    let removed = pg
        .repositories
        .transactions
        .period_balances(
            pg.kit.company_id,
            Some(removed_account.id()),
            &DatePeriod::default(),
        )
        .await
        .unwrap();
    assert!(removed.is_empty());
    let unknown = pg
        .repositories
        .transactions
        .period_balances(
            pg.kit.company_id,
            Some(Uuid::now_v7()),
            &DatePeriod::default(),
        )
        .await
        .unwrap();
    assert!(unknown.is_empty());
}

#[test]
fn only_the_unit_of_work_updates_transactions() {
    fn visit(dir: &Path, hits: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if path.is_dir() {
                if !name.ends_with("tests") {
                    visit(&path, hits);
                }
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let squashed = text.split_whitespace().collect::<Vec<_>>().join(" ");
            for _ in squashed.matches("UPDATE finance.transactions") {
                hits.push(name.clone());
            }
        }
    }
    let mut hits = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut hits,
    );
    assert_eq!(hits, ["unit_of_work.rs"]);
}
