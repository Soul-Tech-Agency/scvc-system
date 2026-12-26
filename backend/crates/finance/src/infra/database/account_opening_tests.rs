use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::account::update::{UpdateAccountRequest, UpdateAccountUseCase};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::transaction::register::{
    RegisterTransactionRequest, RegisterTransactionUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const ROUNDS: usize = 12;

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
    expense: Category,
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
        let expense = defaults[4].clone();
        Self {
            pool: pool.clone(),
            kit,
            repositories,
            expense,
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
            description: "Despesa",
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

    async fn stored(&self, account: &Account) -> Account {
        self.repositories
            .accounts
            .find(self.kit.company_id, account.id())
            .await
            .unwrap()
            .unwrap()
    }
}

fn change(id: Uuid) -> UpdateAccountRequest {
    UpdateAccountRequest {
        id,
        name: None,
        kind: None,
        bank: None,
        opening_balance: None,
        opening_on: None,
    }
}

#[sqlx::test(migrations = false)]
async fn ac_25_the_opening_balance_shifts_every_balance_and_changes_no_row(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let account = pg.account("Sicredi PJ", 94_500_000).await;
    for day in 0..175 {
        pg.spend(
            &account,
            100,
            &format!("2026-{:02}-{:02}", 1 + day / 28, 1 + day % 28),
        )
        .await;
    }
    let rows: Vec<(Uuid, i64, chrono::NaiveDate)> = sqlx::query_as(
        "SELECT id, amount, occurred_on FROM finance.transactions WHERE account_id = $1 ORDER BY id",
    )
    .bind(account.id())
    .fetch_all(&pool)
    .await
    .unwrap();

    UpdateAccountUseCase::new(pg.repositories.clone())
        .handle(
            &pg.owner(),
            UpdateAccountRequest {
                opening_balance: Some(39_500),
                ..change(account.id())
            },
        )
        .await
        .unwrap();

    let view = pg
        .repositories
        .accounts
        .view(pg.kit.company_id, account.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(view.balance, 39_500 - 17_500);
    let after: Vec<(Uuid, i64, chrono::NaiveDate)> = sqlx::query_as(
        "SELECT id, amount, occurred_on FROM finance.transactions WHERE account_id = $1 ORDER BY id",
    )
    .bind(account.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(after, rows);
}

#[sqlx::test(migrations = false)]
async fn the_database_keeps_the_kind_and_no_live_row_before_the_opening(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let account = pg.account("Caixa", 0).await;
    let mut early = pg.spend(&account, 100, "2026-02-01").await;
    pg.spend(&account, 100, "2026-10-10").await;
    early.remove();
    let mut changes = pg.audited(early.id());
    changes.transactions.push(Stored::Changed(early));
    pg.repositories.unit_of_work.commit(changes).await.unwrap();

    let save = |account: Account| {
        let mut changes = pg.audited(account.id());
        changes.accounts.push(Stored::Changed(account));
        pg.repositories.unit_of_work.commit(changes)
    };
    let stored = pg.stored(&account).await;
    let mut late = stored.clone();
    late.reshape(AccountKind::Cash, None, 0, date("2026-10-11"))
        .unwrap();
    assert!(matches!(
        save(late).await,
        Err(RepositoryError::Conflict(_))
    ));
    let mut banked = stored.clone();
    banked
        .reshape(
            AccountKind::Bank,
            Some(
                crate::enterprise::entities::account::BankDetails::new("748", "0101", "12345-6")
                    .unwrap(),
            ),
            0,
            date("2026-01-01"),
        )
        .unwrap();
    assert!(matches!(
        save(banked).await,
        Err(RepositoryError::Conflict(_))
    ));
    let mut moved = stored.clone();
    moved
        .reshape(AccountKind::Cash, None, -5_000, date("2026-10-10"))
        .unwrap();
    save(moved).await.unwrap();
    let saved = pg.stored(&account).await;
    assert_eq!(saved.opening_on(), date("2026-10-10"));
    assert_eq!(saved.opening_balance(), -5_000);
}

#[sqlx::test(migrations = false)]
async fn an_opening_date_racing_a_new_transaction_never_leaves_a_row_before_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let owner = pg.owner();
    let update = UpdateAccountUseCase::new(pg.repositories.clone());
    let register = RegisterTransactionUseCase::new(pg.repositories.clone(), pg.kit.ports.clone());

    for round in 0..ROUNDS {
        let account = pg.account(&format!("Conta {round}"), 0).await;
        pg.spend(&account, 100, "2026-10-10").await;

        let (moved, registered) = tokio::join!(
            update.handle(
                &owner,
                UpdateAccountRequest {
                    opening_on: Some(date("2026-06-01")),
                    ..change(account.id())
                },
            ),
            register.handle(
                &owner,
                RegisterTransactionRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    account_id: account.id(),
                    direction: "out".to_string(),
                    amount: 100,
                    occurred_on: date("2026-03-01"),
                    description: "Despesa".to_string(),
                    category_id: pg.expense.id(),
                    planting_id: None,
                },
            ),
        );

        for failure in [moved.as_ref().err(), registered.as_ref().err()]
            .into_iter()
            .flatten()
        {
            assert!(
                matches!(
                    failure,
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                        | UseCaseError::Domain(_)
                        | UseCaseError::FieldRule { .. }
                ),
                "round {round}: {failure:?}"
            );
        }
        let before_opening: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.transactions t
             JOIN finance.accounts a ON a.id = t.account_id
             WHERE a.id = $1 AND t.deleted_at IS NULL AND t.occurred_on < a.opening_on",
        )
        .bind(account.id())
        .fetch_one(&pg.pool)
        .await
        .unwrap();
        assert_eq!(before_opening, 0, "round {round}");
        assert!(moved.is_err() || registered.is_err(), "round {round}");
    }
}
