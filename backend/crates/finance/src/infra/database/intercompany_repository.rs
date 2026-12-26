//! ADR 0025 S1-B: the payment row shared by two companies, its reads per side, and the locks its
//! commits take (Delta 3b, Delta 4).
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use crate::application::repositories::traits::sharing_repository::{
    ExpenseView, LiveOffer, OfferState, PaymentFilter, PaymentView,
};
use crate::application::repositories::traits::unit_of_work::{
    Changes, OFFER_GONE, OfferUse, PAYMENT_GONE, PAYMENT_SETTLED, Stored,
};
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, ExpenseSide, IntercompanyPayment, IntercompanyPaymentData, PaymentReversal,
    PaymentSide, PaymentSnapshots,
};

fn gone(name: &str) -> RepositoryError {
    RepositoryError::Conflict(name.to_string())
}

pub(super) async fn offer_state(
    pool: &PgPool,
    offered_to_company_id: Uuid,
    account_id: Uuid,
) -> Result<OfferState, RepositoryError> {
    let row: Option<(Uuid, Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT o.id, o.link_id, o.account_company_id,
                (o.withdrawn_at IS NULL AND l.removed_at IS NULL) AS live
         FROM finance.account_offers o
         JOIN finance.sharing_links l ON l.id = o.link_id
         WHERE o.account_id = $1 AND o.offered_to_company_id = $2
         ORDER BY live DESC, o.created_at DESC, o.id DESC
         LIMIT 1",
    )
    .bind(account_id)
    .bind(offered_to_company_id)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        None => OfferState::Never,
        Some((_, _, _, false)) => OfferState::Gone,
        Some((offer_id, link_id, account_company_id, true)) => OfferState::Live(LiveOffer {
            offer_id,
            link_id,
            account_company_id,
        }),
    })
}

#[derive(sqlx::FromRow)]
struct PaymentRow {
    id: Uuid,
    link_id: Option<Uuid>,
    expense_company_id: Option<Uuid>,
    settlement_id: Option<Uuid>,
    payable_title_id: Option<Uuid>,
    account_company_id: Option<Uuid>,
    account_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    receivable_title_id: Option<Uuid>,
    expense_company_name: String,
    account_company_name: String,
    account_name: String,
    description: String,
    net_amount: i64,
    settled_on: NaiveDate,
    payroll: Option<bool>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    deleted_by: Option<Uuid>,
}

fn payment_of(row: PaymentRow) -> IntercompanyPayment {
    let expense = match (
        row.expense_company_id,
        row.settlement_id,
        row.payable_title_id,
    ) {
        (Some(company_id), Some(settlement_id), Some(payable_title_id)) => Some(ExpenseSide {
            company_id,
            settlement_id,
            payable_title_id,
        }),
        _ => None,
    };
    let account = match (
        row.account_company_id,
        row.account_id,
        row.transaction_id,
        row.receivable_title_id,
    ) {
        (Some(company_id), Some(account_id), Some(transaction_id), Some(receivable_title_id)) => {
            Some(AccountSide {
                company_id,
                account_id,
                transaction_id,
                receivable_title_id,
            })
        }
        _ => None,
    };
    IntercompanyPayment::restore(IntercompanyPaymentData {
        id: row.id,
        link_id: row.link_id,
        expense,
        account,
        snapshots: PaymentSnapshots {
            expense_company_name: row.expense_company_name,
            account_company_name: row.account_company_name,
            account_name: row.account_name,
            description: row.description,
        },
        net_amount: row.net_amount,
        settled_on: row.settled_on,
        payroll: row.payroll,
        created_by: row.created_by,
        created_at: row.created_at,
        reversal: row
            .deleted_at
            .zip(row.deleted_by)
            .map(|(deleted_at, deleted_by)| PaymentReversal {
                deleted_at,
                deleted_by,
            }),
    })
}

pub(super) async fn find_payment(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<IntercompanyPayment>, RepositoryError> {
    let row: Option<PaymentRow> = sqlx::query_as(
        "SELECT id, link_id, expense_company_id, settlement_id, payable_title_id,
                account_company_id, account_id, transaction_id, receivable_title_id,
                expense_company_name, account_company_name, account_name, description,
                net_amount, settled_on, payroll, created_by, created_at, deleted_at, deleted_by
         FROM finance.intercompany_payments
         WHERE id = $2 AND (expense_company_id = $1 OR account_company_id = $1)",
    )
    .bind(company_id)
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(payment_of))
}

const SELECT_VIEWS: &str =
    "SELECT p.id, COALESCE(p.expense_company_id = $1, false) AS expense_side,
        p.expense_company_name, p.account_company_name, p.account_name, p.description,
        p.net_amount, p.settled_on, p.created_at, p.deleted_at IS NOT NULL AS reversed,
        CASE WHEN p.expense_company_id = $1 THEN p.account_company_id IS NULL
             ELSE p.expense_company_id IS NULL END AS other_purged,
        CASE WHEN p.expense_company_id = $1 THEN p.settlement_id END AS settlement_id,
        CASE WHEN p.expense_company_id = $1 THEN p.payable_title_id END AS payable_title_id,
        s.title_id, s.installment_number, s.amount, s.interest, s.discount,
        CASE WHEN p.account_company_id = $1 THEN p.account_id END AS account_id,
        CASE WHEN p.account_company_id = $1 THEN p.transaction_id END AS transaction_id,
        CASE WHEN p.account_company_id = $1 THEN p.receivable_title_id END AS receivable_title_id
 FROM finance.intercompany_payments p
 LEFT JOIN finance.settlements s
   ON p.expense_company_id = $1 AND s.id = p.settlement_id AND s.company_id = $1";

#[derive(sqlx::FromRow)]
struct ViewRow {
    id: Uuid,
    expense_side: bool,
    expense_company_name: String,
    account_company_name: String,
    account_name: String,
    description: String,
    net_amount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    reversed: bool,
    other_purged: bool,
    settlement_id: Option<Uuid>,
    payable_title_id: Option<Uuid>,
    title_id: Option<Uuid>,
    installment_number: Option<i16>,
    amount: Option<i64>,
    interest: Option<i64>,
    discount: Option<i64>,
    account_id: Option<Uuid>,
    transaction_id: Option<Uuid>,
    receivable_title_id: Option<Uuid>,
}

fn view_of(company_id: Uuid, row: ViewRow) -> PaymentView {
    let (side, other_company_name) = if row.expense_side {
        (PaymentSide::Expense, row.account_company_name)
    } else {
        (PaymentSide::Account, row.expense_company_name)
    };
    let expense = match (
        row.settlement_id,
        row.payable_title_id,
        row.title_id,
        row.installment_number,
        row.amount,
        row.interest,
        row.discount,
    ) {
        (
            Some(settlement_id),
            Some(payable_title_id),
            Some(title_id),
            Some(installment_number),
            Some(amount),
            Some(interest),
            Some(discount),
        ) => Some(ExpenseView {
            settlement_id,
            title_id,
            installment_number,
            payable_title_id,
            amount,
            interest,
            discount,
        }),
        _ => None,
    };
    let account = match (row.account_id, row.transaction_id, row.receivable_title_id) {
        (Some(account_id), Some(transaction_id), Some(receivable_title_id)) => Some(AccountSide {
            company_id,
            account_id,
            transaction_id,
            receivable_title_id,
        }),
        _ => None,
    };
    PaymentView {
        id: row.id,
        side,
        other_company_name,
        account_name: row.account_name,
        description: row.description,
        net: row.net_amount,
        settled_on: row.settled_on,
        other_company_purged: row.other_purged,
        reversed: row.reversed,
        expense,
        account,
        created_at: row.created_at,
    }
}

pub(super) async fn view(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<PaymentView>, RepositoryError> {
    Ok(views_of(pool, company_id, &[id]).await?.pop())
}

pub(super) async fn views_of(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<PaymentView>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<ViewRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_VIEWS} WHERE p.id = ANY($2)
           AND (p.expense_company_id = $1 OR p.account_company_id = $1)
         ORDER BY p.id"
    )))
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| view_of(company_id, row))
        .collect())
}

const FILTER_VIEWS: &str = " WHERE (p.expense_company_id = $1 OR p.account_company_id = $1)
   AND ($2::text IS NULL
        OR ($2 = 'expense' AND p.expense_company_id = $1)
        OR ($2 = 'account' AND p.account_company_id = $1))
   AND ($3::date IS NULL OR p.settled_on >= $3)
   AND ($4::date IS NULL OR p.settled_on <= $4)";

pub(super) async fn views(
    pool: &PgPool,
    company_id: Uuid,
    filter: &PaymentFilter,
    page: &PageRequest,
) -> Result<Page<PaymentView>, RepositoryError> {
    let side = filter.side.map(|side| side.as_str());
    let rows: Vec<ViewRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_VIEWS}{FILTER_VIEWS}
         ORDER BY p.settled_on DESC, p.created_at DESC, p.id DESC LIMIT $5 OFFSET $6"
    )))
    .bind(company_id)
    .bind(side)
    .bind(filter.period.from())
    .bind(filter.period.to())
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(pool)
    .await?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM finance.intercompany_payments p{FILTER_VIEWS}"
    )))
    .bind(company_id)
    .bind(side)
    .bind(filter.period.from())
    .bind(filter.period.to())
    .fetch_one(pool)
    .await?;
    Ok(Page {
        items: rows
            .into_iter()
            .map(|row| view_of(company_id, row))
            .collect(),
        total,
    })
}

/// Step 3 of ADR 0053 D4's lock order for a reversal: the payment row `FOR UPDATE`, its state read
/// on the locked row.
pub(super) async fn lock_reversed_payments(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    for change in &changes.intercompany_payments {
        let Stored::Changed(payment) = change else {
            continue;
        };
        let deleted: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT deleted_at FROM finance.intercompany_payments WHERE id = $1 FOR UPDATE",
        )
        .bind(payment.id())
        .fetch_optional(&mut *conn)
        .await?;
        if !matches!(deleted, Some(None)) {
            return Err(gone(PAYMENT_GONE));
        }
    }
    Ok(())
}

/// The rest of a reversal's prefix (DBA 3.1), after the cards: every title of the commit in global
/// id order, then the inter-company titles' live settlements, checked under those locks.
pub(super) async fn lock_reversed_titles(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    for change in &changes.intercompany_payments {
        let Stored::Changed(payment) = change else {
            continue;
        };
        let mut ids: Vec<Uuid> = changes
            .titles
            .iter()
            .map(|change| change.entity().id())
            .collect();
        ids.sort();
        ids.dedup();
        sqlx::query("SELECT id FROM finance.titles WHERE id = ANY($1) ORDER BY id FOR UPDATE")
            .bind(&ids)
            .execute(&mut *conn)
            .await?;
        let debts: Vec<Uuid> = payment
            .expense()
            .map(|side| side.payable_title_id)
            .into_iter()
            .chain(payment.account().map(|side| side.receivable_title_id))
            .collect();
        let settled: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.settlements WHERE title_id = ANY($1) AND deleted_at IS NULL)",
        )
        .bind(&debts)
        .fetch_one(&mut *conn)
        .await?;
        if settled {
            return Err(gone(PAYMENT_SETTLED));
        }
    }
    Ok(())
}

/// A payment's prefix (DBA 3.1): the link, then the offer, `FOR SHARE`, each still live.
pub(super) async fn lock_offer_use(
    conn: &mut PgConnection,
    offer_use: &OfferUse,
) -> Result<(), RepositoryError> {
    let link: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.sharing_links WHERE id = $1 AND removed_at IS NULL FOR SHARE",
    )
    .bind(offer_use.link_id)
    .fetch_optional(&mut *conn)
    .await?;
    if link.is_none() {
        return Err(gone(OFFER_GONE));
    }
    let offer: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.account_offers
         WHERE id = $1 AND link_id = $2 AND offered_to_company_id = $3 AND withdrawn_at IS NULL
         FOR SHARE",
    )
    .bind(offer_use.offer_id)
    .bind(offer_use.link_id)
    .bind(offer_use.offered_to_company_id)
    .fetch_optional(&mut *conn)
    .await?;
    if offer.is_none() {
        return Err(gone(OFFER_GONE));
    }
    Ok(())
}

pub(super) async fn insert_payment(
    conn: &mut PgConnection,
    payment: &IntercompanyPayment,
) -> Result<(), RepositoryError> {
    let expense = payment.expense();
    let account = payment.account();
    let snapshots = payment.snapshots();
    sqlx::query(
        "INSERT INTO finance.intercompany_payments
           (id, link_id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at, payroll)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
    )
    .bind(payment.id())
    .bind(payment.link_id())
    .bind(expense.map(|side| side.company_id))
    .bind(expense.map(|side| side.settlement_id))
    .bind(expense.map(|side| side.payable_title_id))
    .bind(account.map(|side| side.company_id))
    .bind(account.map(|side| side.account_id))
    .bind(account.map(|side| side.transaction_id))
    .bind(account.map(|side| side.receivable_title_id))
    .bind(&snapshots.expense_company_name)
    .bind(&snapshots.account_company_name)
    .bind(&snapshots.account_name)
    .bind(&snapshots.description)
    .bind(payment.net_amount())
    .bind(payment.settled_on())
    .bind(payment.created_by())
    .bind(payment.created_at())
    .bind(payment.payroll())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(super) async fn mark_reversed(
    conn: &mut PgConnection,
    payment: &IntercompanyPayment,
) -> Result<(), RepositoryError> {
    let Some(reversal) = payment.reversal() else {
        return Ok(());
    };
    let updated = sqlx::query(
        "UPDATE finance.intercompany_payments SET deleted_at = $2, deleted_by = $3
         WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(payment.id())
    .bind(reversal.deleted_at)
    .bind(reversal.deleted_by)
    .execute(&mut *conn)
    .await?;
    if updated.rows_affected() == 1 {
        Ok(())
    } else {
        Err(conflict("intercompany_payments"))
    }
}
