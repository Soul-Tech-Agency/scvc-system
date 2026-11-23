use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError, outbox};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use super::{corrupt, refuse_conflict};
use crate::application::repositories::{AccountRepository, AccountView, Outcome, Refusal};
use crate::enterprise::entities::{Account, AccountDraft, BankDetails};
use crate::enterprise::value_objects::AccountKind;

#[derive(FromRow)]
struct AccountRow {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: String,
    opening_balance: i64,
    opening_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    bank_code: Option<String>,
    branch: Option<String>,
    number: Option<String>,
    balance: i64,
    has_transactions: bool,
}

impl AccountRow {
    fn into_view(self) -> Result<AccountView, RepositoryError> {
        let bank = match (self.bank_code, self.branch, self.number) {
            (Some(code), Some(branch), Some(number)) => {
                Some(BankDetails::new(&code, &branch, &number).map_err(corrupt)?)
            }
            _ => None,
        };
        let account = Account::restore(
            self.id,
            self.company_id,
            AccountDraft {
                name: self.name,
                kind: AccountKind::parse(&self.kind).map_err(corrupt)?,
                bank,
                opening_balance: self.opening_balance,
                opening_on: self.opening_on,
            },
            self.created_at,
            self.deleted_at,
        )
        .map_err(corrupt)?;
        Ok(AccountView {
            account,
            balance: self.balance,
            has_transactions: self.has_transactions,
        })
    }
}

macro_rules! select_account {
    () => {
        "
SELECT a.id, a.company_id, a.name, a.kind, a.opening_balance, a.opening_on, a.created_at, a.deleted_at,
       b.bank_code, b.branch, b.number,
       (a.opening_balance + COALESCE((
         SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
         FROM finance.transactions t
         WHERE t.account_id = a.id AND t.deleted_at IS NULL
       ), 0))::BIGINT AS balance,
       EXISTS (
         SELECT 1 FROM finance.transactions t
         WHERE t.company_id = a.company_id AND t.account_id = a.id
       ) AS has_transactions
FROM finance.accounts a
LEFT JOIN finance.bank_accounts b ON b.account_id = a.id"
    };
}

const FIND: &str = concat!(
    select_account!(),
    " WHERE a.company_id = $1 AND a.id = $2 AND ($3 OR a.deleted_at IS NULL)"
);

const LIST: &str = concat!(
    select_account!(),
    " WHERE a.company_id = $1 AND a.deleted_at IS NULL ORDER BY a.name, a.id LIMIT $2 OFFSET $3"
);

const COUNT: &str =
    "SELECT count(*) FROM finance.accounts WHERE company_id = $1 AND deleted_at IS NULL";

const INSERT: &str = "
INSERT INTO finance.accounts (id, company_id, name, kind, opening_balance, opening_on, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const UPDATE: &str = "
UPDATE finance.accounts SET name = $3, kind = $4, opening_balance = $5, opening_on = $6, deleted_at = $7
WHERE company_id = $1 AND id = $2";

const DELETE_BANK: &str =
    "DELETE FROM finance.bank_accounts WHERE company_id = $1 AND account_id = $2";

const INSERT_BANK: &str = "
INSERT INTO finance.bank_accounts (account_id, company_id, bank_code, branch, number)
VALUES ($1, $2, $3, $4, $5)";

const LOCK: &str = "
SELECT id FROM finance.accounts
WHERE company_id = $1 AND id = $2 AND ($3 OR deleted_at IS NULL)
FOR UPDATE";

const HAS_TRANSACTIONS: &str =
    "SELECT EXISTS (SELECT 1 FROM finance.transactions WHERE company_id = $1 AND account_id = $2)";

const BALANCE: &str = "
SELECT (a.opening_balance + COALESCE((
  SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
  FROM finance.transactions t
  WHERE t.company_id = a.company_id AND t.account_id = a.id AND t.deleted_at IS NULL
), 0))::BIGINT
FROM finance.accounts a WHERE a.company_id = $1 AND a.id = $2";

const DELETE: &str = "DELETE FROM finance.accounts WHERE company_id = $1 AND id = $2";

pub(crate) struct PgAccountRepository {
    pool: PgPool,
}

impl PgAccountRepository {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn find_with(
        &self,
        company_id: Uuid,
        id: Uuid,
        include_removed: bool,
    ) -> Result<Option<AccountView>, RepositoryError> {
        sqlx::query_as::<_, AccountRow>(FIND)
            .bind(company_id)
            .bind(id)
            .bind(include_removed)
            .fetch_optional(&self.pool)
            .await?
            .map(AccountRow::into_view)
            .transpose()
    }
}

async fn lock(
    conn: &mut PgConnection,
    account: &Account,
    include_removed: bool,
) -> Result<bool, RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(LOCK)
        .bind(account.company_id())
        .bind(account.id())
        .bind(include_removed)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(found.is_some())
}

async fn has_transactions(
    conn: &mut PgConnection,
    account: &Account,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(HAS_TRANSACTIONS)
        .bind(account.company_id())
        .bind(account.id())
        .fetch_one(&mut *conn)
        .await?)
}

async fn write_bank(conn: &mut PgConnection, account: &Account) -> Result<(), RepositoryError> {
    sqlx::query(DELETE_BANK)
        .bind(account.company_id())
        .bind(account.id())
        .execute(&mut *conn)
        .await?;
    if let Some(bank) = account.bank() {
        sqlx::query(INSERT_BANK)
            .bind(account.id())
            .bind(account.company_id())
            .bind(bank.bank_code())
            .bind(bank.branch())
            .bind(bank.number())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn write_update(conn: &mut PgConnection, account: &Account) -> Result<(), RepositoryError> {
    sqlx::query(UPDATE)
        .bind(account.company_id())
        .bind(account.id())
        .bind(account.name())
        .bind(account.kind().as_str())
        .bind(account.opening_balance())
        .bind(account.opening_on())
        .bind(account.deleted_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

fn name_in_use(error: RepositoryError) -> Result<Outcome<()>, RepositoryError> {
    refuse_conflict(
        error,
        "accounts_company_name_key",
        Refusal::AccountNameInUse,
    )
}

#[async_trait]
impl AccountRepository for PgAccountRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        self.find_with(company_id, id, false).await
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<AccountView>, RepositoryError> {
        self.find_with(company_id, id, true).await
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<AccountView>, RepositoryError> {
        let rows = sqlx::query_as::<_, AccountRow>(LIST)
            .persistent(false)
            .bind(company_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let total: i64 = sqlx::query_scalar(COUNT)
            .bind(company_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(AccountRow::into_view)
                .collect::<Result<_, _>>()?,
            total,
        })
    }

    async fn register(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        let written = sqlx::query(INSERT)
            .bind(account.id())
            .bind(account.company_id())
            .bind(account.name())
            .bind(account.kind().as_str())
            .bind(account.opening_balance())
            .bind(account.opening_on())
            .bind(account.created_at())
            .bind(account.deleted_at())
            .execute(&mut *tx)
            .await;
        if let Err(error) = written {
            return name_in_use(error.into());
        }
        write_bank(&mut tx, account).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        account: &Account,
        opening_changed: bool,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !lock(&mut tx, account, false).await? {
            return Ok(Outcome::Refused(Refusal::AccountNotFound));
        }
        if opening_changed && has_transactions(&mut tx, account).await? {
            return Ok(Outcome::Refused(Refusal::AccountLockedByTransactions));
        }
        if let Err(error) = write_update(&mut tx, account).await {
            return name_in_use(error);
        }
        write_bank(&mut tx, account).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !lock(&mut tx, account, false).await? {
            return Ok(Outcome::Refused(Refusal::AccountNotFound));
        }
        let balance: i64 = sqlx::query_scalar(BALANCE)
            .bind(account.company_id())
            .bind(account.id())
            .fetch_one(&mut *tx)
            .await?;
        if balance != 0 {
            return Ok(Outcome::Refused(Refusal::AccountHasBalance));
        }
        write_update(&mut tx, account).await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        account: &Account,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !lock(&mut tx, account, true).await? {
            return Ok(Outcome::Refused(Refusal::AccountNotFound));
        }
        if has_transactions(&mut tx, account).await? {
            return Ok(Outcome::Refused(Refusal::AccountHasTransactions));
        }
        sqlx::query(DELETE)
            .bind(account.company_id())
            .bind(account.id())
            .execute(&mut *tx)
            .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(Outcome::Done(()))
    }
}
