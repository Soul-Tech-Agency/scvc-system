//! ADR 0025 S1-B: the payment row shared by two companies, its reads per side, and the locks its
//! commits take (Delta 3b, Delta 4).
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::conflict;
use super::document_repository::is_payroll_payment;
use super::payroll_records::is_intercompany_payroll_title;
use crate::application::repositories::traits::credit_card_repository::REFUND_OVER_PURCHASE;
use crate::application::repositories::traits::sharing_repository::{
    BothSidesLabel, DifferingBalance, ExpenseView, LiveOffer, OfferState, PaymentFilter,
    PaymentView,
};
use crate::application::repositories::traits::unit_of_work::{
    Changes, INTERCOMPANY_REFUND_GONE, INTERCOMPANY_SETTLEMENT_GONE, OFFER_GONE, OfferUse,
    PAYMENT_GONE, PAYMENT_REFUNDED, PAYMENT_SETTLED, Stored,
};
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, ExpenseSide, IntercompanyPayment, IntercompanyPaymentData, PaymentReversal,
    PaymentSide, PaymentSnapshots,
};
use crate::enterprise::entities::intercompany_refund::{
    IntercompanyRefund, RefundAccountSide, RefundExpenseSide, RefundReversal,
};
use crate::enterprise::entities::intercompany_settlement::{
    IntercompanySettlement, PairKind, PairReversal, PairSide,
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
        CASE WHEN p.account_company_id = $1 THEN p.receivable_title_id END AS receivable_title_id,
        EXISTS (SELECT 1 FROM finance.card_entries e
                WHERE e.transaction_id = p.transaction_id
                  AND e.company_id = p.account_company_id) AS credit_card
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
    credit_card: bool,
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
        credit_card: row.credit_card,
        refunds: Vec::new(),
        payroll_hidden: false,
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

pub(super) async fn payroll_of(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, RepositoryError> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let found: Vec<Uuid> = sqlx::query_scalar(concat!(
        "SELECT t.id FROM finance.titles t
         WHERE t.company_id = $1 AND t.id = ANY($2) AND ",
        is_intercompany_payroll_title!("t"),
        " UNION ALL
         SELECT m.id FROM finance.transactions m
         LEFT JOIN finance.settlements s
           ON m.origin = 'settlement' AND s.id = m.origin_id AND s.company_id = $1
         LEFT JOIN finance.titles t ON t.id = s.title_id AND t.company_id = $1
         LEFT JOIN finance.intercompany_payments pay
           ON m.origin = 'intercompany' AND pay.id = m.origin_id
         WHERE m.company_id = $1 AND m.id = ANY($2)
           AND (",
        is_intercompany_payroll_title!("t"),
        " OR (pay.id IS NOT NULL AND ",
        is_payroll_payment!(),
        "))
         UNION ALL
         SELECT pay.id FROM finance.intercompany_payments pay
         WHERE pay.id = ANY($2) AND (pay.expense_company_id = $1 OR pay.account_company_id = $1)
           AND ",
        is_payroll_payment!()
    ))
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(found.into_iter().collect())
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
        let refunded: bool = sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM finance.intercompany_refunds
               WHERE payment_id = $1 AND reversed_at IS NULL)",
        )
        .bind(payment.id())
        .fetch_one(&mut *conn)
        .await?;
        if refunded {
            return Err(gone(PAYMENT_REFUNDED));
        }
    }
    lock_refunded_payments(conn, changes).await
}

/// The same step for a refund and its reversal: the payment row `FOR UPDATE`, then what its live
/// refunds sum, or whether the one to reverse is still live.
async fn lock_refunded_payments(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    for change in &changes.intercompany_refunds {
        let refund = change.entity();
        let payment: Option<(i64, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT net_amount, deleted_at FROM finance.intercompany_payments
             WHERE id = $1 AND expense_company_id IS NOT NULL AND account_company_id IS NOT NULL
             FOR UPDATE",
        )
        .bind(refund.payment_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((net_amount, None)) = payment else {
            return Err(gone(PAYMENT_GONE));
        };
        let (refunded, live): (i64, bool) = sqlx::query_as(
            "SELECT COALESCE(SUM(amount), 0)::bigint, COALESCE(bool_or(id = $2), false)
             FROM finance.intercompany_refunds WHERE payment_id = $1 AND reversed_at IS NULL",
        )
        .bind(refund.payment_id)
        .bind(refund.id)
        .fetch_one(&mut *conn)
        .await?;
        match change {
            Stored::New(_) if refund.amount > net_amount - refunded => {
                return Err(gone(REFUND_OVER_PURCHASE));
            }
            Stored::Changed(_) if !live => return Err(gone(INTERCOMPANY_REFUND_GONE)),
            _ => {}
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
    let of_payments = changes
        .intercompany_payments
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(payment) => Some(
                payment
                    .expense()
                    .map(|side| side.payable_title_id)
                    .into_iter()
                    .chain(payment.account().map(|side| side.receivable_title_id))
                    .collect::<Vec<Uuid>>(),
            ),
            Stored::New(_) => None,
        });
    let of_refunds = changes
        .intercompany_refunds
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(refund) => Some(refund.reverse_debts()),
            Stored::New(_) => None,
        });
    for debts in of_payments.chain(of_refunds) {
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

#[derive(sqlx::FromRow)]
struct RefundRow {
    id: Uuid,
    payment_id: Uuid,
    amount: i64,
    reduced_amount: i64,
    payroll: bool,
    refunded_on: NaiveDate,
    expense_company_id: Option<Uuid>,
    expense_refund_id: Option<Uuid>,
    expense_reduction_id: Option<Uuid>,
    expense_receivable_id: Option<Uuid>,
    account_company_id: Option<Uuid>,
    account_transaction_id: Option<Uuid>,
    account_reduction_id: Option<Uuid>,
    account_payable_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
}

impl From<RefundRow> for IntercompanyRefund {
    fn from(row: RefundRow) -> Self {
        Self {
            id: row.id,
            payment_id: row.payment_id,
            amount: row.amount,
            reduced_amount: row.reduced_amount,
            payroll: row.payroll,
            refunded_on: row.refunded_on,
            expense: row.expense_company_id.zip(row.expense_refund_id).map(
                |(company_id, refund_id)| RefundExpenseSide {
                    company_id,
                    refund_id,
                    reduction_id: row.expense_reduction_id,
                    receivable_id: row.expense_receivable_id,
                },
            ),
            account: row.account_company_id.zip(row.account_transaction_id).map(
                |(company_id, transaction_id)| RefundAccountSide {
                    company_id,
                    transaction_id,
                    reduction_id: row.account_reduction_id,
                    payable_id: row.account_payable_id,
                },
            ),
            created_by: row.created_by,
            created_at: row.created_at,
            reversal: row
                .reversed_by
                .zip(row.reversed_at)
                .map(|(reversed_by, reversed_at)| RefundReversal {
                    reversed_by,
                    reversed_at,
                }),
        }
    }
}

pub(super) async fn find_refund(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
) -> Result<Option<IntercompanyRefund>, RepositoryError> {
    let row: Option<RefundRow> = sqlx::query_as(
        "SELECT * FROM finance.intercompany_refunds
         WHERE id = $2 AND (expense_company_id = $1 OR account_company_id = $1)",
    )
    .bind(company_id)
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Into::into))
}

pub(super) async fn refunds_of(
    pool: &PgPool,
    company_id: Uuid,
    payment_ids: &[Uuid],
) -> Result<Vec<IntercompanyRefund>, RepositoryError> {
    if payment_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<RefundRow> = sqlx::query_as(
        "SELECT * FROM finance.intercompany_refunds
         WHERE payment_id = ANY($2) AND (expense_company_id = $1 OR account_company_id = $1)
           AND reversed_at IS NULL
         ORDER BY refunded_on, created_at, id",
    )
    .bind(company_id)
    .bind(payment_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub(super) async fn refund_payments(
    pool: &PgPool,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, (Uuid, String)>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT r.id, p.id, CASE WHEN r.expense_company_id = $1 THEN p.account_company_name
                           ELSE p.expense_company_name END
         FROM finance.intercompany_refunds r
         JOIN finance.intercompany_payments p ON p.id = r.payment_id
         WHERE r.id = ANY($2) AND (r.expense_company_id = $1 OR r.account_company_id = $1)",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, payment_id, name)| (id, (payment_id, name)))
        .collect())
}

/// Written under the payment's lock, which the start of the commit took.
pub(super) async fn write_refund(
    conn: &mut PgConnection,
    change: &Stored<IntercompanyRefund>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(refund) => {
            let (expense, account) = (refund.expense, refund.account);
            sqlx::query(
                "INSERT INTO finance.intercompany_refunds
                   (id, payment_id, amount, reduced_amount, payroll, refunded_on,
                    expense_company_id, expense_refund_id, expense_reduction_id,
                    expense_receivable_id, account_company_id, account_transaction_id,
                    account_reduction_id, account_payable_id, created_by, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
            )
            .bind(refund.id)
            .bind(refund.payment_id)
            .bind(refund.amount)
            .bind(refund.reduced_amount)
            .bind(refund.payroll)
            .bind(refund.refunded_on)
            .bind(expense.map(|side| side.company_id))
            .bind(expense.map(|side| side.refund_id))
            .bind(expense.and_then(|side| side.reduction_id))
            .bind(expense.and_then(|side| side.receivable_id))
            .bind(account.map(|side| side.company_id))
            .bind(account.map(|side| side.transaction_id))
            .bind(account.and_then(|side| side.reduction_id))
            .bind(account.and_then(|side| side.payable_id))
            .bind(refund.created_by)
            .bind(refund.created_at)
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(refund) => {
            let Some(reversal) = refund.reversal else {
                return Ok(());
            };
            let reversed = sqlx::query(
                "UPDATE finance.intercompany_refunds SET reversed_at = $2, reversed_by = $3
                 WHERE id = $1 AND reversed_at IS NULL",
            )
            .bind(refund.id)
            .bind(reversal.reversed_at)
            .bind(reversal.reversed_by)
            .execute(&mut *conn)
            .await?;
            if reversed.rows_affected() != 1 {
                return Err(gone(INTERCOMPANY_REFUND_GONE));
            }
        }
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct PairRow {
    id: Uuid,
    link_id: Option<Uuid>,
    initiator_company_id: Option<Uuid>,
    initiator_record_id: Option<Uuid>,
    initiator_company_name: String,
    counterpart_company_id: Option<Uuid>,
    counterpart_record_id: Option<Uuid>,
    counterpart_company_name: String,
    amount: i64,
    settled_on: NaiveDate,
    reason: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    deleted_by: Option<Uuid>,
    reversal_reason: Option<String>,
}

impl PairRow {
    fn into_pair(self, kind: PairKind) -> IntercompanySettlement {
        let row = self;
        let side = |company_id: Option<Uuid>, record_id: Option<Uuid>| {
            company_id
                .zip(record_id)
                .map(|(company_id, record_id)| PairSide {
                    company_id,
                    record_id,
                })
        };
        IntercompanySettlement {
            id: row.id,
            kind,
            link_id: row.link_id,
            initiator: side(row.initiator_company_id, row.initiator_record_id),
            initiator_company_name: row.initiator_company_name,
            counterpart: side(row.counterpart_company_id, row.counterpart_record_id),
            counterpart_company_name: row.counterpart_company_name,
            amount: row.amount,
            settled_on: row.settled_on,
            reason: row.reason,
            created_by: row.created_by,
            created_at: row.created_at,
            reversal: row
                .deleted_by
                .zip(row.deleted_at)
                .zip(row.reversal_reason)
                .map(|((reversed_by, reversed_at), reason)| PairReversal {
                    reversed_by,
                    reversed_at,
                    reason,
                }),
        }
    }
}

pub(super) async fn find_intercompany_settlement(
    pool: &PgPool,
    company_id: Uuid,
    id: Uuid,
    kind: PairKind,
) -> Result<Option<IntercompanySettlement>, RepositoryError> {
    let row: Option<PairRow> = sqlx::query_as(
        "SELECT id, link_id, initiator_company_id, initiator_record_id, initiator_company_name,
                counterpart_company_id, counterpart_record_id, counterpart_company_name, amount,
                settled_on, reason, created_by, created_at, deleted_at, deleted_by, reversal_reason
         FROM finance.intercompany_settlements
         WHERE id = $2 AND kind = $3
           AND (initiator_company_id = $1 OR counterpart_company_id = $1)",
    )
    .bind(company_id)
    .bind(id)
    .bind(kind.as_str())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| row.into_pair(kind)))
}

pub(super) async fn paid_on_both_sides(
    pool: &PgPool,
    company_id: Uuid,
    settlement_ids: &[Uuid],
) -> Result<HashMap<Uuid, BothSidesLabel>, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT initiator_record_id, id, counterpart_company_name
         FROM finance.intercompany_settlements
         WHERE kind = 'payment' AND deleted_at IS NULL AND counterpart_company_id IS NOT NULL
           AND initiator_company_id = $1 AND initiator_record_id = ANY($2)
         UNION ALL
         SELECT counterpart_record_id, id, initiator_company_name
         FROM finance.intercompany_settlements
         WHERE kind = 'payment' AND deleted_at IS NULL AND initiator_company_id IS NOT NULL
           AND counterpart_company_id = $1 AND counterpart_record_id = ANY($2)",
    )
    .bind(company_id)
    .bind(settlement_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(settlement_id, pair_id, other_company_name)| {
            let label = BothSidesLabel {
                pair_id,
                other_company_name,
            };
            (settlement_id, label)
        })
        .collect())
}

pub(super) async fn differing_balances(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<DifferingBalance>, RepositoryError> {
    let rows: Vec<(Uuid, i64, Uuid, String, i64)> = sqlx::query_as(
        "WITH pairs AS (
           SELECT id, settled_on, payable_title_id AS title_id,
                  receivable_title_id AS other_title_id, account_company_id AS other_company_id,
                  account_company_name AS other_company_name
           FROM finance.intercompany_payments
           WHERE expense_company_id = $1 AND account_company_id IS NOT NULL
             AND deleted_at IS NULL
           UNION ALL
           SELECT id, settled_on, receivable_title_id, payable_title_id, expense_company_id,
                  expense_company_name
           FROM finance.intercompany_payments
           WHERE account_company_id = $1 AND expense_company_id IS NOT NULL
             AND deleted_at IS NULL
         ), balances AS (
           SELECT p.*,
                  (SELECT SUM(i.amount - i.settled)::bigint FROM finance.installments i
                   WHERE i.title_id = p.title_id) AS open_amount,
                  (SELECT SUM(i.amount - i.settled)::bigint FROM finance.installments i
                   WHERE i.title_id = p.other_title_id) AS other_open_amount
           FROM pairs p
         )
         SELECT title_id, open_amount, other_company_id, other_company_name, other_open_amount
         FROM balances
         WHERE open_amount <> other_open_amount
         ORDER BY settled_on DESC, id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(title_id, open_amount, other_company_id, other_company_name, other_open_amount)| {
                DifferingBalance {
                    title_id,
                    open_amount,
                    other_company_id,
                    other_company_name,
                    other_open_amount,
                }
            },
        )
        .collect())
}

/// #140 A3.3: before any title, the payments whose titles a new pair closes, `FOR SHARE`, and the
/// row of a pair being reversed, `FOR UPDATE`; each state read on the locked row.
pub(super) async fn lock_intercompany_settlements(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    if !changes.held_payments.is_empty() {
        let held: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.intercompany_payments
             WHERE id = ANY($1) AND deleted_at IS NULL
               AND expense_company_id IS NOT NULL AND account_company_id IS NOT NULL
             ORDER BY id FOR SHARE",
        )
        .bind(&changes.held_payments)
        .fetch_all(&mut *conn)
        .await?;
        if held.len() != changes.held_payments.len() {
            return Err(gone(PAYMENT_GONE));
        }
    }
    for change in &changes.intercompany_settlements {
        let Stored::Changed(pair) = change else {
            continue;
        };
        let live: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.intercompany_settlements
             WHERE id = $1 AND deleted_at IS NULL
               AND initiator_company_id IS NOT NULL AND counterpart_company_id IS NOT NULL
             FOR UPDATE",
        )
        .bind(pair.id)
        .fetch_optional(&mut *conn)
        .await?;
        if live.is_none() {
            return Err(gone(INTERCOMPANY_SETTLEMENT_GONE));
        }
    }
    Ok(())
}

pub(super) async fn write_intercompany_settlement(
    conn: &mut PgConnection,
    change: &Stored<IntercompanySettlement>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(pair) => {
            let (initiator, counterpart) = (pair.initiator.as_ref(), pair.counterpart.as_ref());
            sqlx::query(
                "INSERT INTO finance.intercompany_settlements
                   (id, kind, link_id, initiator_company_id, initiator_record_id,
                    initiator_company_name, counterpart_company_id, counterpart_record_id,
                    counterpart_company_name, amount, settled_on, reason, created_by, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(pair.id)
            .bind(pair.kind.as_str())
            .bind(pair.link_id)
            .bind(initiator.map(|side| side.company_id))
            .bind(initiator.map(|side| side.record_id))
            .bind(&pair.initiator_company_name)
            .bind(counterpart.map(|side| side.company_id))
            .bind(counterpart.map(|side| side.record_id))
            .bind(&pair.counterpart_company_name)
            .bind(pair.amount)
            .bind(pair.settled_on)
            .bind(&pair.reason)
            .bind(pair.created_by)
            .bind(pair.created_at)
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(pair) => {
            let Some(reversal) = &pair.reversal else {
                return Ok(());
            };
            let reversed = sqlx::query(
                "UPDATE finance.intercompany_settlements
                 SET deleted_at = $2, deleted_by = $3, reversal_reason = $4
                 WHERE id = $1 AND deleted_at IS NULL",
            )
            .bind(pair.id)
            .bind(reversal.reversed_at)
            .bind(reversal.reversed_by)
            .bind(&reversal.reason)
            .execute(&mut *conn)
            .await?;
            if reversed.rows_affected() != 1 {
                return Err(gone(INTERCOMPANY_SETTLEMENT_GONE));
            }
        }
    }
    Ok(())
}
