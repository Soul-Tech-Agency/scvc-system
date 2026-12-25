use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::{conflict, corrupt};
use crate::application::repositories::traits::card_repository::CreditView;
use crate::application::repositories::traits::credit_card_repository::{
    CreditCardLock, CreditCardRepository, CreditChanges, SettlementBill, TermsChange,
};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::entities::credit_card::{
    BillDays, BillFigures, CardBill, CardEntry, CardInstallment, CardTerm, CreditCard,
    CreditCardRecord,
};
use crate::enterprise::value_objects::calendar::today;

#[derive(sqlx::FromRow)]
struct CreditCardRow {
    card_id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    controlled_from: NaiveDate,
    limit_amount: Option<i64>,
    from_months: Vec<NaiveDate>,
    closing_days: Vec<i16>,
    due_days: Vec<i16>,
    balance: i64,
}

impl CreditCardRow {
    fn into_card(self) -> Result<CreditCard, RepositoryError> {
        let terms = self
            .from_months
            .into_iter()
            .zip(self.closing_days.into_iter().zip(self.due_days))
            .map(|(from_month, (closing, due))| {
                Ok(CardTerm {
                    from_month,
                    days: BillDays::new(closing, due).map_err(corrupt)?,
                })
            })
            .collect::<Result<_, RepositoryError>>()?;
        CreditCard::restore(CreditCardRecord {
            card_id: self.card_id,
            company_id: self.company_id,
            account_id: self.account_id,
            controlled_from: self.controlled_from,
            limit: self.limit_amount,
            terms,
        })
        .map_err(corrupt)
    }
}

macro_rules! select_credit_cards {
    () => {
        "SELECT k.card_id, k.company_id, k.account_id, k.controlled_from, k.limit_amount,
                t.from_months, t.closing_days, t.due_days,
                (a.opening_balance + COALESCE((
                   SELECT SUM(CASE WHEN m.direction = 'in' THEN m.amount ELSE -m.amount END)
                   FROM finance.transactions m
                   WHERE m.account_id = a.id AND m.deleted_at IS NULL), 0))::bigint AS balance
         FROM finance.credit_cards k
         JOIN finance.accounts a ON a.id = k.account_id
         JOIN LATERAL (
           SELECT array_agg(from_month ORDER BY from_month) AS from_months,
                  array_agg(closing_day ORDER BY from_month) AS closing_days,
                  array_agg(due_day ORDER BY from_month) AS due_days
           FROM finance.credit_card_terms WHERE card_id = k.card_id
         ) t ON t.from_months IS NOT NULL
         WHERE k.company_id = $1"
    };
}

#[derive(sqlx::FromRow)]
pub(super) struct FiguresRow {
    id: Uuid,
    card_id: Uuid,
    month: NaiveDate,
    closes_on: NaiveDate,
    due_on: NaiveDate,
    total: i64,
    paid: i64,
    taken: i64,
    credit_in: i64,
    credit_out: i64,
    open_amount: i64,
}

impl FiguresRow {
    pub(super) fn into_figures(self, company_id: Uuid) -> BillFigures {
        BillFigures {
            bill: CardBill {
                id: self.id,
                company_id,
                card_id: self.card_id,
                month: self.month,
                closes_on: self.closes_on,
                due_on: self.due_on,
            },
            total: self.total,
            paid: self.paid,
            taken: self.taken,
            credit_in: self.credit_in,
            credit_out: self.credit_out,
            open_amount: self.open_amount,
        }
    }
}

/// The credit side of these cards: days, balance and the bill of today, when it has a row.
pub(super) async fn credit_views(
    pool: &PgPool,
    company_id: Uuid,
    card_ids: &[Uuid],
) -> Result<HashMap<Uuid, CreditView>, RepositoryError> {
    if card_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<CreditCardRow> =
        sqlx::query_as(concat!(select_credit_cards!(), " AND k.card_id = ANY($2)"))
            .bind(company_id)
            .bind(card_ids)
            .fetch_all(pool)
            .await?;
    let today = today();
    let mut next: HashMap<Uuid, BillFigures> = sqlx::query_as::<_, FiguresRow>(
        "SELECT k.card_id, f.*
         FROM finance.credit_cards k
         CROSS JOIN LATERAL (
           SELECT * FROM finance.card_bill_figures(k.card_id) f
           WHERE f.closes_on > $3 ORDER BY f.month LIMIT 1
         ) f
         WHERE k.company_id = $1 AND k.card_id = ANY($2)",
    )
    .bind(company_id)
    .bind(card_ids)
    .bind(today)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| (row.card_id, row.into_figures(company_id)))
    .collect();
    rows.into_iter()
        .map(|row| {
            let balance = row.balance;
            let card = row.into_card()?;
            let current_bill = next
                .remove(&card.card_id())
                .filter(|figures| figures.bill.month == card.month_of(today));
            Ok((
                card.card_id(),
                CreditView {
                    card,
                    balance,
                    current_bill,
                },
            ))
        })
        .collect()
}

async fn figures(
    executor: impl PgExecutor<'_>,
    company_id: Uuid,
    card_id: Uuid,
) -> Result<Vec<BillFigures>, RepositoryError> {
    Ok(sqlx::query_as::<_, FiguresRow>(
        "SELECT k.card_id, f.*
         FROM finance.credit_cards k CROSS JOIN LATERAL finance.card_bill_figures(k.card_id) f
         WHERE k.company_id = $1 AND k.card_id = $2 ORDER BY f.month",
    )
    .bind(company_id)
    .bind(card_id)
    .fetch_all(executor)
    .await?
    .into_iter()
    .map(|row| row.into_figures(company_id))
    .collect())
}

#[derive(sqlx::FromRow)]
struct EntryRow {
    id: Uuid,
    company_id: Uuid,
    card_id: Uuid,
    kind: String,
    transaction_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    reversed_at: Option<DateTime<Utc>>,
    numbers: Vec<i16>,
    months: Vec<NaiveDate>,
    amounts: Vec<i64>,
}

impl EntryRow {
    fn into_entry(self) -> Result<CardEntry, RepositoryError> {
        Ok(CardEntry {
            id: self.id,
            company_id: self.company_id,
            card_id: self.card_id,
            kind: self.kind.parse().map_err(corrupt)?,
            transaction_id: self.transaction_id,
            created_at: self.created_at,
            reversed_at: self.reversed_at,
            installments: self
                .numbers
                .into_iter()
                .zip(self.months.into_iter().zip(self.amounts))
                .map(|(number, (month, amount))| CardInstallment {
                    number,
                    month,
                    amount,
                })
                .collect(),
        })
    }
}

pub struct PgCreditCardRepository {
    pool: PgPool,
}

impl PgCreditCardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CreditCardRepository for PgCreditCardRepository {
    async fn of_accounts(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<Vec<CreditCard>, RepositoryError> {
        sqlx::query_as::<_, CreditCardRow>(concat!(
            select_credit_cards!(),
            " AND k.account_id = ANY($2) ORDER BY k.card_id"
        ))
        .bind(company_id)
        .bind(account_ids)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(CreditCardRow::into_card)
        .collect()
    }

    async fn bills_closed_through(
        &self,
        company_id: Uuid,
        account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT account_id, max(month) FROM finance.account_period_closes
             WHERE company_id = $1 AND account_id = ANY($2) AND compared_source = 'bill'
               AND reopened_at IS NULL
             GROUP BY account_id",
        )
        .bind(company_id)
        .bind(account_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    async fn figures(
        &self,
        company_id: Uuid,
        card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError> {
        figures(&self.pool, company_id, card_id).await
    }

    async fn entry_of(
        &self,
        company_id: Uuid,
        transaction_id: Uuid,
    ) -> Result<Option<CardEntry>, RepositoryError> {
        sqlx::query_as::<_, EntryRow>(
            "SELECT e.id, e.company_id, e.card_id, e.kind, e.transaction_id, e.created_at,
                    e.reversed_at, array_agg(i.number ORDER BY i.number) AS numbers,
                    array_agg(b.month ORDER BY i.number) AS months,
                    array_agg(i.amount ORDER BY i.number) AS amounts
             FROM finance.card_entries e
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             WHERE e.company_id = $1 AND e.transaction_id = $2 AND e.reversed_at IS NULL
             GROUP BY e.id",
        )
        .bind(company_id)
        .bind(transaction_id)
        .fetch_optional(&self.pool)
        .await?
        .map(EntryRow::into_entry)
        .transpose()
    }

    async fn bills_of_settlements(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SettlementBill>>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, i16, i64, NaiveDate)> = sqlx::query_as(
            "SELECT t.origin_id, b.id, i.number, i.amount, b.due_on
             FROM finance.transactions t
             JOIN finance.card_entries e ON e.transaction_id = t.id
             JOIN finance.card_installments i ON i.entry_id = e.id
             JOIN finance.card_bills b ON b.id = i.bill_id
             WHERE t.company_id = $1 AND t.origin = 'settlement' AND t.origin_id = ANY($2)
             ORDER BY t.origin_id, i.number",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        let mut bills: HashMap<Uuid, Vec<SettlementBill>> = HashMap::new();
        for (settlement_id, bill_id, installment, amount, due_on) in rows {
            bills
                .entry(settlement_id)
                .or_default()
                .push(SettlementBill {
                    bill_id,
                    installment,
                    amount,
                    due_on,
                });
        }
        Ok(bills)
    }
}

/// Step 4 of D4's lock order. The card's version is read by a statement of its own, after the
/// lock: whoever changed the card held the same row.
pub(super) async fn lock_credit_cards(
    conn: &mut PgConnection,
    locks: &[CreditCardLock],
) -> Result<(), RepositoryError> {
    let mut locks: Vec<&CreditCardLock> = locks.iter().collect();
    locks.sort_by_key(|lock| lock.card_id);
    for lock in locks {
        sqlx::query(
            "SELECT 1 FROM finance.credit_cards WHERE card_id = $1 AND company_id = $2 FOR UPDATE",
        )
        .bind(lock.card_id)
        .bind(lock.company_id)
        .execute(&mut *conn)
        .await?;
        let version: Option<i64> = sqlx::query_scalar(
            "SELECT version FROM finance.cards
             WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
        )
        .bind(lock.card_id)
        .bind(lock.company_id)
        .fetch_optional(&mut *conn)
        .await?;
        if version != Some(lock.version) {
            return Err(conflict("cards"));
        }
        if lock.nothing_owed
            && figures(&mut *conn, lock.company_id, lock.card_id)
                .await?
                .iter()
                .any(|bill| bill.open_amount > 0)
        {
            return Err(conflict("card_bills"));
        }
    }
    Ok(())
}

async fn write_term(
    conn: &mut PgConnection,
    card_id: Uuid,
    company_id: Uuid,
    term: &CardTerm,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.credit_card_terms
           (card_id, company_id, from_month, closing_day, due_day)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (card_id, from_month)
         DO UPDATE SET closing_day = EXCLUDED.closing_day, due_day = EXCLUDED.due_day",
    )
    .bind(card_id)
    .bind(company_id)
    .bind(term.from_month)
    .bind(term.days.closing())
    .bind(term.days.due())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn change_terms(
    conn: &mut PgConnection,
    change: &TermsChange,
) -> Result<(), RepositoryError> {
    if today() >= change.current_closes_on {
        return Err(conflict("card_bills"));
    }
    write_term(conn, change.card_id, change.company_id, &change.term).await?;
    let stored: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.card_bills
         WHERE card_id = $1 AND company_id = $2 AND month >= $3 ORDER BY month",
    )
    .bind(change.card_id)
    .bind(change.company_id)
    .bind(change.term.from_month)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = change.bills.iter().map(|bill| bill.id).collect();
    if stored != ids {
        return Err(conflict("card_bills"));
    }
    sqlx::query(
        "UPDATE finance.card_bills b SET closes_on = n.closes_on, due_on = n.due_on
         FROM UNNEST($2::uuid[], $3::date[], $4::date[]) AS n (id, closes_on, due_on)
         WHERE b.id = n.id AND b.company_id = $1",
    )
    .bind(change.company_id)
    .bind(&ids)
    .bind(
        change
            .bills
            .iter()
            .map(|bill| bill.closes_on)
            .collect::<Vec<_>>(),
    )
    .bind(
        change
            .bills
            .iter()
            .map(|bill| bill.due_on)
            .collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The cards' own rows, after their accounts.
pub(super) async fn write_credit_cards(
    conn: &mut PgConnection,
    changes: &CreditChanges,
) -> Result<(), RepositoryError> {
    for card in &changes.cards {
        sqlx::query(
            "INSERT INTO finance.credit_cards
               (card_id, company_id, account_id, controlled_from, limit_amount)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(card.card_id())
        .bind(card.company_id())
        .bind(card.account_id())
        .bind(card.controlled_from())
        .bind(card.limit())
        .execute(&mut *conn)
        .await?;
        for term in card.terms() {
            write_term(conn, card.card_id(), card.company_id(), term).await?;
        }
    }
    for card in &changes.limits {
        sqlx::query(
            "UPDATE finance.credit_cards SET limit_amount = $3
             WHERE card_id = $1 AND company_id = $2",
        )
        .bind(card.card_id())
        .bind(card.company_id())
        .bind(card.limit())
        .execute(&mut *conn)
        .await?;
    }
    for change in &changes.terms {
        change_terms(conn, change).await?;
    }
    Ok(())
}

async fn insert_bill(conn: &mut PgConnection, bill: &CardBill) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.card_bills
           (id, company_id, card_id, month, closes_on, due_on, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, now())
         ON CONFLICT (card_id, month) DO NOTHING",
    )
    .bind(bill.id)
    .bind(bill.company_id)
    .bind(bill.card_id)
    .bind(bill.month)
    .bind(bill.closes_on)
    .bind(bill.due_on)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_entry(conn: &mut PgConnection, entry: &CardEntry) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.card_entries
           (id, company_id, card_id, kind, transaction_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .bind(entry.card_id)
    .bind(entry.kind.as_str())
    .bind(entry.transaction_id)
    .bind(entry.created_at)
    .execute(&mut *conn)
    .await?;
    let parts = &entry.installments;
    let written = sqlx::query(
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         SELECT $1, n.number, $2, b.id, n.amount
         FROM UNNEST($4::smallint[], $5::date[], $6::bigint[]) AS n (number, month, amount)
         JOIN finance.card_bills b
           ON b.card_id = $3 AND b.company_id = $2 AND b.month = n.month
         ORDER BY n.number",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .bind(entry.card_id)
    .bind(parts.iter().map(|part| part.number).collect::<Vec<_>>())
    .bind(parts.iter().map(|part| part.month).collect::<Vec<_>>())
    .bind(parts.iter().map(|part| part.amount).collect::<Vec<_>>())
    .execute(&mut *conn)
    .await?;
    if usize::try_from(written.rows_affected()).ok() != Some(parts.len()) {
        return Err(conflict("card_bills"));
    }
    Ok(())
}

/// Read again under the card's lock: the bills the use case took the keys of, none with a live
/// payment.
async fn check_reversible(
    conn: &mut PgConnection,
    entry: &CardEntry,
) -> Result<(), RepositoryError> {
    let stored: Vec<(NaiveDate, bool)> = sqlx::query_as(
        "SELECT b.month, EXISTS (
                  SELECT 1 FROM finance.card_bill_payments p
                  WHERE p.bill_id = b.id AND p.reversed_at IS NULL)
         FROM finance.card_installments i JOIN finance.card_bills b ON b.id = i.bill_id
         WHERE i.entry_id = $1 AND i.company_id = $2 ORDER BY i.number",
    )
    .bind(entry.id)
    .bind(entry.company_id)
    .fetch_all(&mut *conn)
    .await?;
    let read = entry.installments.iter().map(|part| (part.month, false));
    if read.eq(stored) {
        Ok(())
    } else {
        Err(conflict("card_bills"))
    }
}

/// The bills and the entries, after the transactions they point to.
pub(super) async fn write_card_entries(
    conn: &mut PgConnection,
    changes: &CreditChanges,
) -> Result<(), RepositoryError> {
    for bill in &changes.bills {
        insert_bill(conn, bill).await?;
    }
    for change in &changes.entries {
        match change {
            Stored::New(entry) => insert_entry(conn, entry).await?,
            Stored::Changed(entry) => {
                check_reversible(conn, entry).await?;
                let reversed = sqlx::query(
                    "UPDATE finance.card_entries SET reversed_at = $3
                     WHERE id = $1 AND company_id = $2 AND reversed_at IS NULL",
                )
                .bind(entry.id)
                .bind(entry.company_id)
                .bind(entry.reversed_at)
                .execute(&mut *conn)
                .await?;
                if reversed.rows_affected() != 1 {
                    return Err(conflict("card_entries"));
                }
            }
        }
    }
    Ok(())
}
