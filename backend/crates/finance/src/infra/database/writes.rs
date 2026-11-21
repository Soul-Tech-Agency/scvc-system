use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::stale;
use crate::application::repositories::{Refusal, TitleChange};
use crate::enterprise::entities::{Settlement, Title, Transaction};

const SHARE_ACCOUNT: &str = "
SELECT opening_on FROM finance.accounts
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
FOR SHARE";

const SHARE_CATEGORY: &str = "
SELECT id FROM finance.categories
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL
FOR SHARE";

const INSERT_TRANSACTION: &str = "
INSERT INTO finance.transactions
  (id, company_id, account_id, direction, amount, occurred_on, description, origin, origin_id, category_id, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)";

const INSERT_TITLE: &str = "
INSERT INTO finance.titles
  (id, company_id, kind, partner_id, description, category_id, origin, origin_id, next_due_on, version, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 0, $10, $11)";

const UPDATE_TITLE: &str = "
UPDATE finance.titles
SET description = $4, category_id = $5, next_due_on = $6, deleted_at = $7, version = version + 1
WHERE company_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL";

const DELETE_INSTALLMENTS: &str =
    "DELETE FROM finance.installments WHERE company_id = $1 AND title_id = $2";

const INSERT_INSTALLMENT: &str = "
INSERT INTO finance.installments (title_id, number, company_id, due_on, amount, settled)
VALUES ($1, $2, $3, $4, $5, $6)";

const INSERT_SETTLEMENT: &str = "
INSERT INTO finance.settlements
  (id, company_id, title_id, installment_number, account_id, amount, interest, discount, settled_on, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

pub(crate) async fn share_account(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<NaiveDate>, RepositoryError> {
    Ok(sqlx::query_scalar(SHARE_ACCOUNT)
        .bind(company_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?)
}

pub(crate) async fn share_category(
    conn: &mut PgConnection,
    company_id: Uuid,
    id: Uuid,
) -> Result<bool, RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(SHARE_CATEGORY)
        .bind(company_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(found.is_some())
}

pub(crate) async fn check_transactions(
    conn: &mut PgConnection,
    transactions: &[&Transaction],
) -> Result<Option<Refusal>, RepositoryError> {
    let mut accounts: Vec<(Uuid, Uuid)> = transactions
        .iter()
        .map(|t| (t.account_id(), t.company_id()))
        .collect();
    accounts.sort();
    accounts.dedup();
    let mut openings = Vec::new();
    for (account_id, company_id) in accounts {
        match share_account(conn, company_id, account_id).await? {
            Some(opening) => openings.push((account_id, opening)),
            None => return Ok(Some(Refusal::AccountNotFound)),
        }
    }
    for transaction in transactions {
        let opening = openings
            .iter()
            .find(|(id, _)| *id == transaction.account_id())
            .map(|(_, opening)| *opening);
        if opening.is_some_and(|o| transaction.occurred_on() < o) {
            return Ok(Some(Refusal::BeforeOpening));
        }
        if let Some(category_id) = transaction.origin().category_id()
            && !share_category(conn, transaction.company_id(), category_id).await?
        {
            return Ok(Some(Refusal::CategoryNotFound));
        }
    }
    Ok(None)
}

pub(crate) async fn insert_transaction(
    conn: &mut PgConnection,
    transaction: &Transaction,
) -> Result<(), RepositoryError> {
    sqlx::query(INSERT_TRANSACTION)
        .bind(transaction.id())
        .bind(transaction.company_id())
        .bind(transaction.account_id())
        .bind(transaction.direction().as_str())
        .bind(transaction.amount())
        .bind(transaction.occurred_on())
        .bind(transaction.description())
        .bind(transaction.origin().as_str())
        .bind(transaction.origin().origin_id())
        .bind(transaction.origin().category_id())
        .bind(transaction.created_at())
        .bind(transaction.deleted_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(crate) async fn insert_settlement(
    conn: &mut PgConnection,
    settlement: &Settlement,
) -> Result<(), RepositoryError> {
    sqlx::query(INSERT_SETTLEMENT)
        .bind(settlement.id())
        .bind(settlement.company_id())
        .bind(settlement.title_id())
        .bind(settlement.installment_number())
        .bind(settlement.account_id())
        .bind(settlement.amount())
        .bind(settlement.interest())
        .bind(settlement.discount())
        .bind(settlement.settled_on())
        .bind(settlement.created_at())
        .bind(settlement.deleted_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn insert_installments(
    conn: &mut PgConnection,
    title: &Title,
) -> Result<(), RepositoryError> {
    for installment in title.installments() {
        sqlx::query(INSERT_INSTALLMENT)
            .bind(title.id())
            .bind(installment.number())
            .bind(title.company_id())
            .bind(installment.due_on())
            .bind(installment.amount())
            .bind(installment.settled())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub(crate) async fn write_title(
    conn: &mut PgConnection,
    change: &TitleChange,
) -> Result<Option<Refusal>, RepositoryError> {
    let title = change.title();
    if !matches!(change, TitleChange::Remove(_))
        && !share_category(conn, title.company_id(), title.category_id()).await?
    {
        return Ok(Some(Refusal::CategoryNotFound));
    }
    match change {
        TitleChange::Insert(title) => {
            sqlx::query(INSERT_TITLE)
                .bind(title.id())
                .bind(title.company_id())
                .bind(title.kind().as_str())
                .bind(title.partner_id())
                .bind(title.description())
                .bind(title.category_id())
                .bind(title.origin().as_str())
                .bind(title.origin().origin_id())
                .bind(title.next_due_on())
                .bind(title.created_at())
                .bind(title.deleted_at())
                .execute(&mut *conn)
                .await?;
            insert_installments(conn, title).await?;
        }
        TitleChange::Update(title) | TitleChange::Remove(title) => {
            let updated = sqlx::query(UPDATE_TITLE)
                .bind(title.company_id())
                .bind(title.id())
                .bind(title.version())
                .bind(title.description())
                .bind(title.category_id())
                .bind(title.next_due_on())
                .bind(title.deleted_at())
                .execute(&mut *conn)
                .await?;
            if updated.rows_affected() == 0 {
                return Err(stale("titles_version"));
            }
            if matches!(change, TitleChange::Update(_)) {
                sqlx::query(DELETE_INSTALLMENTS)
                    .bind(title.company_id())
                    .bind(title.id())
                    .execute(&mut *conn)
                    .await?;
                insert_installments(conn, title).await?;
            }
        }
    }
    Ok(None)
}
