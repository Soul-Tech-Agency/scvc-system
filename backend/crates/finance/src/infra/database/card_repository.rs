use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::credit_card_repository::credit_views;
use super::{conflict, corrupt};
use crate::application::repositories::traits::card_repository::{
    CardLabel, CardRepository, CardView, CreditView,
};
use crate::application::repositories::traits::unit_of_work::{
    ACCOUNT_HAS_CARD, ACCOUNT_NAME_IN_USE, CARD_ACCOUNT_CHANGED, CARD_ACCOUNT_GONE, CARD_GONE,
    CardMark, Changes, Stored,
};
use crate::enterprise::entities::card::{Card, CardRecord};
use crate::enterprise::value_objects::card_kind::CardKind;

macro_rules! select_cards {
    () => {
        "SELECT c.id, c.company_id, c.kind, COALESCE(c.name, own.name) AS name, c.brand,
                c.last_digits, c.bank_account_id, c.version, c.created_at, c.deleted_at,
                a.name AS bank_account_name
         FROM finance.cards c
         JOIN finance.accounts a ON a.id = c.bank_account_id AND a.company_id = c.company_id
         LEFT JOIN finance.credit_cards k ON k.card_id = c.id
         LEFT JOIN finance.accounts own ON own.id = k.account_id"
    };
}

#[derive(sqlx::FromRow)]
struct CardRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    name: String,
    brand: String,
    last_digits: String,
    bank_account_id: Uuid,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    bank_account_name: String,
}

impl CardRow {
    fn into_view(
        self,
        credits: &mut HashMap<Uuid, CreditView>,
    ) -> Result<CardView, RepositoryError> {
        Ok(CardView {
            credit: credits.remove(&self.id),
            card: Card::restore(CardRecord {
                id: self.id,
                company_id: self.company_id,
                kind: self.kind.parse().map_err(corrupt)?,
                name: self.name,
                brand: self.brand,
                last_digits: self.last_digits,
                bank_account_id: self.bank_account_id,
                version: self.version,
                created_at: self.created_at,
                deleted_at: self.deleted_at,
            })
            .map_err(corrupt)?,
            bank_account_name: self.bank_account_name,
        })
    }
}

type LabelRow = (Uuid, Uuid, String, String);

fn labels(rows: Vec<LabelRow>) -> Result<HashMap<Uuid, CardLabel>, RepositoryError> {
    rows.into_iter()
        .map(|(marked, id, name, kind)| {
            let kind = kind.parse::<CardKind>().map_err(corrupt)?;
            Ok((marked, CardLabel { id, name, kind }))
        })
        .collect()
}

pub struct PgCardRepository {
    pool: PgPool,
}

impl PgCardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn views(
        &self,
        company_id: Uuid,
        rows: Vec<CardRow>,
    ) -> Result<Vec<CardView>, RepositoryError> {
        let ids: Vec<Uuid> = rows
            .iter()
            .filter(|row| row.kind == CardKind::Credit.as_str())
            .map(|row| row.id)
            .collect();
        let mut credits = credit_views(&self.pool, company_id, &ids).await?;
        rows.into_iter()
            .map(|row| row.into_view(&mut credits))
            .collect()
    }
}

#[async_trait]
impl CardRepository for PgCardRepository {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<CardView>, RepositoryError> {
        let row = sqlx::query_as::<_, CardRow>(concat!(
            select_cards!(),
            " WHERE c.company_id = $1 AND c.id = $2 AND c.deleted_at IS NULL"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(self
            .views(company_id, row.into_iter().collect())
            .await?
            .pop())
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CardView>, RepositoryError> {
        let rows = sqlx::query_as::<_, CardRow>(concat!(
            select_cards!(),
            " WHERE c.company_id = $1 AND c.deleted_at IS NULL
              ORDER BY COALESCE(c.name, own.name), c.id LIMIT $2 OFFSET $3"
        ))
        .bind(company_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let items = self.views(company_id, rows).await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM finance.cards WHERE company_id = $1 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(Page { items, total })
    }

    async fn name_on_account(
        &self,
        company_id: Uuid,
        account_id: Uuid,
        any: bool,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(sqlx::query_scalar(
            "SELECT COALESCE(c.name, own.name) FROM finance.cards c
             LEFT JOIN finance.credit_cards k ON k.card_id = c.id
             LEFT JOIN finance.accounts own ON own.id = k.account_id
             WHERE c.company_id = $1 AND c.bank_account_id = $2 AND ($3 OR c.deleted_at IS NULL)
             ORDER BY c.deleted_at IS NOT NULL, COALESCE(c.name, own.name), c.id LIMIT 1",
        )
        .bind(company_id)
        .bind(account_id)
        .bind(any)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn label(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CardLabel>, RepositoryError> {
        let row: Option<LabelRow> = sqlx::query_as(
            "SELECT c.id, c.id, COALESCE(own.name, c.name), c.kind
             FROM finance.cards c
             LEFT JOIN finance.credit_cards k ON k.card_id = c.id
             LEFT JOIN finance.accounts own ON own.id = k.account_id
             WHERE c.company_id = $1 AND c.id = $2",
        )
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(labels(row.into_iter().collect())?.remove(&id))
    }

    async fn of_transactions(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError> {
        let rows: Vec<LabelRow> = sqlx::query_as(
            "SELECT t.id, c.id, c.name, c.kind
             FROM finance.transaction_cards m
             JOIN finance.transactions t ON t.id = m.transaction_id AND t.account_id = m.account_id
             JOIN finance.cards c ON c.id = m.card_id AND c.company_id = m.company_id
             WHERE m.company_id = $1 AND t.company_id = $1 AND m.transaction_id = ANY($2)
             UNION ALL
             SELECT e.transaction_id, c.id, own.name, c.kind
             FROM finance.card_entries e
             JOIN finance.cards c ON c.id = e.card_id
             JOIN finance.credit_cards k ON k.card_id = c.id
             JOIN finance.accounts own ON own.id = k.account_id
             WHERE e.company_id = $1 AND e.transaction_id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        labels(rows)
    }

    async fn of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, CardLabel>, RepositoryError> {
        let rows: Vec<LabelRow> = sqlx::query_as(
            "SELECT t.origin_id, c.id, c.name, c.kind
             FROM finance.transactions t
             JOIN finance.transaction_cards m
               ON m.transaction_id = t.id AND m.account_id = t.account_id
             JOIN finance.cards c ON c.id = m.card_id AND c.company_id = m.company_id
             WHERE t.company_id = $1 AND m.company_id = $1 AND t.origin = 'settlement'
               AND t.origin_id = ANY($2)
             UNION ALL
             SELECT t.origin_id, c.id, own.name, c.kind
             FROM finance.transactions t
             JOIN finance.card_entries e ON e.transaction_id = t.id
             JOIN finance.cards c ON c.id = e.card_id
             JOIN finance.credit_cards k ON k.card_id = c.id
             JOIN finance.accounts own ON own.id = k.account_id
             WHERE t.company_id = $1 AND t.origin = 'settlement' AND t.origin_id = ANY($2)",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        labels(rows)
    }
}

/// ADR 0053 D2 and step 2 of D4's lock order: an account and a card of one company never share a
/// name; a credit card's is its account's. The key serializes who registers or renames either, and both tables are read under it.
pub(super) async fn lock_names(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    let mut named: Vec<(Uuid, Uuid, &str)> = changes
        .accounts
        .iter()
        .map(Stored::entity)
        .filter(|account| !account.is_removed())
        .map(|account| (account.company_id(), account.id(), account.name()))
        .chain(
            changes
                .cards
                .iter()
                .map(Stored::entity)
                .filter(|card| card.kind() == CardKind::Debit && !card.is_removed())
                .map(|card| (card.company_id(), card.id(), card.name())),
        )
        .collect();
    named.sort();
    for (company_id, id, name) in named {
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('finance-account-name:' || $1::text, 0))",
        )
        .bind(company_id)
        .execute(&mut *conn)
        .await?;
        let taken: bool = sqlx::query_scalar(
            "WITH names AS (
               SELECT id, name FROM finance.accounts
               WHERE company_id = $1 AND deleted_at IS NULL AND name = $3
               UNION ALL
               SELECT id, name FROM finance.cards
               WHERE company_id = $1 AND deleted_at IS NULL AND name = $3
             )
             SELECT EXISTS (SELECT 1 FROM names WHERE id <> $2)
                AND NOT EXISTS (SELECT 1 FROM names WHERE id = $2)",
        )
        .bind(company_id)
        .bind(id)
        .bind(name)
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            return Err(RepositoryError::Conflict(ACCOUNT_NAME_IN_USE.to_string()));
        }
    }
    Ok(())
}

/// Step 4 of D4's lock order for a debit payment: the card is shared, so its bank account can't
/// change until this commit ends, and only then compared with the account paid from.
pub(super) async fn lock_payment_cards(
    conn: &mut PgConnection,
    marks: &[CardMark],
) -> Result<(), RepositoryError> {
    let mut cards: Vec<(Uuid, Uuid, Uuid)> = marks
        .iter()
        .filter_map(|mark| Some((mark.card_id?, mark.company_id, mark.account_id)))
        .collect();
    cards.sort();
    cards.dedup();
    for (card_id, company_id, account_id) in cards {
        let debited: Option<Uuid> = sqlx::query_scalar(
            "SELECT bank_account_id FROM finance.cards
             WHERE id = $1 AND company_id = $2 AND kind = 'debit' AND deleted_at IS NULL
             FOR SHARE",
        )
        .bind(card_id)
        .bind(company_id)
        .fetch_optional(&mut *conn)
        .await?;
        match debited {
            None => return Err(RepositoryError::Conflict(CARD_GONE.to_string())),
            Some(debited) if debited != account_id => {
                return Err(RepositoryError::Conflict(CARD_ACCOUNT_CHANGED.to_string()));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn own_name(card: &Card) -> Option<&str> {
    (card.kind() == CardKind::Debit).then(|| card.name())
}

async fn share_bank_account(conn: &mut PgConnection, card: &Card) -> Result<(), RepositoryError> {
    let kind: Option<String> = sqlx::query_scalar(
        "SELECT kind FROM finance.accounts
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(card.bank_account_id())
    .bind(card.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    if kind.as_deref() == Some("bank") {
        Ok(())
    } else {
        Err(RepositoryError::Conflict(CARD_ACCOUNT_GONE.to_string()))
    }
}

pub(super) async fn write_card(
    conn: &mut PgConnection,
    change: &Stored<Card>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(card) => {
            share_bank_account(conn, card).await?;
            sqlx::query(
                "INSERT INTO finance.cards
                   (id, company_id, kind, name, brand, last_digits, bank_account_id, version,
                    created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(card.id())
            .bind(card.company_id())
            .bind(card.kind().as_str())
            .bind(own_name(card))
            .bind(card.brand())
            .bind(card.last_digits())
            .bind(card.bank_account_id())
            .bind(card.version())
            .bind(card.created_at())
            .bind(card.deleted_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(card) => {
            let debited: Option<Uuid> = sqlx::query_scalar(
                "SELECT bank_account_id FROM finance.cards
                 WHERE id = $1 AND company_id = $2 AND version = $3 AND deleted_at IS NULL
                 FOR UPDATE",
            )
            .bind(card.id())
            .bind(card.company_id())
            .bind(card.version())
            .fetch_optional(&mut *conn)
            .await?;
            let Some(debited) = debited else {
                return Err(conflict("cards"));
            };
            if debited != card.bank_account_id() {
                share_bank_account(conn, card).await?;
            }
            sqlx::query(
                "UPDATE finance.cards
                 SET name = $3, brand = $4, last_digits = $5, bank_account_id = $6,
                     deleted_at = $7, version = version + 1
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(card.id())
            .bind(card.company_id())
            .bind(own_name(card))
            .bind(card.brand())
            .bind(card.last_digits())
            .bind(card.bank_account_id())
            .bind(card.deleted_at())
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// Called with the account's row locked `FOR UPDATE`: a card being registered on it holds the row
/// `FOR SHARE`, so it is either seen here or finds the account gone.
pub(super) async fn check_account_without_card(
    conn: &mut PgConnection,
    company_id: Uuid,
    account_id: Uuid,
) -> Result<(), RepositoryError> {
    let linked: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.cards
           WHERE company_id = $1 AND bank_account_id = $2 AND deleted_at IS NULL)",
    )
    .bind(company_id)
    .bind(account_id)
    .fetch_one(&mut *conn)
    .await?;
    if linked {
        return Err(RepositoryError::Conflict(ACCOUNT_HAS_CARD.to_string()));
    }
    Ok(())
}

pub(super) async fn write_mark(
    conn: &mut PgConnection,
    mark: &CardMark,
) -> Result<(), RepositoryError> {
    match mark.card_id {
        Some(card_id) => {
            sqlx::query(
                "INSERT INTO finance.transaction_cards
                   (transaction_id, company_id, card_id, account_id)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (transaction_id)
                 DO UPDATE SET card_id = EXCLUDED.card_id, account_id = EXCLUDED.account_id",
            )
            .bind(mark.transaction_id)
            .bind(mark.company_id)
            .bind(card_id)
            .bind(mark.account_id)
            .execute(&mut *conn)
            .await?;
        }
        None => {
            sqlx::query(
                "DELETE FROM finance.transaction_cards
                 WHERE transaction_id = $1 AND company_id = $2",
            )
            .bind(mark.transaction_id)
            .bind(mark.company_id)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}
