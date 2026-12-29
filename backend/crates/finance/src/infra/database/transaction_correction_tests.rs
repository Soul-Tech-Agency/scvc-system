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
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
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
        let account = Account::new(
            self.kit.company_id,
            name,
            AccountKind::Cash,
            None,
            opening_balance,
            date("2026-01-01"),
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
async fn ac_1_a_correction_moves_the_row_and_every_balance_after_follows(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 100_000).await;
    let caixa = pg.account("Caixa", 0).await;
    let energy = pg.spend(&sicredi, 85_000, "2026-10-10").await;
    pg.spend(&caixa, 1_000, "2026-10-11").await;
    pg.spend(&caixa, 2_000, "2026-10-13").await;

    let response = pg
        .correction()
        .handle(
            &pg.owner(),
            UpdateTransactionRequest {
                amount: Some(58_000),
                occurred_on: Some(date("2026-10-12")),
                description: Some("Conserto do secador".to_string()),
                category_id: Some(pg.repair.id()),
                account_id: Some(caixa.id()),
                ..change(energy.id(), 0)
            },
        )
        .await
        .unwrap();

    assert_eq!(response.data.balance_after, -59_000);
    assert_eq!(response.data.transaction.version(), 1);
    assert_eq!(pg.balance(&sicredi).await, 100_000);
    assert_eq!(pg.balance(&caixa).await, -61_000);
    let (account_id, amount, occurred_on, description, version) = pg.row(energy.id()).await;
    assert_eq!(
        (
            account_id,
            amount,
            occurred_on,
            description.as_str(),
            version
        ),
        (
            caixa.id(),
            58_000,
            date("2026-10-12"),
            "Conserto do secador",
            1
        )
    );
    let category: Option<Uuid> =
        sqlx::query_scalar("SELECT category_id FROM finance.transactions WHERE id = $1")
            .bind(energy.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(category, Some(pg.repair.id()));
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
async fn ac_5_a_transfer_is_corrected_from_its_in_side_with_the_same_ids(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let sicredi = pg.account("Sicredi PJ", 0).await;
    let caixa = pg.account("Caixa", 0).await;
    let brasil = pg.account("Banco do Brasil PF", 0).await;
    let (outgoing, incoming) = pg.transfer(&sicredi, &caixa).await;

    pg.correction()
        .handle(
            &pg.owner(),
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

    assert_eq!(
        pg.row(outgoing.id()).await,
        (
            sicredi.id(),
            450_000,
            date("2026-10-11"),
            "Retirada".to_string(),
            1
        )
    );
    assert_eq!(
        pg.row(incoming.id()).await,
        (
            brasil.id(),
            450_000,
            date("2026-10-11"),
            "Retirada".to_string(),
            1
        )
    );
    assert_eq!(pg.balance(&caixa).await, 0);
    assert_eq!(pg.balance(&brasil).await, 450_000);
    assert_eq!(pg.balance(&sicredi).await, -450_000);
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
                    amount: Some(2_000),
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
        let (_, amount, _, description, version) = pg.row(row.id()).await;
        assert_eq!(version, 1, "round {round}");
        assert!(
            (amount, description.as_str()) == (2_000, "Conta de energia")
                || (amount, description.as_str()) == (1_000, "Outra"),
            "round {round}: a mix"
        );
    }

    let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
    let stale = correction
        .handle(
            &owner,
            UpdateTransactionRequest {
                amount: Some(5),
                ..change(row.id(), 3)
            },
        )
        .await;
    assert!(is_conflict(&stale));
    assert_eq!(pg.row(row.id()).await.1, 1_000);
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
                    amount: Some(400_000),
                    ..change(outgoing.id(), 0)
                },
            ),
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    amount: Some(300_000),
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
        let (_, out_amount, _, _, out_version) = pg.row(outgoing.id()).await;
        let (_, in_amount, _, _, in_version) = pg.row(incoming.id()).await;
        assert_eq!(out_amount, in_amount, "round {round}");
        assert_eq!((out_version, in_version), (1, 1), "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_remove_racing_a_correction_never_overwrites_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveTransactionUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
        let (corrected, removed) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    amount: Some(2_000),
                    ..change(row.id(), 0)
                },
            ),
            remove.handle(&owner, RemoveTransactionRequest { id: row.id() }),
        );
        let (deleted, amount, version): (Option<chrono::DateTime<chrono::Utc>>, i64, i64) =
            sqlx::query_as(
                "SELECT deleted_at, amount, version FROM finance.transactions WHERE id = $1",
            )
            .bind(row.id())
            .fetch_one(&pool)
            .await
            .unwrap();
        let state = (corrected.is_ok(), removed.is_ok(), deleted.is_some());
        // Valid endings. The removal reads the row on its own, so when it reads
        // after the correction committed, both land in series and the removal
        // carries the corrected amount (version 2). When the removal also
        // commits before the correction reads its answer back, the correction
        // landed but answers 404 (the row is gone now). The one forbidden
        // ending is a correction lost under the removal.
        let read_back_gone = matches!(corrected, Err(UseCaseError::NotFound("transaction")));
        let expected = match state {
            (true, false, false) => (2_000, 1),
            (false, true, true) if read_back_gone && version == 2 => (2_000, 2),
            (false, true, true) => (1_000, 1),
            (true, true, true) => (2_000, 2),
            _ => panic!(
                "round {round}: corrected={:?} removed={:?} deleted={}",
                corrected.as_ref().map(drop),
                removed.as_ref().map(drop),
                deleted.is_some()
            ),
        };
        assert_eq!((amount, version), expected, "round {round}: {state:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_correction_racing_the_removal_of_its_accounts_never_leaves_a_removed_balance(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let correction = pg.correction();
    let remove = RemoveAccountUseCase::new(pg.repositories.clone());

    for round in 0..ROUNDS {
        let saved = pg.account(&format!("Salva {round}"), 1_000).await;
        let target = pg.account(&format!("Nova {round}"), 0).await;
        let row = pg.spend(&saved, 1_000, "2026-10-10").await;

        let (moved, removed_target) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    account_id: Some(target.id()),
                    ..change(row.id(), 0)
                },
            ),
            remove.handle(
                &owner,
                RemoveAccountRequest {
                    id: target.id(),
                    confirm_closed_months: false
                }
            ),
        );
        assert!(moved.is_err() || removed_target.is_err(), "round {round}");

        let saved = pg.account(&format!("Zerada {round}"), 500).await;
        let row = pg.spend(&saved, 500, "2026-10-11").await;
        let (shrunk, removed_saved) = tokio::join!(
            correction.handle(
                &owner,
                UpdateTransactionRequest {
                    amount: Some(400),
                    ..change(row.id(), 0)
                },
            ),
            remove.handle(
                &owner,
                RemoveAccountRequest {
                    id: saved.id(),
                    confirm_closed_months: false
                }
            ),
        );
        let saved_removed: bool =
            sqlx::query_scalar("SELECT deleted_at IS NOT NULL FROM finance.accounts WHERE id = $1")
                .bind(saved.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        if saved_removed {
            assert_eq!(pg.balance(&saved).await, 0, "round {round}");
        }
        assert!(shrunk.is_err() || removed_saved.is_err(), "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_version_is_bumped_by_every_changed_write_and_new_rows_start_at_zero(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let caixa = pg.account("Caixa", 0).await;
    let row = pg.spend(&caixa, 1_000, "2026-10-10").await;
    assert_eq!(pg.row(row.id()).await.4, 0);

    RemoveTransactionUseCase::new(pg.repositories.clone())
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
                amount: Some(200_000),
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
            (200_000, "Reposição de caixa", 1)
        );
    }
    assert_eq!(pg.row(outgoing.id()).await.0, sicredi.id());
    assert_eq!(pg.row(incoming.id()).await.0, caixa.id());
    assert_eq!(pg.balance(&sicredi).await, 800_000);
    assert_eq!(pg.balance(&caixa).await, 200_000);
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
                amount: Some(100),
                ..change(outgoing.id(), 0)
            },
        )
        .await;
    assert!(is_conflict(&stale));
    assert_eq!(pg.row(outgoing.id()).await.1, 200_000);
    assert_eq!(
        audit_events(&pool, "finance.transfer.update").await - before,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn qa_a_row_on_a_removed_account_accepts_category_and_date_but_not_a_balance_change(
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
                occurred_on: Some(date("2026-10-12")),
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
    assert_eq!(on, date("2026-10-12"));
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
