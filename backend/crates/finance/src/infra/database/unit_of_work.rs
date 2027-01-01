use std::collections::BTreeSet;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, PurchaseRequestExpenseChanged};
use shared_kernel::period_lock::share_periods;
use shared_kernel::{CallerKind, RepositoryError, idempotency, inbox, outbox};
use sqlx::postgres::PgDatabaseError;
use sqlx::{PgConnection, PgPool, Postgres};
use uuid::Uuid;

use super::allocations::{self, SALE_ALLOCATIONS, WITHDRAWAL_WAIVER_ALLOCATIONS};
use super::card_repository::{
    check_account_without_card, lock_names, lock_payment_cards, write_card, write_mark,
};
use super::contract_advances::is_in_contract;
use super::contract_repository::highest_sequence;
use super::credit_card_repository::{lock_credit_cards, write_card_entries, write_credit_cards};
use super::figure_rules::withheld_pieces;
use super::fiscal_note_titles::lets_its_note_go;
use super::harvest_closing_repository::{insert_closing, update_closing};
use super::intercompany_repository::write_refund as write_intercompany_refund;
use super::intercompany_repository::{
    insert_payment, lock_intercompany_settlements, lock_offer_use, lock_reversed_payments,
    lock_reversed_titles, mark_reversed, write_intercompany_settlement,
};
use super::monthly_withholding_repository::MonthRow;
use super::paid_by_other_repository::{
    purge_reimbursements, write_labels, write_reimbursements, write_uses,
};
use super::partner_contract_attachment_repository as partner_attachments;
use super::partner_contract_repository::write_partner_contract;
use super::quality_standard_repository::{write_contract_quality, write_standard};
use super::salary_lines;
use super::service_contract_repository::{WAIVER_REMAINING, write_service};
use super::shareholder_repository::write_shareholder;
use super::sharing_repository::{
    delete_offers_of_account, write_account_offer, write_sharing_link,
};
use super::shortfall_charges;
use super::title_repository::month_guides;
use super::undo_hold::undo_receipts;
use super::withholding_tax_repository::lock_tax;
use super::{INBOX, WRITE_IDEMPOTENCY, conflict, corrupt, write_error};
use crate::application::repositories::traits::unit_of_work::ContractMark;
use crate::application::repositories::traits::unit_of_work::{
    AdvanceCarryChange, Changes, HARVEST_CLOSED, InputRestChange, MonthlyWithholdingChange,
    NewInputReceipt, PERIOD_CLOSED, PRODUCER_GRAIN_CHANGED, PURCHASE_REQUEST_HAS_EXPENSE,
    RecalculatedTax, RepeatingLinesGuard, SALARY_MONTH_CHANGED, SalaryMonthGuard, SettingsChange,
    Stored, TITLE_HAS_CARD_HISTORY, TITLE_HAS_OFFSET_HISTORY, UnitOfWork, UnsettledTitles,
    closed_period_of, launches_salary, period_closed_conflict,
};
use crate::application::usecases::employee_payment::salary_settled::{
    settled_event, settled_payables,
};
use crate::application::usecases::period_lock::refusal_of;
use crate::application::usecases::withholding::SECOND_GUIDE_ACTIVE;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::board_price::BoardPrice;
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::commission_reversal::{BrokerDebitProposal, CommissionReversal};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::entities::employee_payment::EmployeePayment;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::freight::Freight;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::monthly_withholding::{
    MonthlyWithholding, adjusted_due_date, receiving_guide,
};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::producer_withholding::ProducerWithholding;
use crate::enterprise::entities::purchase::{Purchase, PurchaseNote};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::service_contract::WAIVER_WINDOW_DAYS;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::entities::withholding_tax::WithholdingTax;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodCheck, PeriodTouch};
use crate::enterprise::value_objects::producer_grain::ProducerGrain;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

type StoredAccount = (String, i64, NaiveDate, Option<DateTime<Utc>>, i64);

pub struct PgUnitOfWork {
    pool: PgPool,
    second_guide: bool,
}

impl PgUnitOfWork {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            second_guide: SECOND_GUIDE_ACTIVE,
        }
    }

    /// As the release that opens another guide in a month whose guide has a payment.
    #[cfg(test)]
    pub fn opening_next_guides(mut self) -> Self {
        self.second_guide = true;
        self
    }
}

fn expect_one(affected: u64, table: &str) -> Result<(), RepositoryError> {
    if affected == 1 {
        Ok(())
    } else {
        Err(conflict(table))
    }
}

async fn touch_contract(
    conn: &mut PgConnection,
    contract: &Contract,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE finance.contracts SET version = version + 1
         WHERE id = $1 AND company_id = $2 AND version = $3",
    )
    .bind(contract.id())
    .bind(contract.company_id())
    .bind(contract.version())
    .execute(&mut *conn)
    .await?;
    expect_one(updated.rows_affected(), "contracts")
}

async fn write_category(
    conn: &mut PgConnection,
    change: &Stored<Category>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(category) => {
            sqlx::query(
                "INSERT INTO finance.categories
                   (id, company_id, name, kind, system_key, created_at, deleted_at, is_payroll)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(category.id())
            .bind(category.company_id())
            .bind(category.name())
            .bind(category.kind().as_str())
            .bind(category.system_key().map(|key| key.as_str()))
            .bind(category.created_at())
            .bind(category.deleted_at())
            .bind(category.is_payroll())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(category) => {
            let stored: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
                "SELECT deleted_at FROM finance.categories
                 WHERE id = $1 AND company_id = $2 FOR UPDATE",
            )
            .bind(category.id())
            .bind(category.company_id())
            .fetch_optional(&mut *conn)
            .await?;
            let Some(stored) = stored else {
                return Err(conflict("categories"));
            };
            if stored.is_none() && category.is_removed() {
                let in_use: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM finance.titles WHERE category_id = $1 AND deleted_at IS NULL)
                     OR EXISTS (
                       SELECT 1 FROM finance.transactions WHERE category_id = $1 AND deleted_at IS NULL)",
                )
                .bind(category.id())
                .fetch_one(&mut *conn)
                .await?;
                if in_use {
                    return Err(conflict("titles"));
                }
            }
            sqlx::query(
                "UPDATE finance.categories
                 SET name = $3, deleted_at = $4, system_key = $5, is_payroll = $6
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(category.id())
            .bind(category.company_id())
            .bind(category.name())
            .bind(category.deleted_at())
            .bind(category.system_key().map(|key| key.as_str()))
            .bind(category.is_payroll())
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

async fn require_live_category(
    conn: &mut PgConnection,
    company_id: Uuid,
    category_id: Uuid,
) -> Result<(), RepositoryError> {
    let stored: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
        "SELECT deleted_at FROM finance.categories WHERE id = $1 AND company_id = $2 FOR SHARE",
    )
    .bind(category_id)
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    match stored {
        Some(None) => Ok(()),
        _ => Err(conflict("categories")),
    }
}

async fn write_bank(conn: &mut PgConnection, account: &Account) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.bank_accounts WHERE account_id = $1")
        .bind(account.id())
        .execute(&mut *conn)
        .await?;
    if let Some(bank) = account.bank() {
        sqlx::query(
            "INSERT INTO finance.bank_accounts (account_id, bank_code, branch, number)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(account.id())
        .bind(bank.bank_code())
        .bind(bank.branch())
        .bind(bank.number())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn write_account(
    conn: &mut PgConnection,
    change: &Stored<Account>,
    closed_months_confirmed: bool,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(account) => {
            sqlx::query(
                "INSERT INTO finance.accounts
                   (id, company_id, name, kind, opening_balance, opening_on, version, created_at,
                    deleted_at, restored_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(account.id())
            .bind(account.company_id())
            .bind(account.name())
            .bind(account.kind().as_str())
            .bind(account.opening_balance())
            .bind(account.opening_on())
            .bind(account.version())
            .bind(account.created_at())
            .bind(account.deleted_at())
            .bind(account.restored_at())
            .execute(&mut *conn)
            .await?;
            write_bank(conn, account).await
        }
        Stored::Changed(account) => {
            let stored: Option<StoredAccount> = sqlx::query_as(
                "SELECT kind, opening_balance, opening_on, deleted_at, version
                     FROM finance.accounts WHERE id = $1 AND company_id = $2 FOR UPDATE",
            )
            .bind(account.id())
            .bind(account.company_id())
            .fetch_optional(&mut *conn)
            .await?;
            let Some((kind, opening_balance, opening_on, deleted_at, version)) = stored else {
                return Err(conflict("accounts"));
            };
            if version != account.version() {
                return Err(conflict("accounts"));
            }
            if account.is_removed() || kind != account.kind().as_str() {
                check_account_without_card(conn, account.company_id(), account.id()).await?;
            }
            if opening_balance != account.opening_balance() || opening_on != account.opening_on() {
                let closed: Option<NaiveDate> = sqlx::query_scalar(
                    "SELECT max(month) FROM finance.account_period_closes
                     WHERE account_id = $1 AND company_id = $2 AND reopened_at IS NULL",
                )
                .bind(account.id())
                .bind(account.company_id())
                .fetch_one(&mut *conn)
                .await?;
                if let Some(month) = closed {
                    return Err(period_closed_conflict(ClosedPeriod::Account {
                        account_id: account.id(),
                        month,
                    }));
                }
            }
            if deleted_at.is_none() && account.is_removed() && !closed_months_confirmed {
                let closed: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM finance.account_period_closes
                     WHERE account_id = $1 AND company_id = $2 AND reopened_at IS NULL)",
                )
                .bind(account.id())
                .bind(account.company_id())
                .fetch_one(&mut *conn)
                .await?;
                if closed {
                    return Err(conflict("accounts"));
                }
            }
            if kind != account.kind().as_str() {
                let has_transactions: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM finance.transactions WHERE account_id = $1)",
                )
                .bind(account.id())
                .fetch_one(&mut *conn)
                .await?;
                if has_transactions {
                    return Err(conflict("transactions"));
                }
            }
            if opening_on != account.opening_on() {
                let earlier: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM finance.transactions
                       WHERE account_id = $1 AND deleted_at IS NULL AND occurred_on < $2)",
                )
                .bind(account.id())
                .bind(account.opening_on())
                .fetch_one(&mut *conn)
                .await?;
                if earlier {
                    return Err(conflict("transactions"));
                }
            }
            if deleted_at.is_none() && account.is_removed() {
                let movement: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN amount ELSE -amount END),
                                     0)::bigint
                     FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
                )
                .bind(account.id())
                .fetch_one(&mut *conn)
                .await?;
                if account.opening_balance() + movement != 0 {
                    return Err(conflict("transactions"));
                }
            }
            sqlx::query(
                "UPDATE finance.accounts
                 SET name = $3, kind = $4, opening_balance = $5, opening_on = $6, deleted_at = $7,
                     restored_at = $8, version = version + 1
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(account.id())
            .bind(account.company_id())
            .bind(account.name())
            .bind(account.kind().as_str())
            .bind(account.opening_balance())
            .bind(account.opening_on())
            .bind(account.deleted_at())
            .bind(account.restored_at())
            .execute(&mut *conn)
            .await?;
            write_bank(conn, account).await
        }
    }
}

async fn purge_account(conn: &mut PgConnection, account: &Account) -> Result<(), RepositoryError> {
    let deleted = sqlx::query("DELETE FROM finance.accounts WHERE id = $1 AND company_id = $2")
        .bind(account.id())
        .bind(account.company_id())
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    expect_one(deleted.rows_affected(), "accounts")
}

async fn write_transaction(
    conn: &mut PgConnection,
    change: &Stored<Transaction>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(transaction) => {
            let account: Option<(Option<DateTime<Utc>>, NaiveDate)> = sqlx::query_as(
                "SELECT deleted_at, opening_on FROM finance.accounts
                 WHERE id = $1 AND company_id = $2 FOR SHARE",
            )
            .bind(transaction.account_id())
            .bind(transaction.company_id())
            .fetch_optional(&mut *conn)
            .await?;
            match account {
                Some((None, opening_on)) if transaction.occurred_on() >= opening_on => {}
                _ => return Err(conflict("accounts")),
            }
            if let Some(category_id) = transaction.origin().category_id() {
                require_live_category(conn, transaction.company_id(), category_id).await?;
            }
            sqlx::query(
                "INSERT INTO finance.transactions
                   (id, company_id, account_id, direction, amount, occurred_on, description,
                    origin, origin_id, category_id, created_at, deleted_at, planting_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
            )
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
            .bind(transaction.planting_id())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(transaction) => {
            if transaction.deleted_at().is_none() {
                lock_corrected_accounts(conn, transaction).await?;
            } else {
                lock_undone_account(conn, transaction).await?;
            }
            update_transaction(conn, transaction).await?;
        }
    }
    Ok(())
}

/// The only statement that changes a transaction; it refuses one changed since it was read.
async fn update_transaction(
    conn: &mut PgConnection,
    transaction: &Transaction,
) -> Result<(), RepositoryError> {
    let updated = sqlx::query(
        "UPDATE finance.transactions
         SET account_id = $3, amount = $4, occurred_on = $5, description = $6,
             category_id = $7, planting_id = $8, deleted_at = $9, reversal_reason = $11,
             version = version + 1
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND version = $10",
    )
    .bind(transaction.id())
    .bind(transaction.company_id())
    .bind(transaction.account_id())
    .bind(transaction.amount())
    .bind(transaction.occurred_on())
    .bind(transaction.description())
    .bind(transaction.origin().category_id())
    .bind(transaction.planting_id())
    .bind(transaction.deleted_at())
    .bind(transaction.version())
    .bind(transaction.reversal_reason())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    expect_one(updated.rows_affected(), "transactions")
}

type TouchedRow = (Uuid, Uuid, Uuid, NaiveDate);

/// ADR 0045 R9.4, bounded: the key of a company's whole month horizon. A write that depends on
/// every later month of the company (a new account, an opening change) holds it shared; a month
/// close (S2-A1) must hold it exclusive, after its month keys, while it inserts its row.
pub fn company_key(company_id: Uuid) -> String {
    format!("period:{company_id}:company")
}

async fn share_company_keys(
    conn: &mut PgConnection,
    companies: &[Uuid],
) -> Result<(), RepositoryError> {
    if companies.is_empty() {
        return Ok(());
    }
    let keys: Vec<String> = companies.iter().map(|id| company_key(*id)).collect();
    let previous: String = sqlx::query_scalar("SELECT current_setting('lock_timeout')")
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("SELECT set_config('lock_timeout', '5s', true)")
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "SELECT pg_advisory_xact_lock_shared(hashtextextended(key, 0))
         FROM unnest($1::text[]) AS key ORDER BY key",
    )
    .bind(&keys)
    .execute(&mut *conn)
    .await?;
    sqlx::query("SELECT set_config('lock_timeout', $1, true)")
        .bind(previous)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn lock_periods(conn: &mut PgConnection, changes: &Changes) -> Result<(), RepositoryError> {
    let mut touches: Vec<PeriodTouch> = changes.periods.clone();
    let changed: Vec<Uuid> = changes
        .transactions
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(transaction) => Some(transaction.id()),
            Stored::New(_) => None,
        })
        .collect();
    if !changed.is_empty() {
        let mut companies: Vec<Uuid> = changes
            .transactions
            .iter()
            .map(|change| change.entity().company_id())
            .collect();
        companies.sort();
        companies.dedup();
        let saved: Vec<TouchedRow> = sqlx::query_as(
            "SELECT id, company_id, account_id, occurred_on FROM finance.transactions
             WHERE id = ANY($1) AND company_id = ANY($2)",
        )
        .bind(&changed)
        .bind(&companies)
        .fetch_all(&mut *conn)
        .await?;
        touches.extend(
            saved
                .into_iter()
                .map(|(id, company_id, account_id, occurred_on)| {
                    changes.credit.transaction_touch(
                        id,
                        PeriodTouch::account(company_id, account_id, occurred_on),
                    )
                }),
        );
    }
    touches.extend(changes.transactions.iter().map(|change| {
        let transaction = change.entity();
        changes.credit.transaction_touch(
            transaction.id(),
            PeriodTouch::account(
                transaction.company_id(),
                transaction.account_id(),
                transaction.occurred_on(),
            ),
        )
    }));
    if touches.is_empty() {
        return Ok(());
    }
    let keys: Vec<(Uuid, NaiveDate)> = touches
        .iter()
        .filter(|touch| touch.is_month_key())
        .map(PeriodTouch::key)
        .collect();
    share_periods(conn, &keys).await?;
    let mut horizons: Vec<Uuid> = touches
        .iter()
        .filter(|touch| touch.from_month)
        .map(|touch| touch.company_id)
        .collect();
    horizons.sort();
    horizons.dedup();
    share_company_keys(conn, &horizons).await?;
    let guarded: Vec<&PeriodTouch> = touches
        .iter()
        .filter(|touch| touch.account_id.is_some() && touch.check != PeriodCheck::KeyOnly)
        .collect();
    if !guarded.is_empty() {
        let closed: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT n.account_id, n.month
             FROM UNNEST($1::uuid[], $2::uuid[], $3::date[], $4::bool[])
               AS n (company_id, account_id, month, by_bill)
             WHERE EXISTS (
               SELECT 1 FROM finance.account_period_closes c
               WHERE c.company_id = n.company_id AND c.account_id = n.account_id
                 AND c.month >= n.month AND c.reopened_at IS NULL
                 AND (NOT n.by_bill OR c.compared_source = 'bill'))
             ORDER BY n.month, n.account_id
             LIMIT 1",
        )
        .bind(
            guarded
                .iter()
                .map(|touch| touch.company_id)
                .collect::<Vec<_>>(),
        )
        .bind(
            guarded
                .iter()
                .filter_map(|touch| touch.account_id)
                .collect::<Vec<_>>(),
        )
        .bind(guarded.iter().map(|touch| touch.month).collect::<Vec<_>>())
        .bind(
            guarded
                .iter()
                .map(|touch| touch.billed_account().is_some())
                .collect::<Vec<_>>(),
        )
        .fetch_optional(&mut *conn)
        .await?;
        if let Some((account_id, month)) = closed {
            return Err(period_closed_conflict(ClosedPeriod::Account {
                account_id,
                month,
            }));
        }
    }
    let months: Vec<&PeriodTouch> = touches
        .iter()
        .filter(|touch| touch.is_month_key())
        .collect();
    if !months.is_empty() {
        let closed: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT min(c.month)
             FROM UNNEST($1::uuid[], $2::date[], $3::uuid[]) AS n (company_id, month, account_id)
             JOIN finance.month_closes c
               ON c.company_id = n.company_id AND c.month = n.month AND c.reopened_at IS NULL
             WHERE n.account_id IS NULL OR EXISTS (
               SELECT 1 FROM finance.accounts a
               WHERE a.id = n.account_id AND a.company_id = n.company_id
                 AND (a.deleted_at IS NOT NULL OR a.restored_at IS NOT NULL))",
        )
        .bind(
            months
                .iter()
                .map(|touch| touch.company_id)
                .collect::<Vec<_>>(),
        )
        .bind(months.iter().map(|touch| touch.month).collect::<Vec<_>>())
        .bind(
            months
                .iter()
                .map(|touch| touch.account_id)
                .collect::<Vec<_>>(),
        )
        .fetch_one(&mut *conn)
        .await?;
        if let Some(month) = closed {
            return Err(period_closed_conflict(ClosedPeriod::Month { month }));
        }
    }
    let months: Vec<&PeriodTouch> = touches.iter().filter(|touch| touch.from_month).collect();
    if months.is_empty() {
        return Ok(());
    }
    let closed: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT max(c.month)
         FROM UNNEST($1::uuid[], $2::date[]) AS n (company_id, month)
         JOIN finance.month_closes c
           ON c.company_id = n.company_id AND c.month >= n.month AND c.reopened_at IS NULL",
    )
    .bind(
        months
            .iter()
            .map(|touch| touch.company_id)
            .collect::<Vec<_>>(),
    )
    .bind(months.iter().map(|touch| touch.month).collect::<Vec<_>>())
    .fetch_one(&mut *conn)
    .await?;
    match closed {
        Some(month) => Err(period_closed_conflict(ClosedPeriod::Month { month })),
        None => Ok(()),
    }
}

/// ADR 0045 R9.7: a refused period, from the unit of work's probe or from a trigger's `SC001`,
/// leaves `commit` as `RepositoryError::PeriodClosed`, so every writer answers 422.
pub(crate) async fn answered(
    pool: &PgPool,
    companies: &[Uuid],
    error: RepositoryError,
) -> RepositoryError {
    let error = contention_is_conflict(error);
    if !matches!(error, RepositoryError::Conflict(_)) {
        return error;
    }
    let Some(closed) = closed_period_of(&error) else {
        return error;
    };
    let account = match closed {
        ClosedPeriod::Account { account_id, .. } => sqlx::query_as::<_, (String, bool)>(
            "SELECT a.name, EXISTS (SELECT 1 FROM finance.credit_cards k WHERE k.account_id = a.id)
             FROM finance.accounts a WHERE a.id = $1 AND a.company_id = ANY($2)",
        )
        .bind(account_id)
        .bind(companies)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten(),
        ClosedPeriod::Month { .. } => None,
    };
    let (name, has_bills) = account.unzip();
    refusal_of(closed, name.as_deref(), has_bills.unwrap_or_default())
}

async fn lock_changed_transactions(
    conn: &mut PgConnection,
    changes: &[Stored<Transaction>],
) -> Result<(), RepositoryError> {
    let mut ids: Vec<Uuid> = changes
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(transaction) => Some(transaction.id()),
            Stored::New(_) => None,
        })
        .collect();
    if ids.len() < 2 {
        return Ok(());
    }
    ids.sort();
    sqlx::query("SELECT id FROM finance.transactions WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(&ids)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn invalidate_matches(
    conn: &mut PgConnection,
    changes: &[Stored<Transaction>],
) -> Result<(), RepositoryError> {
    let changed: Vec<&Transaction> = changes
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(transaction) => Some(transaction),
            Stored::New(_) => None,
        })
        .collect();
    let Some(first) = changed.first() else {
        return Ok(());
    };
    let company_id = first.company_id();
    let moved: Vec<Uuid> = sqlx::query_scalar(
        "SELECT t.id
         FROM finance.transactions t
         JOIN UNNEST($2::uuid[], $3::uuid[], $4::int8[], $5::date[], $6::bool[], $7::text[])
           AS n (id, account_id, amount, occurred_on, removed, direction) ON n.id = t.id
         WHERE t.company_id = $1 AND t.deleted_at IS NULL
           AND (t.account_id <> n.account_id OR t.amount <> n.amount
                OR t.occurred_on <> n.occurred_on OR t.direction <> n.direction OR n.removed)
         ORDER BY t.id
         FOR UPDATE OF t",
    )
    .bind(company_id)
    .bind(changed.iter().map(|t| t.id()).collect::<Vec<_>>())
    .bind(changed.iter().map(|t| t.account_id()).collect::<Vec<_>>())
    .bind(changed.iter().map(|t| t.amount()).collect::<Vec<_>>())
    .bind(changed.iter().map(|t| t.occurred_on()).collect::<Vec<_>>())
    .bind(
        changed
            .iter()
            .map(|t| t.deleted_at().is_some())
            .collect::<Vec<_>>(),
    )
    .bind(
        changed
            .iter()
            .map(|t| t.direction().as_str())
            .collect::<Vec<_>>(),
    )
    .fetch_all(&mut *conn)
    .await?;
    if moved.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "WITH dropped AS (
           DELETE FROM finance.statement_matches m
           WHERE m.company_id = $1
             AND m.id IN (SELECT mt.match_id FROM finance.statement_match_transactions mt
                          WHERE mt.company_id = $1 AND mt.transaction_id = ANY($2))
         )
         DELETE FROM finance.statement_auto_exclusions
         WHERE company_id = $1 AND transaction_id = ANY($2)",
    )
    .bind(company_id)
    .bind(&moved)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Undoing a transaction takes its account live: a removal that committed first refuses it.
async fn lock_undone_account(
    conn: &mut PgConnection,
    transaction: &Transaction,
) -> Result<(), RepositoryError> {
    let live: Option<bool> = sqlx::query_scalar(
        "SELECT deleted_at IS NULL FROM finance.accounts
         WHERE id = $1 AND company_id = $2 FOR SHARE",
    )
    .bind(transaction.account_id())
    .bind(transaction.company_id())
    .fetch_optional(&mut *conn)
    .await?;
    match live {
        Some(true) => Ok(()),
        _ => Err(conflict("accounts")),
    }
}

type LockedAccount = (Uuid, Option<DateTime<Utc>>, NaiveDate);

async fn lock_corrected_accounts(
    conn: &mut PgConnection,
    transaction: &Transaction,
) -> Result<(), RepositoryError> {
    let saved: Option<(Uuid, NaiveDate, Option<Uuid>, i64)> = sqlx::query_as(
        "SELECT account_id, occurred_on, category_id, amount FROM finance.transactions
         WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL AND version = $3 FOR UPDATE",
    )
    .bind(transaction.id())
    .bind(transaction.company_id())
    .bind(transaction.version())
    .fetch_optional(&mut *conn)
    .await?;
    let Some((saved_account, saved_on, saved_category, saved_amount)) = saved else {
        return Err(conflict("transactions"));
    };
    let mut ids = vec![saved_account, transaction.account_id()];
    ids.sort();
    ids.dedup();
    let locked: Vec<LockedAccount> = sqlx::query_as(
        "SELECT id, deleted_at, opening_on FROM finance.accounts
         WHERE id = ANY($1) AND company_id = $2 ORDER BY id FOR SHARE",
    )
    .bind(&ids)
    .bind(transaction.company_id())
    .fetch_all(&mut *conn)
    .await?;
    let Some((_, deleted_at, opening_on)) = locked
        .iter()
        .find(|(id, _, _)| *id == transaction.account_id())
    else {
        return Err(conflict("accounts"));
    };
    let saved_removed = locked
        .iter()
        .any(|(id, deleted_at, _)| *id == saved_account && deleted_at.is_some());
    if saved_removed
        && (saved_account != transaction.account_id() || saved_amount != transaction.amount())
    {
        return Err(conflict("accounts"));
    }
    let moved = saved_account != transaction.account_id() || saved_on != transaction.occurred_on();
    if saved_account != transaction.account_id() && deleted_at.is_some() {
        return Err(conflict("accounts"));
    }
    if moved && transaction.occurred_on() < *opening_on {
        return Err(conflict("accounts"));
    }
    if let Some(category_id) = transaction.origin().category_id()
        && Some(category_id) != saved_category
    {
        require_live_category(conn, transaction.company_id(), category_id).await?;
    }
    Ok(())
}

async fn insert_installments(
    conn: &mut PgConnection,
    title: &Title,
) -> Result<(), RepositoryError> {
    let installments = title.installments();
    let numbers: Vec<i16> = installments
        .iter()
        .map(|installment| installment.number())
        .collect();
    let due: Vec<NaiveDate> = installments
        .iter()
        .map(|installment| installment.due_on())
        .collect();
    let amounts: Vec<i64> = installments
        .iter()
        .map(|installment| installment.amount())
        .collect();
    let settled: Vec<i64> = installments
        .iter()
        .map(|installment| installment.settled())
        .collect();
    sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT $1, $6, number, due_on, amount, settled
         FROM unnest($2::smallint[], $3::date[], $4::bigint[], $5::bigint[])
           AS installment (number, due_on, amount, settled)",
    )
    .bind(title.id())
    .bind(&numbers)
    .bind(&due)
    .bind(&amounts)
    .bind(&settled)
    .bind(title.company_id())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// ADR 0048 D4.1. A system actor records nothing: a subscriber acts for whoever caused its
/// event, so its title is of unknown author, which the offset rule treats as the stricter case.
fn title_author(action: Option<&ActionPerformed>) -> (Option<&'static str>, Option<Uuid>) {
    let Some(action) = action else {
        return (None, None);
    };
    match action.actor {
        CallerKind::User(id) if action.assistant_connection_id.is_some() => {
            (Some("assistant"), Some(id))
        }
        CallerKind::User(id) => (Some("user"), Some(id)),
        CallerKind::Integration(_) => (Some("integration"), None),
        CallerKind::Anonymous | CallerKind::System => (None, None),
    }
}

pub(super) async fn write_title(
    conn: &mut PgConnection,
    change: &Stored<Title>,
    action: Option<&ActionPerformed>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(title) => {
            require_live_category(conn, title.company_id(), title.category_id()).await?;
            sqlx::query(
                "INSERT INTO finance.titles
                   (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                    version, created_at, deleted_at, planting_id, fiscal_invoice_id,
                    purchase_request_id, origin_seq, created_by_kind, created_by, machine_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18)",
            )
            .bind(title.id())
            .bind(title.company_id())
            .bind(title.kind().as_str())
            .bind(title.partner_id())
            .bind(title.description())
            .bind(title.category_id())
            .bind(title.origin().kind().as_str())
            .bind(title.origin().id())
            .bind(title.version())
            .bind(title.created_at())
            .bind(title.deleted_at())
            .bind(title.planting_id())
            .bind(title.fiscal_invoice_id())
            .bind(title.purchase_request_id())
            .bind(title.origin_seq())
            .bind(title_author(action).0)
            .bind(title_author(action).1)
            .bind(title.machine_id())
            .execute(&mut *conn)
            .await?;
            insert_installments(conn, title).await
        }
        Stored::Changed(title) => {
            if !title.is_removed() {
                let stored: Option<Uuid> = sqlx::query_scalar(
                    "SELECT category_id FROM finance.titles WHERE id = $1 AND company_id = $2",
                )
                .bind(title.id())
                .bind(title.company_id())
                .fetch_optional(&mut *conn)
                .await?;
                if stored.is_some_and(|stored| stored != title.category_id()) {
                    require_live_category(conn, title.company_id(), title.category_id()).await?;
                    super::document_repository::keep_documents_restricted(
                        conn,
                        title.company_id(),
                        title.id(),
                        title.category_id(),
                    )
                    .await?;
                }
            }
            let updated = sqlx::query(
                "UPDATE finance.titles
                 SET description = $4, category_id = $5, partner_id = $6, deleted_at = $7,
                     planting_id = $8, reversed_by_offset_id = $9, machine_id = $10,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(title.id())
            .bind(title.company_id())
            .bind(title.version())
            .bind(title.description())
            .bind(title.category_id())
            .bind(title.partner_id())
            .bind(title.deleted_at())
            .bind(title.planting_id())
            .bind(title.reversed_by_offset_id())
            .bind(title.machine_id())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            expect_one(updated.rows_affected(), "titles")?;
            sqlx::query("DELETE FROM finance.installments WHERE title_id = $1")
                .bind(title.id())
                .execute(&mut *conn)
                .await?;
            insert_installments(conn, title).await
        }
    }
}

fn reversal_ids(changes: &Changes) -> Vec<Uuid> {
    changes
        .offsets
        .iter()
        .filter_map(|change| match change {
            Stored::New(offset) if offset.is_reversal() => Some(offset.id()),
            _ => None,
        })
        .collect()
}

async fn lock_titles(
    conn: &mut PgConnection,
    changes: &Changes,
    reversals: &[Uuid],
) -> Result<(), RepositoryError> {
    let mut keys: Vec<(Uuid, Uuid)> = changes
        .unsettled_titles
        .iter()
        .flat_map(|guard| guard.title_ids.iter().map(|id| (*id, guard.company_id)))
        .collect();
    if !reversals.is_empty() {
        keys.extend(changes.titles.iter().filter_map(|change| match change {
            Stored::Changed(title) => Some((title.id(), title.company_id())),
            Stored::New(_) => None,
        }));
    }
    if keys.is_empty() {
        return Ok(());
    }
    keys.sort();
    keys.dedup();
    let (ids, companies): (Vec<Uuid>, Vec<Uuid>) = keys.into_iter().unzip();
    sqlx::query(
        "SELECT t.id FROM finance.titles t
         JOIN unnest($1::uuid[], $2::uuid[]) AS k(id, company_id)
           ON k.id = t.id AND k.company_id = t.company_id
         ORDER BY t.id
         FOR UPDATE OF t",
    )
    .bind(&ids)
    .bind(&companies)
    .fetch_all(&mut *conn)
    .await?;
    Ok(())
}

async fn check_titles_cover_settlements(
    conn: &mut PgConnection,
    titles: &[Stored<Title>],
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = titles
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(title) => Some(title.id()),
            Stored::New(_) => None,
        })
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let short: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.titles t
           JOIN finance.settlements s ON s.title_id = t.id AND s.deleted_at IS NULL
           LEFT JOIN finance.installments i
             ON i.title_id = t.id AND i.number = s.installment_number
           WHERE t.id = ANY($1)
           GROUP BY t.id, s.installment_number
           HAVING bool_or(t.deleted_at IS NOT NULL)
               OR SUM(s.amount) > COALESCE(MAX(i.amount), 0))",
    )
    .bind(&ids)
    .fetch_one(&mut *conn)
    .await?;
    if short {
        return Err(conflict("titles"));
    }
    Ok(())
}

async fn check_unsettled_titles(
    conn: &mut PgConnection,
    guard: &UnsettledTitles,
) -> Result<(), RepositoryError> {
    if guard.title_ids.is_empty() {
        return Ok(());
    }
    let mut ids = guard.title_ids.clone();
    ids.sort();
    ids.dedup();
    let settled: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.settlements s
           LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
           WHERE s.company_id = $1 AND s.title_id = ANY($2) AND s.deleted_at IS NULL
             AND o.purpose IS DISTINCT FROM 'reversal')",
    )
    .bind(guard.company_id)
    .bind(&ids)
    .fetch_one(&mut *conn)
    .await?;
    if settled {
        return Err(conflict("titles"));
    }
    Ok(())
}

async fn purge_title(
    conn: &mut PgConnection,
    title: &Title,
    audited_links: &[Uuid],
    audited_marks: &[Uuid],
) -> Result<(), RepositoryError> {
    super::document_repository::delete_title_links(
        conn,
        title.company_id(),
        title.id(),
        audited_links,
    )
    .await?;
    super::shareholder_repository::purge_title_marks(conn, title, audited_marks).await?;
    purge_reimbursements(conn, title).await?;
    if super::settlement_repository::has_offset_history(conn, title.company_id(), title.id())
        .await?
    {
        return Err(RepositoryError::Conflict(
            TITLE_HAS_OFFSET_HISTORY.to_string(),
        ));
    }
    let payroll_on_a_card: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.payroll_titles p
           JOIN finance.settlements s ON s.title_id = p.title_id AND s.company_id = p.company_id
           JOIN finance.transactions x ON x.origin = 'settlement' AND x.origin_id = s.id
           JOIN finance.card_entries e ON e.transaction_id = x.id
           WHERE p.company_id = $1 AND p.title_id = $2)",
    )
    .bind(title.company_id())
    .bind(title.id())
    .fetch_one(&mut *conn)
    .await?;
    if payroll_on_a_card {
        return Err(RepositoryError::Conflict(
            TITLE_HAS_CARD_HISTORY.to_string(),
        ));
    }
    // installments_title_company_fkey (composite, NO ACTION) can fire before the legacy CASCADE
    // trigger: delete the installments explicitly, never rely on the RI trigger order. A title
    // with a live settlement is refused below and the whole unit of work rolls back.
    sqlx::query("DELETE FROM finance.installments WHERE title_id = $1 AND company_id = $2")
        .bind(title.id())
        .bind(title.company_id())
        .execute(&mut *conn)
        .await?;
    let deleted = sqlx::query(
        "DELETE FROM finance.titles t
         WHERE t.id = $1 AND t.company_id = $2
           AND NOT EXISTS (
             SELECT 1 FROM finance.settlements s WHERE s.title_id = t.id AND s.deleted_at IS NULL)",
    )
    .bind(title.id())
    .bind(title.company_id())
    .execute(&mut *conn)
    .await?;
    expect_one(deleted.rows_affected(), "titles")
}

async fn write_settlement(
    conn: &mut PgConnection,
    change: &Stored<Settlement>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(settlement) => {
            sqlx::query(
                "INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, account_id, amount, interest,
                    discount, settled_on, created_at, deleted_at, kind, offset_id,
                    intercompany_payment_id, adjustment_reason)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
            )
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
            .bind(settlement.kind().as_str())
            .bind(settlement.offset_id())
            .bind(settlement.intercompany_payment_id())
            .bind(settlement.adjustment_reason())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(settlement) => {
            let updated = sqlx::query(
                "UPDATE finance.settlements
                 SET deleted_at = $3, account_id = $4, amount = $5, interest = $6, discount = $7,
                     settled_on = $8, reversal_reason = $9, adjustment_reason = $10,
                     no_money_moved = $11
                 WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
            )
            .bind(settlement.id())
            .bind(settlement.company_id())
            .bind(settlement.deleted_at())
            .bind(settlement.account_id())
            .bind(settlement.amount())
            .bind(settlement.interest())
            .bind(settlement.discount())
            .bind(settlement.settled_on())
            .bind(settlement.reversal_reason())
            .bind(settlement.adjustment_reason())
            .bind(settlement.no_money_moved())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            expect_one(updated.rows_affected(), "settlements")?;
        }
    }
    Ok(())
}

async fn write_offset(
    conn: &mut PgConnection,
    change: &Stored<Offset>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(offset) => {
            sqlx::query(
                "INSERT INTO finance.offsets
                   (id, company_id, contract_id, sale_id, amount, settled_on, created_at,
                    deleted_at, allocation_id, purpose, reason, created_by,
                    intercompany_settlement_id, reason_code, purchase_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                         (SELECT a.id FROM finance.sale_allocations a
                          WHERE a.sale_id = $4 AND a.contract_id = $3 AND a.company_id = $2
                            AND a.ended_at IS NULL),
                         $9, $10, $11, $12, $13, $14)",
            )
            .bind(offset.id())
            .bind(offset.company_id())
            .bind(offset.contract_id())
            .bind(offset.sale_id())
            .bind(offset.amount())
            .bind(offset.settled_on())
            .bind(offset.created_at())
            .bind(offset.deleted_at())
            .bind(offset.purpose().as_str())
            .bind(offset.reason())
            .bind(offset.created_by())
            .bind(offset.intercompany_settlement_id())
            .bind(offset.reason_code().map(|code| code.as_str()))
            .bind(offset.purchase_id())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(offset) => {
            let updated = sqlx::query(
                "UPDATE finance.offsets
                 SET deleted_at = $3, reversed_by = $4, reversal_reason = $5
                 WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
            )
            .bind(offset.id())
            .bind(offset.company_id())
            .bind(offset.deleted_at())
            .bind(offset.reversed_by())
            .bind(offset.reversal_reason())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "offsets")?;
        }
    }
    Ok(())
}

async fn write_barter(conn: &mut PgConnection, contract: &Contract) -> Result<(), RepositoryError> {
    let ids = contract.barter_purchase_ids();
    sqlx::query(
        "DELETE FROM finance.barter_purchases
         WHERE contract_id = $1 AND company_id = $2 AND input_purchase_id <> ALL($3)",
    )
    .bind(contract.id())
    .bind(contract.company_id())
    .bind(ids)
    .execute(&mut *conn)
    .await?;
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO finance.barter_purchases (input_purchase_id, company_id, contract_id, created_at)
         SELECT id, $2, $3, now() FROM unnest($1::uuid[]) AS id
         ON CONFLICT (input_purchase_id) DO NOTHING",
    )
    .bind(ids)
    .bind(contract.company_id())
    .bind(contract.id())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    let linked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.barter_purchases
         WHERE contract_id = $1 AND input_purchase_id = ANY($2)",
    )
    .bind(contract.id())
    .bind(ids)
    .fetch_one(&mut *conn)
    .await?;
    if usize::try_from(linked).ok() != Some(ids.len()) {
        return Err(conflict("barter_purchases_pkey"));
    }
    Ok(())
}

async fn insert_board_price(
    conn: &mut PgConnection,
    entry: &BoardPrice,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.board_prices
           (id, company_id, product_id, effective_at, price_per_sack, created_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(entry.id())
    .bind(entry.company_id())
    .bind(entry.product_id())
    .bind(entry.effective_at())
    .bind(entry.price_per_sack())
    .bind(entry.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn delete_board_price(
    conn: &mut PgConnection,
    entry: &BoardPrice,
) -> Result<(), RepositoryError> {
    let deleted = sqlx::query("DELETE FROM finance.board_prices WHERE id = $1 AND company_id = $2")
        .bind(entry.id())
        .bind(entry.company_id())
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    expect_one(deleted.rows_affected(), "board_prices")
}

async fn write_settings(
    conn: &mut PgConnection,
    change: &SettingsChange,
) -> Result<(), RepositoryError> {
    let (before, after) = (&change.before, &change.after);
    sqlx::query(
        "INSERT INTO finance.settings
           (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack,
            buyer_payment_business_days, producer_payment_business_days,
            shortfall_charge_term_business_days, shareholder_withdrawals_fee_free)
         VALUES ($1, $2, $3, $6, $7, $10, $12)
         ON CONFLICT (company_id) DO UPDATE
         SET withdrawal_markup_per_sack = CASE WHEN $4
               THEN EXCLUDED.withdrawal_markup_per_sack
               ELSE finance.settings.withdrawal_markup_per_sack END,
             drying_cleaning_fee_per_sack = CASE WHEN $5
               THEN EXCLUDED.drying_cleaning_fee_per_sack
               ELSE finance.settings.drying_cleaning_fee_per_sack END,
             buyer_payment_business_days = CASE WHEN $8
               THEN EXCLUDED.buyer_payment_business_days
               ELSE finance.settings.buyer_payment_business_days END,
             producer_payment_business_days = CASE WHEN $9
               THEN EXCLUDED.producer_payment_business_days
               ELSE finance.settings.producer_payment_business_days END,
             shortfall_charge_term_business_days = CASE WHEN $11
               THEN EXCLUDED.shortfall_charge_term_business_days
               ELSE finance.settings.shortfall_charge_term_business_days END,
             shareholder_withdrawals_fee_free = CASE WHEN $13
               THEN EXCLUDED.shareholder_withdrawals_fee_free
               ELSE finance.settings.shareholder_withdrawals_fee_free END",
    )
    .bind(after.company_id())
    .bind(after.withdrawal_markup_per_sack())
    .bind(after.drying_cleaning_fee_per_sack())
    .bind(before.withdrawal_markup_per_sack() != after.withdrawal_markup_per_sack())
    .bind(before.drying_cleaning_fee_per_sack() != after.drying_cleaning_fee_per_sack())
    .bind(after.buyer_payment_business_days())
    .bind(after.producer_payment_business_days())
    .bind(before.buyer_payment_business_days() != after.buyer_payment_business_days())
    .bind(before.producer_payment_business_days() != after.producer_payment_business_days())
    .bind(after.shortfall_charge_term_business_days())
    .bind(
        before.shortfall_charge_term_business_days() != after.shortfall_charge_term_business_days(),
    )
    .bind(after.shareholder_withdrawals_fee_free())
    .bind(before.shareholder_withdrawals_fee_free() != after.shareholder_withdrawals_fee_free())
    .execute(&mut *conn)
    .await?;
    if before.shareholder_ids() != after.shareholder_ids() {
        sqlx::query("DELETE FROM finance.settings_shareholders WHERE company_id = $1")
            .bind(after.company_id())
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            "INSERT INTO finance.settings_shareholders (company_id, partner_id)
             SELECT $1, UNNEST($2::uuid[])",
        )
        .bind(after.company_id())
        .bind(after.shareholder_ids())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn write_contract(
    conn: &mut PgConnection,
    change: &Stored<Contract>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(contract) => {
            sqlx::query(
                "INSERT INTO finance.contracts
                   (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                    price_per_sack, premium, payment_modality, payment_term_days, payment_due_on,
                    delivery_from, delivery_until, notes, closed_at, version, created_at, deleted_at,
                    number, agreed_value)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18, $19, $20, $21, $22)",
            )
            .bind(contract.id())
            .bind(contract.company_id())
            .bind(contract.kind().as_str())
            .bind(contract.partner_id())
            .bind(contract.product_id())
            .bind(contract.harvest_id())
            .bind(contract.quantity())
            .bind(contract.pricing().as_str())
            .bind(contract.pricing().price_per_sack())
            .bind(contract.premium())
            .bind(contract.payment().modality().as_str())
            .bind(contract.payment().term_days())
            .bind(contract.payment().due_on())
            .bind(contract.delivery_from())
            .bind(contract.delivery_until())
            .bind(contract.notes())
            .bind(contract.closed_at())
            .bind(contract.version())
            .bind(contract.created_at())
            .bind(contract.deleted_at())
            .bind(contract.number().map(ContractNumber::as_str))
            .bind(contract.agreed_value())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(contract) => {
            let shortfall = contract.shortfall();
            let updated = sqlx::query(
                "UPDATE finance.contracts
                 SET harvest_id = $4, quantity = $5, pricing = $6, price_per_sack = $7,
                     premium = $8, payment_modality = $9, payment_term_days = $10,
                     payment_due_on = $11, delivery_from = $12, delivery_until = $13, notes = $14,
                     closed_at = $15, deleted_at = $16, number = $17, agreed_value = $18,
                     shortfall_owed_by = $19, shortfall_quantity = $20,
                     shortfall_contract_price = $21, shortfall_board_price = $22,
                     shortfall_suggested_amount = $23, shortfall_amount = $24,
                     removed_by = CASE WHEN $16::timestamptz IS NOT NULL THEN removed_by END,
                     removal_reason =
                       CASE WHEN $16::timestamptz IS NOT NULL THEN removal_reason END,
                     removal_seen_at =
                       CASE WHEN $16::timestamptz IS NOT NULL THEN removal_seen_at END,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3
                   AND (closed_at IS NULL OR $15::timestamptz IS NOT NULL)",
            )
            .bind(contract.id())
            .bind(contract.company_id())
            .bind(contract.version())
            .bind(contract.harvest_id())
            .bind(contract.quantity())
            .bind(contract.pricing().as_str())
            .bind(contract.pricing().price_per_sack())
            .bind(contract.premium())
            .bind(contract.payment().modality().as_str())
            .bind(contract.payment().term_days())
            .bind(contract.payment().due_on())
            .bind(contract.delivery_from())
            .bind(contract.delivery_until())
            .bind(contract.notes())
            .bind(contract.closed_at())
            .bind(contract.deleted_at())
            .bind(contract.number().map(ContractNumber::as_str))
            .bind(contract.agreed_value())
            .bind(shortfall.map(|charged| charged.owed_by.as_str()))
            .bind(shortfall.map(|charged| charged.quantity))
            .bind(shortfall.and_then(|charged| charged.contract_price))
            .bind(shortfall.and_then(|charged| charged.board_price))
            .bind(shortfall.and_then(|charged| charged.suggested_amount))
            .bind(shortfall.map(|charged| charged.amount))
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "contracts")?;
        }
    }
    write_barter(conn, change.entity()).await?;
    write_buyers(conn, change.entity()).await
}

async fn write_buyers(conn: &mut PgConnection, contract: &Contract) -> Result<(), RepositoryError> {
    let ids = contract.additional_buyer_ids();
    sqlx::query(
        "WITH gone AS (
           DELETE FROM finance.contract_buyers
           WHERE contract_id = $1 AND company_id = $2 AND partner_id <> ALL($3)
           RETURNING partner_id
         )
         UPDATE finance.contracts c
         SET former_partner_ids = c.former_partner_ids || g.partner_ids
         FROM (SELECT array_agg(partner_id) AS partner_ids FROM gone) g
         WHERE c.id = $1 AND c.company_id = $2 AND g.partner_ids IS NOT NULL",
    )
    .bind(contract.id())
    .bind(contract.company_id())
    .bind(ids)
    .execute(&mut *conn)
    .await?;
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
         SELECT $1, id, $3, now() FROM unnest($2::uuid[]) AS id
         ON CONFLICT (contract_id, partner_id) DO NOTHING",
    )
    .bind(contract.id())
    .bind(ids)
    .bind(contract.company_id())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn claim_suggested_number(
    conn: &mut PgConnection,
    contract: &Contract,
) -> Result<(), RepositoryError> {
    let year = contract.registered_year();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "finance.contract_number:{}:{}:{year}",
            contract.company_id(),
            contract.kind().as_str()
        ))
        .execute(&mut *conn)
        .await?;
    let highest = highest_sequence(conn, contract.company_id(), contract.kind(), year).await?;
    if contract.number() != Some(&ContractNumber::following(highest, year)) {
        return Err(conflict("contracts_number_sequence"));
    }
    Ok(())
}

async fn insert_fixation(
    conn: &mut PgConnection,
    fixation: &Fixation,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.fixations
           (id, company_id, contract_id, quantity, price_per_sack, fixed_on, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(fixation.id())
    .bind(fixation.company_id())
    .bind(fixation.contract_id())
    .bind(fixation.quantity())
    .bind(fixation.price_per_sack())
    .bind(fixation.fixed_on())
    .bind(fixation.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn delete_fixation(
    conn: &mut PgConnection,
    fixation: &Fixation,
) -> Result<(), RepositoryError> {
    let deleted = sqlx::query(
        "DELETE FROM finance.fixations f
         WHERE f.id = $1 AND f.company_id = $2
           AND NOT EXISTS (
             SELECT 1 FROM finance.sale_items i JOIN finance.sales s ON s.id = i.sale_id
             WHERE i.fixation_id = f.id AND s.status <> 'canceled'
               AND (s.status <> 'reverted' OR EXISTS (
                 SELECT 1 FROM finance.sale_allocations a
                 WHERE a.id = i.allocation_id AND a.ended_at IS NULL AND a.quantity < s.quantity)))",
    )
    .bind(fixation.id())
    .bind(fixation.company_id())
    .execute(&mut *conn)
    .await?;
    expect_one(deleted.rows_affected(), "fixations")
}

async fn write_link(
    conn: &mut PgConnection,
    change: &Stored<ContractLink>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(link) => {
            sqlx::query(
                "INSERT INTO finance.contract_links
                   (id, company_id, sale_contract_id, purchase_contract_id, quantity, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(link.id())
            .bind(link.company_id())
            .bind(link.sale_contract_id())
            .bind(link.purchase_contract_id())
            .bind(link.quantity())
            .bind(link.created_at())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(link) => {
            let updated = sqlx::query(
                "UPDATE finance.contract_links SET quantity = $3 WHERE id = $1 AND company_id = $2",
            )
            .bind(link.id())
            .bind(link.company_id())
            .bind(link.quantity())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "contract_links")?;
        }
    }
    Ok(())
}

async fn delete_link(conn: &mut PgConnection, link: &ContractLink) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.contract_links WHERE id = $1 AND company_id = $2")
        .bind(link.id())
        .bind(link.company_id())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn write_purchase_parts(
    conn: &mut PgConnection,
    purchase: &Purchase,
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.purchase_lousa_references WHERE purchase_id = $1")
        .bind(purchase.id())
        .execute(&mut *conn)
        .await?;
    if let Some(lousa) = purchase.lousa_reference() {
        sqlx::query(
            "INSERT INTO finance.purchase_lousa_references
               (purchase_id, board_price_id, board_price)
             VALUES ($1, $2, $3)",
        )
        .bind(purchase.id())
        .bind(lousa.board_price_id)
        .bind(lousa.board_price)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    sqlx::query("DELETE FROM finance.purchase_over_contracts WHERE purchase_id = $1")
        .bind(purchase.id())
        .execute(&mut *conn)
        .await?;
    if let Some(over) = purchase.over_contract() {
        sqlx::query(
            "INSERT INTO finance.purchase_over_contracts
               (purchase_id, contract_price_per_sack, quantity, price_per_sack, value)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(purchase.id())
        .bind(over.contract_price_per_sack)
        .bind(over.quantity)
        .bind(over.price_per_sack)
        .bind(over.value)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    sqlx::query("DELETE FROM finance.purchase_spot_prices WHERE purchase_id = $1")
        .bind(purchase.id())
        .execute(&mut *conn)
        .await?;
    if let Some(spot) = purchase.spot_price() {
        sqlx::query(
            "INSERT INTO finance.purchase_spot_prices
               (purchase_id, board_price_id, board_price, premium)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(purchase.id())
        .bind(spot.board_price_id())
        .bind(spot.board_price())
        .bind(spot.premium())
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    let item = purchase.item();
    sqlx::query(
        "INSERT INTO finance.purchase_items
           (purchase_id, line, quantity, price_per_sack, board_price_id, value)
         VALUES ($1, 1, $2, $3, $4, $5)
         ON CONFLICT (purchase_id, line) DO UPDATE
         SET quantity = EXCLUDED.quantity, price_per_sack = EXCLUDED.price_per_sack,
             board_price_id = EXCLUDED.board_price_id, value = EXCLUDED.value",
    )
    .bind(purchase.id())
    .bind(item.quantity())
    .bind(item.price_per_sack())
    .bind(item.board_price_id())
    .bind(item.value())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    write_purchase_withholdings(conn, purchase).await
}

async fn write_purchase_withholdings(
    conn: &mut PgConnection,
    purchase: &Purchase,
) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.purchase_withholdings WHERE purchase_id = $1")
        .bind(purchase.id())
        .execute(&mut *conn)
        .await?;
    write_kept_parts(conn, purchase).await?;
    let withholdings = purchase.withholdings();
    if withholdings.is_empty() {
        return Ok(());
    }
    let tax_ids: Vec<Uuid> = withholdings.iter().map(|item| item.tax_id()).collect();
    let live: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.withholding_taxes
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL
         ORDER BY id
         FOR SHARE",
    )
    .bind(purchase.company_id())
    .bind(&tax_ids)
    .fetch_all(&mut *conn)
    .await?;
    if live.len() != tax_ids.len() {
        return Err(conflict("withholding_taxes"));
    }
    let names: Vec<&str> = withholdings.iter().map(|item| item.name()).collect();
    let rates: Vec<i32> = withholdings
        .iter()
        .map(|item| item.rate().hundredths())
        .collect();
    let amounts: Vec<Option<i64>> = withholdings.iter().map(|item| item.amount()).collect();
    let statuses: Vec<&str> = withholdings
        .iter()
        .map(|item| item.status().as_str())
        .collect();
    let guides: Vec<Option<Uuid>> = withholdings
        .iter()
        .map(|item| item.guide_title_id())
        .collect();
    sqlx::query(
        "INSERT INTO finance.purchase_withholdings
           (purchase_id, tax_id, name, rate, amount, status, guide_title_id)
         SELECT $1, tax_id, name, rate, amount, status, guide_title_id
         FROM unnest($2::uuid[], $3::text[], $4::integer[], $5::bigint[], $6::text[], $7::uuid[])
           AS withholding (tax_id, name, rate, amount, status, guide_title_id)",
    )
    .bind(purchase.id())
    .bind(&tax_ids)
    .bind(&names)
    .bind(&rates)
    .bind(&amounts)
    .bind(&statuses)
    .bind(&guides)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

/// The parts the purchase no longer has are erased and the smaller ones written: only
/// `apply_months` adds to one. They never pass the amount they are in.
async fn write_kept_parts(
    conn: &mut PgConnection,
    purchase: &Purchase,
) -> Result<(), RepositoryError> {
    let mut tax_ids = Vec::new();
    let mut guides = Vec::new();
    let mut amounts = Vec::new();
    for withholding in purchase.withholdings() {
        let mut own = withholding.amount().unwrap_or_default();
        for part in withholding.parts() {
            own -= part.amount;
            tax_ids.push(withholding.tax_id());
            guides.push(part.guide_title_id);
            amounts.push(part.amount);
        }
        if own < 0 {
            return Err(conflict("purchase_withholdings"));
        }
    }
    sqlx::query(
        "DELETE FROM finance.purchase_withholding_parts h
         WHERE h.purchase_id = $1
           AND (h.tax_id, h.guide_title_id) NOT IN (SELECT * FROM unnest($2::uuid[], $3::uuid[]))",
    )
    .bind(purchase.id())
    .bind(&tax_ids)
    .bind(&guides)
    .execute(&mut *conn)
    .await?;
    if tax_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE finance.purchase_withholding_parts h SET amount = k.amount
         FROM unnest($2::uuid[], $3::uuid[], $4::bigint[]) AS k (tax_id, guide_title_id, amount)
         WHERE h.purchase_id = $1 AND h.tax_id = k.tax_id
           AND h.guide_title_id = k.guide_title_id AND h.amount <> k.amount",
    )
    .bind(purchase.id())
    .bind(&tax_ids)
    .bind(&guides)
    .bind(&amounts)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn write_withholding_tax(
    conn: &mut PgConnection,
    change: &Stored<WithholdingTax>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(tax) => {
            sqlx::query(
                "INSERT INTO finance.withholding_taxes
                   (id, company_id, name, rate, withheld_by_default, active, payee_id, due_day,
                    created_at, deleted_at, due_day_adjustment)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(tax.id())
            .bind(tax.company_id())
            .bind(tax.name())
            .bind(tax.rate().hundredths())
            .bind(tax.withheld_by_default())
            .bind(tax.is_active())
            .bind(tax.payee_id())
            .bind(tax.due_day())
            .bind(tax.created_at())
            .bind(tax.deleted_at())
            .bind(tax.due_day_adjustment().as_str())
            .execute(&mut *conn)
            .await?;
        }
        Stored::Changed(tax) => {
            if tax.is_removed() {
                let locked: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM finance.withholding_taxes
                     WHERE id = $1 AND company_id = $2
                     FOR UPDATE",
                )
                .bind(tax.id())
                .bind(tax.company_id())
                .fetch_optional(&mut *conn)
                .await?;
                let in_use: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM finance.purchase_withholdings WHERE tax_id = $1)",
                )
                .bind(tax.id())
                .fetch_one(&mut *conn)
                .await?;
                if locked.is_none() || in_use {
                    return Err(conflict("purchase_withholdings"));
                }
            }
            let updated = sqlx::query(
                "UPDATE finance.withholding_taxes
                 SET name = $3, rate = $4, withheld_by_default = $5, active = $6, payee_id = $7,
                     due_day = $8, deleted_at = $9, due_day_adjustment = $10
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(tax.id())
            .bind(tax.company_id())
            .bind(tax.name())
            .bind(tax.rate().hundredths())
            .bind(tax.withheld_by_default())
            .bind(tax.is_active())
            .bind(tax.payee_id())
            .bind(tax.due_day())
            .bind(tax.deleted_at())
            .bind(tax.due_day_adjustment().as_str())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "withholding_taxes")?;
            if tax.is_removed() {
                sqlx::query("DELETE FROM finance.producer_withholdings WHERE tax_id = $1")
                    .bind(tax.id())
                    .execute(&mut *conn)
                    .await?;
            }
        }
    }
    Ok(())
}

async fn write_producer_withholdings(
    conn: &mut PgConnection,
    set: &[ProducerWithholding],
    cleared: &[ProducerWithholding],
) -> Result<(), RepositoryError> {
    for setting in cleared {
        sqlx::query(
            "DELETE FROM finance.producer_withholdings
             WHERE company_id = $1 AND producer_id = $2 AND tax_id = $3",
        )
        .bind(setting.company_id())
        .bind(setting.producer_id())
        .bind(setting.tax_id())
        .execute(&mut *conn)
        .await?;
    }
    for setting in set {
        sqlx::query(
            "INSERT INTO finance.producer_withholdings (company_id, producer_id, tax_id, withheld)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (company_id, producer_id, tax_id) DO UPDATE SET withheld = EXCLUDED.withheld",
        )
        .bind(setting.company_id())
        .bind(setting.producer_id())
        .bind(setting.tax_id())
        .bind(setting.withheld())
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    Ok(())
}

pub(super) async fn referenced_installments(
    conn: &mut PgConnection,
    title_id: Uuid,
) -> Result<Vec<i16>, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT installment_number FROM finance.settlements WHERE title_id = $1
         ORDER BY installment_number",
    )
    .bind(title_id)
    .fetch_all(&mut *conn)
    .await?)
}

/// What the month withheld on this `guide`, `Reverted` amounts included, and the purchases with an
/// amount, or a part of one, on another. An amount that names no guide is on the month's `first`.
/// Without a `guide`, all the month withheld.
pub(super) async fn withheld_on(
    conn: &mut PgConnection,
    company_id: Uuid,
    tax_id: Uuid,
    month: NaiveDate,
    first: Option<Uuid>,
    guide: Option<Uuid>,
) -> Result<(i64, Vec<Uuid>), RepositoryError> {
    Ok(sqlx::query_as(concat!(
        "SELECT COALESCE(SUM(piece.amount) FILTER (WHERE $5::uuid IS NULL OR own.guide = $5), 0)
                  ::bigint,
                COALESCE(array_agg(w.purchase_id) FILTER (WHERE own.guide <> $5), '{}')
         FROM finance.purchase_withholdings w
         JOIN finance.purchases p ON p.id = w.purchase_id",
        withheld_pieces!(),
        " CROSS JOIN LATERAL (SELECT COALESCE(piece.guide_title_id, $4::uuid) AS guide) own
         WHERE p.company_id = $1 AND w.tax_id = $2 AND w.amount IS NOT NULL
           AND w.status IN ('withheld', 'reverted')
           AND COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date) = $3"
    ))
    .bind(company_id)
    .bind(tax_id)
    .bind(month)
    .bind(first)
    .bind(guide)
    .fetch_one(&mut *conn)
    .await?)
}

/// The purchases of these changes that already had an amount on a guide of the month, and only have a
/// larger one, with the guide they name and by how much.
async fn grown_amounts(
    conn: &mut PgConnection,
    tax_id: Uuid,
    changes: &[&MonthlyWithholdingChange],
) -> Result<Vec<(Uuid, Option<Uuid>, i64)>, RepositoryError> {
    let (purchase_ids, deltas): (Vec<Uuid>, Vec<i64>) = changes
        .iter()
        .filter(|change| change.delta > 0)
        .map(|change| (change.purchase_id, change.delta))
        .unzip();
    Ok(sqlx::query_as(
        "SELECT w.purchase_id, w.guide_title_id, k.delta
         FROM finance.purchase_withholdings w
         JOIN unnest($2::uuid[], $3::bigint[]) AS k (purchase_id, delta)
           ON k.purchase_id = w.purchase_id
         WHERE w.tax_id = $1 AND w.amount > k.delta",
    )
    .bind(tax_id)
    .bind(&purchase_ids)
    .bind(&deltas)
    .fetch_all(&mut *conn)
    .await?)
}

/// Puts on `guide` only what these amounts grew.
async fn add_parts(
    conn: &mut PgConnection,
    purchase_ids: &[Uuid],
    amounts: &[i64],
    tax_id: Uuid,
    guide: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.purchase_withholding_parts AS h
           (purchase_id, tax_id, guide_title_id, amount)
         SELECT purchase_id, $3, $4, amount
         FROM unnest($1::uuid[], $2::bigint[]) AS k (purchase_id, amount)
         ON CONFLICT (purchase_id, tax_id, guide_title_id)
         DO UPDATE SET amount = h.amount + EXCLUDED.amount",
    )
    .bind(purchase_ids)
    .bind(amounts)
    .bind(tax_id)
    .bind(guide)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

/// Takes back into the row a part that is on the row's own guide: with the month's first one removed,
/// an amount that names none is on the next.
async fn merge_own_parts(
    conn: &mut PgConnection,
    purchase_ids: &[Uuid],
    tax_id: Uuid,
    first: Option<Uuid>,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "DELETE FROM finance.purchase_withholding_parts h
         USING finance.purchase_withholdings w
         WHERE h.purchase_id = ANY($1) AND h.tax_id = $2
           AND w.purchase_id = h.purchase_id AND w.tax_id = h.tax_id
           AND h.guide_title_id = COALESCE(w.guide_title_id, $3)",
    )
    .bind(purchase_ids)
    .bind(tax_id)
    .bind(first)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Names the guide the amounts that enter a month are on, whole. The month's first one is not named.
async fn name_guide(
    conn: &mut PgConnection,
    purchase_ids: &[Uuid],
    tax_id: Uuid,
    guide: Option<Uuid>,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE finance.purchase_withholdings SET guide_title_id = $3
         WHERE purchase_id = ANY($1) AND tax_id = $2 AND guide_title_id IS DISTINCT FROM $3",
    )
    .bind(purchase_ids)
    .bind(tax_id)
    .bind(guide)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    sqlx::query(
        "DELETE FROM finance.purchase_withholding_parts
         WHERE purchase_id = ANY($1) AND tax_id = $2",
    )
    .bind(purchase_ids)
    .bind(tax_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// ADR 0028 Delta 4 §2, option (a) (user, F-7): under the month-row lock, each guide in force is
/// set to `max(W, S)` plus what reversals took from it: `W` is what is on it, read after this
/// transaction's own purchase writes, and `S` what was paid. A shrink the last installment can't
/// take, or of a guide with anything paid (user, 2026-12-28), is a conflict, so the write is read
/// again, unless `forced` (the owner's forced move), which takes it off the installments' open
/// parts (`force_shrink`). What leaves with a [`GuideExit`] is a reversal, only of a guide with
/// nothing paid, whose amount stays, written before the rest: one it empties receives nothing more.
/// What enters the month goes to its [`receiving_guide`]. With none in force, or only ones with a
/// payment while `second_guide`, the next guide opens: with none in force, for all the month
/// withheld; else, only for what enters. An amount already on a guide that grows stays on it; when
/// that guide no longer grows, or was removed, only the difference goes to the one that receives, as
/// a part (FIN-P7).
pub(super) async fn apply_months(
    conn: &mut PgConnection,
    changes: &[MonthlyWithholdingChange],
    forced: bool,
    second_guide: bool,
) -> Result<(), RepositoryError> {
    let Some(first) = changes.first() else {
        return Ok(());
    };
    let company_id = first.month.company_id();
    let mut keys: Vec<(Uuid, NaiveDate)> = changes
        .iter()
        .map(|change| (change.month.tax_id(), change.month.month()))
        .collect();
    keys.sort();
    keys.dedup();
    let mut locked_tax_ids: Vec<Uuid> = keys.iter().map(|(tax_id, _)| *tax_id).collect();
    locked_tax_ids.dedup();
    let settings: Vec<(Uuid, Uuid, i16, String)> = sqlx::query_as(
        "SELECT id, payee_id, due_day, due_day_adjustment FROM finance.withholding_taxes
         WHERE company_id = $1 AND id = ANY($2)
         ORDER BY id
         FOR SHARE",
    )
    .bind(company_id)
    .bind(&locked_tax_ids)
    .fetch_all(&mut *conn)
    .await?;
    for (tax_id, month) in &keys {
        let Some(change) = changes
            .iter()
            .find(|change| (change.month.tax_id(), change.month.month()) == (*tax_id, *month))
        else {
            continue;
        };
        let (_, payee_id, ..) = settings
            .iter()
            .find(|(id, ..)| id == tax_id)
            .ok_or_else(|| conflict("withholding_taxes"))?;
        let due_on = setting_due_on(&settings, *tax_id, *month)?;
        sqlx::query(
            "INSERT INTO finance.monthly_withholdings
               (id, company_id, tax_id, month, payee_id, due_on)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (company_id, tax_id, month) DO NOTHING",
        )
        .bind(change.month.id())
        .bind(company_id)
        .bind(tax_id)
        .bind(month)
        .bind(payee_id)
        .bind(due_on)
        .execute(&mut *conn)
        .await
        .map_err(write_error)?;
    }
    let tax_ids: Vec<Uuid> = keys.iter().map(|(tax_id, _)| *tax_id).collect();
    let months: Vec<NaiveDate> = keys.iter().map(|(_, month)| *month).collect();
    let locked: Vec<MonthlyWithholding> = sqlx::query_as::<_, MonthRow>(
        "SELECT m.id, m.company_id, m.tax_id, m.month, m.payee_id, m.due_on
         FROM finance.monthly_withholdings m
         JOIN unnest($2::uuid[], $3::date[]) AS k (tax_id, month)
           ON k.tax_id = m.tax_id AND k.month = m.month
         WHERE m.company_id = $1
         ORDER BY m.id
         FOR UPDATE OF m",
    )
    .bind(company_id)
    .bind(&tax_ids)
    .bind(&months)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(MonthRow::into_month)
    .collect();
    let month_ids: Vec<Uuid> = locked.iter().map(MonthlyWithholding::id).collect();
    sqlx::query(
        "SELECT id FROM finance.titles
         WHERE company_id = $1 AND origin = 'monthly_withholding' AND origin_id = ANY($2)
           AND deleted_at IS NULL
         ORDER BY id FOR UPDATE",
    )
    .bind(company_id)
    .bind(&month_ids)
    .execute(&mut *conn)
    .await?;
    for month in locked {
        let of_month: Vec<&MonthlyWithholdingChange> = changes
            .iter()
            .filter(|change| {
                (change.month.tax_id(), change.month.month()) == (month.tax_id(), month.month())
            })
            .collect();
        let mut guides = month_guides(conn, company_id, month.id()).await?;
        let mut left: BTreeSet<Uuid> = BTreeSet::new();
        for exit in of_month.iter().filter_map(|change| change.exit.as_ref()) {
            let guide = guides
                .iter_mut()
                .find(|guide| guide.title.id() == exit.guide_id && guide.paid() == 0)
                .ok_or_else(|| conflict("titles"))?;
            let taken = guide
                .title
                .leave_guide(&exit.offset)
                .map_err(|_| conflict("titles"))?;
            write_offset(conn, &Stored::New(exit.offset.clone())).await?;
            for settlement in taken {
                write_settlement(conn, &Stored::New(settlement)).await?;
            }
            guide.reversed += exit.offset.amount();
            left.insert(exit.guide_id);
        }
        for guide in &guides {
            if guide.title.is_reversed() && left.contains(&guide.title.id()) {
                write_title(conn, &Stored::Changed(guide.title.clone()), None).await?;
            }
        }
        let first = guides.first().map(|guide| guide.title.id());
        let grown = grown_amounts(conn, month.tax_id(), &of_month).await?;
        let (apart, differences): (Vec<Uuid>, Vec<i64>) = grown
            .iter()
            .filter(|(_, on, _)| {
                on.or(first).is_some_and(|own| {
                    !guides.iter().any(|guide| {
                        guide.title.id() == own
                            && !guide.title.is_reversed()
                            && !guide.is_followed(second_guide)
                    })
                })
            })
            .map(|(purchase_id, _, delta)| (*purchase_id, *delta))
            .unzip();
        let (entering, amounts): (Vec<Uuid>, Vec<i64>) = of_month
            .iter()
            .filter(|change| {
                change.delta > 0 && !grown.iter().any(|(id, ..)| *id == change.purchase_id)
            })
            .map(|change| (change.purchase_id, change.delta))
            .unzip();
        let in_force = receiving_guide(&guides);
        let receiving = in_force
            .filter(|guide| !guide.is_followed(second_guide))
            .map(|guide| guide.title.id());
        let opening: i64 = if receiving.is_some() {
            0
        } else if in_force.is_some() {
            amounts.iter().chain(&differences).sum()
        } else {
            withheld_on(conn, company_id, month.tax_id(), month.month(), first, None)
                .await?
                .0
        };
        let receiving = if opening > 0 {
            let payable = of_month
                .iter()
                .find_map(|change| change.payable.as_ref())
                .ok_or_else(|| conflict("titles"))?;
            let due_on = setting_due_on(&settings, month.tax_id(), month.month())?;
            if month.due_on() != due_on {
                sqlx::query(
                    "UPDATE finance.monthly_withholdings SET due_on = $3
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(month.id())
                .bind(company_id)
                .bind(due_on)
                .execute(&mut *conn)
                .await
                .map_err(write_error)?;
            }
            let mut description = payable.description.clone();
            if !guides.is_empty() {
                description.push_str(&format!(" (guia {})", guides.len() + 1));
            }
            let mut title = Title::new(TitleDraft {
                company_id,
                kind: TitleKind::Payable,
                partner_id: Some(month.payee_id()),
                description: &description,
                category_id: payable.category_id,
                origin: TitleOrigin::MonthlyWithholding(month.id()),
                installments: vec![InstallmentDraft {
                    due_on,
                    amount: opening,
                }],
            })
            .map_err(|_| conflict("titles"))?;
            title
                .number_after(guides.last().map_or(0, |guide| guide.title.origin_seq()))
                .map_err(|_| conflict("titles"))?;
            let opened = title.id();
            write_title(conn, &Stored::New(title), None).await?;
            Some(opened)
        } else {
            receiving
        };
        let named = receiving.filter(|guide| first.is_some_and(|first| first != *guide));
        name_guide(conn, &entering, month.tax_id(), named).await?;
        if !apart.is_empty() {
            let guide = receiving.ok_or_else(|| conflict("titles"))?;
            add_parts(conn, &apart, &differences, month.tax_id(), guide).await?;
        }
        if !grown.is_empty() {
            let ids: Vec<Uuid> = grown.iter().map(|(id, ..)| *id).collect();
            merge_own_parts(conn, &ids, month.tax_id(), first).await?;
        }
        let leaving = of_month.iter().map(|change| change.delta).sum::<i64>() < 0;
        for guide in guides {
            if guide.title.is_reversed() {
                continue;
            }
            let guide_id = guide.title.id();
            let (withheld, _) = withheld_on(
                conn,
                company_id,
                month.tax_id(),
                month.month(),
                first,
                Some(guide_id),
            )
            .await?;
            let delta = guide.delta_to(withheld);
            if delta == 0 && !left.contains(&guide_id) {
                continue;
            }
            if delta < 0 && leaving && !forced && guide.paid() > 0 {
                return Err(conflict("titles"));
            }
            let mut title = guide.title;
            if title.can_adjust(delta) {
                title.adjust(delta).map_err(|_| conflict("titles"))?;
            } else if forced {
                let referenced = referenced_installments(conn, title.id()).await?;
                title
                    .force_shrink(-delta, &referenced)
                    .map_err(|_| conflict("titles"))?;
            } else {
                return Err(conflict("titles"));
            }
            write_title(conn, &Stored::Changed(title), None).await?;
        }
    }
    Ok(())
}

fn setting_due_on(
    settings: &[(Uuid, Uuid, i16, String)],
    tax_id: Uuid,
    month: NaiveDate,
) -> Result<NaiveDate, RepositoryError> {
    let (_, _, due_day, adjustment) = settings
        .iter()
        .find(|(id, ..)| *id == tax_id)
        .ok_or_else(|| conflict("withholding_taxes"))?;
    Ok(adjusted_due_date(
        month,
        *due_day,
        adjustment.parse().map_err(corrupt)?,
    ))
}

async fn check_recalculated_months(
    conn: &mut PgConnection,
    recalculated: &RecalculatedTax,
) -> Result<(), RepositoryError> {
    let locked: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.withholding_taxes
         WHERE id = $1 AND company_id = $2
         FOR UPDATE",
    )
    .bind(recalculated.tax_id)
    .bind(recalculated.company_id)
    .fetch_optional(&mut *conn)
    .await?;
    if locked.is_none() {
        return Err(conflict("withholding_taxes"));
    }
    let unseen: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.monthly_withholdings
           WHERE company_id = $1 AND tax_id = $2 AND NOT (id = ANY($3)))",
    )
    .bind(recalculated.company_id)
    .bind(recalculated.tax_id)
    .bind(&recalculated.month_ids)
    .fetch_one(&mut *conn)
    .await?;
    if unseen {
        return Err(conflict("monthly_withholdings"));
    }
    let unseen_payable: bool = sqlx::query_scalar(
        "SELECT EXISTS (
           SELECT 1 FROM finance.titles t
           JOIN finance.monthly_withholdings m
             ON m.id = t.origin_id AND m.company_id = t.company_id
           WHERE t.company_id = $1 AND m.tax_id = $2 AND t.origin = 'monthly_withholding'
             AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
             AND NOT (t.id = ANY($3)))",
    )
    .bind(recalculated.company_id)
    .bind(recalculated.tax_id)
    .bind(&recalculated.title_ids)
    .fetch_one(&mut *conn)
    .await?;
    if unseen_payable {
        return Err(conflict("titles"));
    }
    Ok(())
}

async fn write_month_due_dates(
    conn: &mut PgConnection,
    months: &[MonthlyWithholding],
) -> Result<(), RepositoryError> {
    let Some(first) = months.first() else {
        return Ok(());
    };
    let ids: Vec<Uuid> = months.iter().map(MonthlyWithholding::id).collect();
    let due_dates: Vec<NaiveDate> = months.iter().map(MonthlyWithholding::due_on).collect();
    let updated = sqlx::query(
        "UPDATE finance.monthly_withholdings m
         SET due_on = k.due_on
         FROM unnest($2::uuid[], $3::date[]) AS k (id, due_on)
         WHERE m.id = k.id AND m.company_id = $1",
    )
    .bind(first.company_id())
    .bind(&ids)
    .bind(&due_dates)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    if updated.rows_affected() != months.len() as u64 {
        return Err(conflict("monthly_withholdings"));
    }
    Ok(())
}

/// The note a new purchase was opened from. First releases the note from the purchases that no
/// longer use it and whose rows still hold it: one an older server canceled, and one undone while
/// its bill was being paid.
async fn insert_purchase_note(
    conn: &mut PgConnection,
    purchase: &Purchase,
    note: &PurchaseNote,
) -> Result<(), RepositoryError> {
    sqlx::query(concat!(
        "UPDATE finance.purchase_fiscal_notes n SET released_at = now()
         FROM finance.purchases p
         WHERE p.id = n.purchase_id AND n.company_id = $1 AND n.invoice_id = $2
           AND n.released_at IS NULL AND ",
        lets_its_note_go!("purchase"),
    ))
    .bind(purchase.company_id())
    .bind(note.invoice_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO finance.purchase_fiscal_notes (purchase_id, company_id, invoice_id, number)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(purchase.id())
    .bind(purchase.company_id())
    .bind(note.invoice_id)
    .bind(&note.number)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn write_purchase(
    conn: &mut PgConnection,
    change: &Stored<Purchase>,
) -> Result<(), RepositoryError> {
    let competence = change.entity().competence();
    let pending = competence.pending();
    match change {
        Stored::New(purchase) => {
            sqlx::query(
                "INSERT INTO finance.purchases
                   (id, company_id, producer_id, product_id, quantity, purchased_on, harvest_id,
                    contract_id, status, stock_movement_id, rejection_code, version, created_at,
                    competence, competence_source, competence_pending, competence_pending_reason,
                    competence_warnings, purchased_at, producer_note, withholding_reason)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17, $18, $19, $20, $21)",
            )
            .bind(purchase.id())
            .bind(purchase.company_id())
            .bind(purchase.producer_id())
            .bind(purchase.product_id())
            .bind(purchase.quantity())
            .bind(purchase.purchased_on())
            .bind(purchase.harvest_id())
            .bind(purchase.contract_id())
            .bind(purchase.status().as_str())
            .bind(purchase.stock_movement_id())
            .bind(purchase.rejection_code())
            .bind(purchase.version())
            .bind(purchase.created_at())
            .bind(competence.month())
            .bind(competence.source().as_str())
            .bind(pending.map(|pending| pending.month()))
            .bind(pending.map(|pending| pending.reason().as_str()))
            .bind(super::competence::warnings_json(competence.warnings()))
            .bind(purchase.purchased_at())
            .bind(purchase.producer_note().map(|note| note.as_str()))
            .bind(purchase.withholding_reason())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            if let Some(note) = purchase.fiscal_note() {
                insert_purchase_note(conn, purchase, note).await?;
            }
            write_purchase_parts(conn, purchase).await
        }
        Stored::Changed(purchase) => {
            let updated = sqlx::query(
                "UPDATE finance.purchases
                 SET contract_id = $4, status = $5, stock_movement_id = $6, rejection_code = $7,
                     competence = $8, competence_source = $9, competence_pending = $10,
                     competence_pending_reason = $11, competence_warnings = $12,
                     producer_note = $13, withholding_reason = $14,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(purchase.id())
            .bind(purchase.company_id())
            .bind(purchase.version())
            .bind(purchase.contract_id())
            .bind(purchase.status().as_str())
            .bind(purchase.stock_movement_id())
            .bind(purchase.rejection_code())
            .bind(competence.month())
            .bind(competence.source().as_str())
            .bind(pending.map(|pending| pending.month()))
            .bind(pending.map(|pending| pending.reason().as_str()))
            .bind(super::competence::warnings_json(competence.warnings()))
            .bind(purchase.producer_note().map(|note| note.as_str()))
            .bind(purchase.withholding_reason())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            expect_one(updated.rows_affected(), "purchases")?;
            if purchase.status() == CommercialStatus::Canceled {
                sqlx::query(
                    "UPDATE finance.purchase_fiscal_notes SET released_at = now()
                     WHERE purchase_id = $1 AND released_at IS NULL",
                )
                .bind(purchase.id())
                .execute(&mut *conn)
                .await?;
            }
            write_purchase_parts(conn, purchase).await
        }
    }
}

async fn write_sale_items(conn: &mut PgConnection, sale: &Sale) -> Result<(), RepositoryError> {
    sqlx::query("DELETE FROM finance.sale_items WHERE sale_id = $1")
        .bind(sale.id())
        .execute(&mut *conn)
        .await?;
    let items = sale.items();
    let lines: Vec<i16> = (1..).take(items.len()).collect();
    let quantities: Vec<i64> = items.iter().map(|item| item.quantity()).collect();
    let prices: Vec<Option<i64>> = items.iter().map(|item| item.price_per_sack()).collect();
    let fixations: Vec<Option<Uuid>> = items.iter().map(|item| item.fixation_id()).collect();
    let board_prices: Vec<Option<Uuid>> = items.iter().map(|item| item.board_price_id()).collect();
    let values: Vec<Option<i64>> = items.iter().map(|item| item.value()).collect();
    let allocation_ids: Vec<Option<Uuid>> = items.iter().map(|item| item.allocation_id()).collect();
    sqlx::query(
        "INSERT INTO finance.sale_items
           (sale_id, line, quantity, price_per_sack, fixation_id, board_price_id, value,
            allocation_id)
         SELECT $1, line, quantity, price_per_sack, fixation_id, board_price_id, value,
                allocation_id
         FROM unnest($2::smallint[], $3::bigint[], $4::bigint[], $5::uuid[], $6::uuid[],
                     $7::bigint[], $8::uuid[])
           AS item (line, quantity, price_per_sack, fixation_id, board_price_id, value,
                    allocation_id)",
    )
    .bind(sale.id())
    .bind(&lines)
    .bind(&quantities)
    .bind(&prices)
    .bind(&fixations)
    .bind(&board_prices)
    .bind(&values)
    .bind(&allocation_ids)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn write_sale_allocations(
    conn: &mut PgConnection,
    sale: &Sale,
) -> Result<(), RepositoryError> {
    allocations::write(
        conn,
        &SALE_ALLOCATIONS,
        sale.company_id(),
        sale.id(),
        sale.allocations(),
    )
    .await
}

async fn write_sale(conn: &mut PgConnection, change: &Stored<Sale>) -> Result<(), RepositoryError> {
    match change {
        Stored::New(sale) => {
            sqlx::query(
                "INSERT INTO finance.sales
                   (id, company_id, movement_id, movement_kind, ticket_id, buyer_id, product_id,
                    quantity, sold_on, occurred_at, harvest_id, price_per_sack, contract_id, status,
                    version, created_at, grain_debt_action_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                         $17)",
            )
            .bind(sale.id())
            .bind(sale.company_id())
            .bind(sale.movement_id())
            .bind(sale.movement_kind().as_str())
            .bind(sale.ticket_id())
            .bind(sale.buyer_id())
            .bind(sale.product_id())
            .bind(sale.quantity())
            .bind(sale.sold_on())
            .bind(sale.occurred_at())
            .bind(sale.harvest_id())
            .bind(sale.price_per_sack())
            .bind(sale.contract_id())
            .bind(sale.status().as_str())
            .bind(sale.version())
            .bind(sale.created_at())
            .bind(sale.grain_debt_action_id())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            write_sale_allocations(conn, sale).await?;
            write_sale_items(conn, sale).await
        }
        Stored::Changed(sale) => {
            let updated = sqlx::query(
                "UPDATE finance.sales
                 SET buyer_id = $4, price_per_sack = $5, contract_id = $6, status = $7,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(sale.id())
            .bind(sale.company_id())
            .bind(sale.version())
            .bind(sale.buyer_id())
            .bind(sale.price_per_sack())
            .bind(sale.contract_id())
            .bind(sale.status().as_str())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
            expect_one(updated.rows_affected(), "sales")?;
            write_sale_allocations(conn, sale).await?;
            write_sale_items(conn, sale).await
        }
    }
}

async fn lock_waiver_targets(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    let service = &changes.service;
    let mut clients: Vec<(Uuid, Uuid, Uuid)> = changes
        .withdrawals
        .iter()
        .filter(|change| match change {
            Stored::New(withdrawal) => !withdrawal.waiver().active().is_empty(),
            Stored::Changed(withdrawal) => {
                withdrawal.is_undone() && !withdrawal.waiver().active().is_empty()
            }
        })
        .map(Stored::entity)
        .map(|withdrawal| {
            (
                withdrawal.company_id(),
                withdrawal.producer_id(),
                withdrawal.product_id(),
            )
        })
        .chain(
            service
                .waiver_guards
                .iter()
                .map(|guard| (guard.company_id, guard.partner_id, guard.product_id)),
        )
        .chain(service.shortfall_charges.iter().map(|change| {
            let charge = change.entity();
            (
                charge.company_id(),
                charge.partner_id(),
                charge.product_id(),
            )
        }))
        .collect();
    clients.sort();
    clients.dedup();
    let mut companies: Vec<Uuid> = clients
        .iter()
        .map(|(company_id, _, _)| *company_id)
        .collect();
    companies.dedup();
    for company_id in companies {
        let (partners, products): (Vec<Uuid>, Vec<Uuid>) = clients
            .iter()
            .filter(|(company, _, _)| *company == company_id)
            .map(|(_, partner_id, product_id)| (*partner_id, *product_id))
            .unzip();
        sqlx::query(
            "SELECT id FROM finance.service_contracts
             WHERE company_id = $1 AND deleted_at IS NULL
               AND (partner_id, product_id) IN
                 (SELECT * FROM UNNEST($2::uuid[], $3::uuid[]))
             ORDER BY id
             FOR UPDATE",
        )
        .bind(company_id)
        .bind(&partners)
        .bind(&products)
        .execute(&mut *conn)
        .await?;
    }
    for change in &changes.withdrawals {
        if let Stored::New(withdrawal) = change
            && !withdrawal.waiver().active().is_empty()
        {
            check_waiver_remaining(conn, withdrawal).await?;
        }
    }
    shortfall_charges::check_guards(conn, &service.waiver_guards).await
}

async fn check_waiver_remaining(
    conn: &mut PgConnection,
    withdrawal: &Withdrawal,
) -> Result<(), RepositoryError> {
    let shares = withdrawal.waiver().active();
    let targets: Vec<Uuid> = shares.iter().map(|share| share.target_id()).collect();
    let remaining: Vec<(Uuid, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.id, {WAIVER_REMAINING}
         FROM finance.service_contracts c
         WHERE c.company_id = $1 AND c.id = ANY($2) AND c.partner_id = $3
           AND c.product_id = $4 AND c.deleted_at IS NULL
           AND c.delivery_from <= $5 AND $5 <= c.delivery_until + $6::integer"
    )))
    .bind(withdrawal.company_id())
    .bind(&targets)
    .bind(withdrawal.producer_id())
    .bind(withdrawal.product_id())
    .bind(withdrawal.withdrawn_on())
    .bind(WAIVER_WINDOW_DAYS as i32)
    .fetch_all(&mut *conn)
    .await?;
    let covered = shares.iter().all(|share| {
        remaining
            .iter()
            .any(|(id, left)| *id == share.target_id() && *left >= share.quantity())
    });
    if !covered {
        return Err(RepositoryError::Conflict(
            WAIVER_REMAINING_CHANGED.to_string(),
        ));
    }
    Ok(())
}

async fn write_withdrawal(
    conn: &mut PgConnection,
    change: &Stored<Withdrawal>,
) -> Result<(), RepositoryError> {
    let withdrawal = match change {
        Stored::New(withdrawal) => {
            sqlx::query(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, ticket_id, producer_id, product_id, quantity,
                    withdrawn_on, harvest_id, status, version, created_at,
                    waived_by_service_contract_id, waived_quantity, fee_exemption,
                    covered_quantity)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
                         $16)",
            )
            .bind(withdrawal.id())
            .bind(withdrawal.company_id())
            .bind(withdrawal.movement_id())
            .bind(withdrawal.ticket_id())
            .bind(withdrawal.producer_id())
            .bind(withdrawal.product_id())
            .bind(withdrawal.quantity())
            .bind(withdrawal.withdrawn_on())
            .bind(withdrawal.harvest_id())
            .bind(withdrawal.status().as_str())
            .bind(withdrawal.version())
            .bind(withdrawal.created_at())
            .bind(withdrawal.waived_by_service_contract_id())
            .bind(withdrawal.waived_quantity())
            .bind(
                withdrawal
                    .fee_exemption()
                    .map(|exemption| exemption.as_str()),
            )
            .bind(withdrawal.covered_quantity())
            .execute(&mut *conn)
            .await?;
            allocations::write(
                conn,
                &WITHDRAWAL_WAIVER_ALLOCATIONS,
                withdrawal.company_id(),
                withdrawal.id(),
                withdrawal.waiver(),
            )
            .await?;
            withdrawal
        }
        Stored::Changed(withdrawal) => {
            let updated = sqlx::query(
                "UPDATE finance.withdrawals
                 SET status = $4, partner_contract_id = $5, partner_contract_linked_at = $6,
                     partner_contract_linked_by = $7, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(withdrawal.id())
            .bind(withdrawal.company_id())
            .bind(withdrawal.version())
            .bind(withdrawal.status().as_str())
            .bind(withdrawal.partner_contract_id())
            .bind(withdrawal.partner_contract().map(|link| link.at))
            .bind(withdrawal.partner_contract().map(|link| link.by))
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "withdrawals")?;
            withdrawal
        }
    };
    sqlx::query("DELETE FROM finance.withdrawal_charges WHERE withdrawal_id = $1")
        .bind(withdrawal.id())
        .execute(&mut *conn)
        .await?;
    if let Some(charge) = withdrawal.charge() {
        sqlx::query(
            "INSERT INTO finance.withdrawal_charges (withdrawal_id, fee_per_sack, value)
             VALUES ($1, $2, $3)",
        )
        .bind(withdrawal.id())
        .bind(charge.fee_per_sack())
        .bind(charge.value())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn write_employee_payment(
    conn: &mut PgConnection,
    change: &Stored<EmployeePayment>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(payment) => {
            require_live_category(conn, payment.company_id(), payment.category_id()).await?;
            sqlx::query(
                "INSERT INTO finance.employee_payments
                   (id, company_id, employee_id, kind, reference_month, amount, half_days, due_on,
                    category_id, notes, status, version, created_at, origin, origin_id,
                    gross_amount, deducted_from, deducted_amount, salary_lines)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
                         $16, $17, $18, $19)",
            )
            .bind(payment.id())
            .bind(payment.company_id())
            .bind(payment.employee_id())
            .bind(payment.kind().as_str())
            .bind(payment.reference_month())
            .bind(payment.amount())
            .bind(payment.days().map(|days| days.half_days()))
            .bind(payment.due_on())
            .bind(payment.category_id())
            .bind(payment.notes())
            .bind(payment.status().as_str())
            .bind(payment.version())
            .bind(payment.created_at())
            .bind(payment.origin().kind().as_str())
            .bind(payment.origin().id())
            .bind(payment.gross_amount())
            .bind(payment.deduction().map(|deduction| deduction.salary_id))
            .bind(payment.deduction().map(|deduction| deduction.amount))
            .bind(salary_lines::to_json(payment.lines()))
            .execute(&mut *conn)
            .await?;
            if payment.goes_on() {
                sqlx::query(
                    "INSERT INTO finance.salary_advance_parts
                       (company_id, advance_id, salary_id, amount)
                     VALUES ($1, $2, $2, $3)",
                )
                .bind(payment.company_id())
                .bind(payment.id())
                .bind(payment.amount())
                .execute(&mut *conn)
                .await?;
            }
        }
        Stored::Changed(payment) => {
            let updated = sqlx::query(
                "UPDATE finance.employee_payments
                 SET status = $4, amount = $5, gross_amount = $6, deducted_from = $7,
                     deducted_amount = $8, salary_lines = $9, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(payment.id())
            .bind(payment.company_id())
            .bind(payment.version())
            .bind(payment.status().as_str())
            .bind(payment.amount())
            .bind(payment.gross_amount())
            .bind(payment.deduction().map(|deduction| deduction.salary_id))
            .bind(payment.deduction().map(|deduction| deduction.amount))
            .bind(salary_lines::to_json(payment.lines()))
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "employee_payments")?;
        }
    }
    Ok(())
}

/// Replaces what each of these salaries takes from advances of other months.
async fn write_advance_parts(
    conn: &mut PgConnection,
    carry: &AdvanceCarryChange,
) -> Result<(), RepositoryError> {
    let salaries: Vec<Uuid> = carry
        .parts
        .iter()
        .map(|(salary_id, _)| *salary_id)
        .collect();
    sqlx::query(
        "DELETE FROM finance.salary_advance_parts
         WHERE company_id = $1 AND salary_id = ANY($2) AND salary_id <> advance_id",
    )
    .bind(carry.company_id)
    .bind(&salaries)
    .execute(&mut *conn)
    .await?;
    let mut advances = Vec::new();
    let mut takers = Vec::new();
    let mut amounts = Vec::new();
    for (salary_id, parts) in &carry.parts {
        for (advance_id, amount) in parts {
            advances.push(*advance_id);
            takers.push(*salary_id);
            amounts.push(*amount);
        }
    }
    sqlx::query(
        "INSERT INTO finance.salary_advance_parts (company_id, advance_id, salary_id, amount)
         SELECT $1, * FROM unnest($2::uuid[], $3::uuid[], $4::bigint[])",
    )
    .bind(carry.company_id)
    .bind(&advances)
    .bind(&takers)
    .bind(&amounts)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// `insert_purchase_note`, for a purchase of supplies.
async fn insert_input_purchase_note(
    conn: &mut PgConnection,
    purchase: &InputPurchase,
    note: &PurchaseNote,
) -> Result<(), RepositoryError> {
    sqlx::query(concat!(
        "UPDATE finance.input_purchase_fiscal_notes n SET released_at = now()
         FROM finance.input_purchases p
         WHERE p.id = n.input_purchase_id AND n.company_id = $1 AND n.invoice_id = $2
           AND n.released_at IS NULL AND ",
        lets_its_note_go!("input_purchase"),
    ))
    .bind(purchase.company_id())
    .bind(note.invoice_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO finance.input_purchase_fiscal_notes
           (input_purchase_id, company_id, invoice_id, number)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(purchase.id())
    .bind(purchase.company_id())
    .bind(note.invoice_id)
    .bind(&note.number)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn write_input_purchase(
    conn: &mut PgConnection,
    change: &Stored<InputPurchase>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(purchase) => {
            require_live_category(conn, purchase.company_id(), purchase.category_id()).await?;
            sqlx::query(
                "INSERT INTO finance.input_purchases
                   (id, company_id, supplier_id, invoice_number, purchased_on, category_id, status,
                    version, created_at, purchase_request_id, freight_value, freight_id,
                    awaits_delivery)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
            )
            .bind(purchase.id())
            .bind(purchase.company_id())
            .bind(purchase.supplier_id())
            .bind(purchase.invoice_number())
            .bind(purchase.purchased_on())
            .bind(purchase.category_id())
            .bind(purchase.status().as_str())
            .bind(purchase.version())
            .bind(purchase.created_at())
            .bind(purchase.purchase_request_id())
            .bind(purchase.freight_value())
            .bind(purchase.freight_id())
            .bind(purchase.awaits_delivery())
            .execute(&mut *conn)
            .await?;
            let items = purchase.items();
            let lines: Vec<i16> = (1..).take(items.len()).collect();
            let products: Vec<Uuid> = items.iter().map(|item| item.product_id()).collect();
            let quantities: Vec<i64> = items.iter().map(|item| item.quantity()).collect();
            let costs: Vec<i64> = items.iter().map(|item| item.cost()).collect();
            let packages: Vec<Option<i64>> =
                items.iter().map(|item| item.package_grams()).collect();
            sqlx::query(
                "INSERT INTO finance.input_purchase_items
                   (input_purchase_id, line, product_id, quantity, cost, package_grams)
                 SELECT $1, line, product_id, quantity, cost, package_grams
                 FROM unnest($2::smallint[], $3::uuid[], $4::bigint[], $5::bigint[], $6::bigint[])
                   AS item (line, product_id, quantity, cost, package_grams)",
            )
            .bind(purchase.id())
            .bind(&lines)
            .bind(&products)
            .bind(&quantities)
            .bind(&costs)
            .bind(&packages)
            .execute(&mut *conn)
            .await?;
            if let Some(note) = purchase.fiscal_note() {
                insert_input_purchase_note(conn, purchase, note).await?;
            }
        }
        Stored::Changed(purchase) => {
            let updated = sqlx::query(
                "UPDATE finance.input_purchases
                 SET status = $4, version = version + 1, undone_at = COALESCE(undone_at, $5),
                     undone_by = COALESCE(undone_by, $6), undo_reason = COALESCE(undo_reason, $7)
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(purchase.id())
            .bind(purchase.company_id())
            .bind(purchase.version())
            .bind(purchase.status().as_str())
            .bind(purchase.undone().map(|undone| undone.at))
            .bind(purchase.undone().and_then(|undone| undone.by))
            .bind(
                purchase
                    .undone()
                    .and_then(|undone| undone.reason.as_deref()),
            )
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "input_purchases")?;
            if purchase.status() == InputPurchaseStatus::Canceled {
                sqlx::query(
                    "UPDATE finance.input_purchase_fiscal_notes SET released_at = now()
                     WHERE input_purchase_id = $1 AND released_at IS NULL",
                )
                .bind(purchase.id())
                .execute(&mut *conn)
                .await?;
            }
        }
    }
    Ok(())
}

/// As `insert_input_receipt`, after its purchase's new version.
async fn write_input_rest(
    conn: &mut PgConnection,
    change: &InputRestChange,
) -> Result<(), RepositoryError> {
    match change {
        InputRestChange::Closed {
            company_id,
            input_purchase_id,
            closings,
        } => {
            let ids: Vec<Uuid> = closings.iter().map(|closing| closing.id).collect();
            let lines: Vec<i16> = closings.iter().map(|closing| closing.line).collect();
            let quantities: Vec<i64> = closings.iter().map(|closing| closing.quantity).collect();
            let costs: Vec<i64> = closings.iter().map(|closing| closing.cost).collect();
            let reasons: Vec<Option<&str>> = closings
                .iter()
                .map(|closing| closing.reason.as_deref())
                .collect();
            let people: Vec<Uuid> = closings.iter().map(|closing| closing.closed_by).collect();
            let moments: Vec<DateTime<Utc>> =
                closings.iter().map(|closing| closing.closed_at).collect();
            sqlx::query(
                "INSERT INTO finance.input_purchase_closings
                   (company_id, input_purchase_id, id, line, quantity, cost, reason, closed_by,
                    closed_at)
                 SELECT $1, $2, *
                 FROM unnest($3::uuid[], $4::smallint[], $5::bigint[], $6::bigint[], $7::text[],
                             $8::uuid[], $9::timestamptz[])",
            )
            .bind(company_id)
            .bind(input_purchase_id)
            .bind(&ids)
            .bind(&lines)
            .bind(&quantities)
            .bind(&costs)
            .bind(&reasons)
            .bind(&people)
            .bind(&moments)
            .execute(&mut *conn)
            .await?;
        }
        InputRestChange::Reopened {
            company_id,
            input_purchase_id,
            closing_id,
            reopened,
        } => {
            let updated = sqlx::query(
                "UPDATE finance.input_purchase_closings
                 SET reopened_at = $4, reopened_by = $5, reopen_reason = $6
                 WHERE id = $1 AND company_id = $2 AND input_purchase_id = $3
                   AND reopened_at IS NULL",
            )
            .bind(closing_id)
            .bind(company_id)
            .bind(input_purchase_id)
            .bind(reopened.at)
            .bind(reopened.by)
            .bind(reopened.reason.as_deref())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "input_purchase_closings")?;
        }
    }
    Ok(())
}

/// After its purchase's new version, whose row keeps any other receipt or undo out.
async fn insert_input_receipt(
    conn: &mut PgConnection,
    new: &NewInputReceipt,
) -> Result<(), RepositoryError> {
    let receipt = &new.receipt;
    sqlx::query(
        "INSERT INTO finance.input_receipts
           (id, company_id, input_purchase_id, received_on, excess_reason, received_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(receipt.id)
    .bind(new.company_id)
    .bind(new.input_purchase_id)
    .bind(receipt.received_on)
    .bind(receipt.excess_reason.as_deref())
    .bind(receipt.received_by)
    .bind(receipt.created_at)
    .execute(&mut *conn)
    .await?;
    let lines: Vec<i16> = receipt.items.iter().map(|item| item.line).collect();
    let quantities: Vec<i64> = receipt.items.iter().map(|item| item.quantity).collect();
    let excesses: Vec<i64> = receipt.items.iter().map(|item| item.excess).collect();
    let costs: Vec<i64> = receipt.items.iter().map(|item| item.cost).collect();
    sqlx::query(
        "INSERT INTO finance.input_receipt_items
           (input_receipt_id, input_purchase_id, line, quantity, excess, cost)
         SELECT $1, $2, *
         FROM unnest($3::smallint[], $4::bigint[], $5::bigint[], $6::bigint[])",
    )
    .bind(receipt.id)
    .bind(new.input_purchase_id)
    .bind(&lines)
    .bind(&quantities)
    .bind(&excesses)
    .bind(&costs)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn write_freight(
    conn: &mut PgConnection,
    change: &Stored<Freight>,
) -> Result<(), RepositoryError> {
    let freight = match change {
        Stored::New(freight) => {
            sqlx::query(
                "INSERT INTO finance.freights
                   (id, company_id, ticket_id, carrier_id, terms, company_pays, informed_value,
                    version, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(freight.id())
            .bind(freight.company_id())
            .bind(freight.ticket_id())
            .bind(freight.carrier_id())
            .bind(freight.terms().as_str())
            .bind(freight.company_pays())
            .bind(freight.informed_value())
            .bind(freight.version())
            .bind(freight.created_at())
            .bind(freight.deleted_at())
            .execute(&mut *conn)
            .await?;
            freight
        }
        Stored::Changed(freight) => {
            let updated = sqlx::query(
                "UPDATE finance.freights
                 SET carrier_id = $4, terms = $5, company_pays = $6, informed_value = $7,
                     deleted_at = $8, version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3",
            )
            .bind(freight.id())
            .bind(freight.company_id())
            .bind(freight.version())
            .bind(freight.carrier_id())
            .bind(freight.terms().as_str())
            .bind(freight.company_pays())
            .bind(freight.informed_value())
            .bind(freight.deleted_at())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "freights")?;
            freight
        }
    };
    sqlx::query("DELETE FROM finance.freight_payments WHERE freight_id = $1")
        .bind(freight.id())
        .execute(&mut *conn)
        .await?;
    if let Some(payment) = freight.payment() {
        sqlx::query(
            "INSERT INTO finance.freight_payments (freight_id, method, rate, measure, value, due_on)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(freight.id())
        .bind(payment.method().as_str())
        .bind(payment.rate())
        .bind(payment.measure())
        .bind(payment.value())
        .bind(payment.due_on())
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn write_brokerage(
    conn: &mut PgConnection,
    change: &Stored<Brokerage>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(brokerage) => {
            sqlx::query(
                "INSERT INTO finance.brokerages
                   (id, company_id, contract_id, broker_id, rate_kind, rate_value, due_on, ended_at,
                    created_at, on_net, leftover)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(brokerage.id())
            .bind(brokerage.company_id())
            .bind(brokerage.contract_id())
            .bind(brokerage.broker_id())
            .bind(brokerage.rate().kind().as_str())
            .bind(brokerage.rate().stored_value())
            .bind(brokerage.due_on())
            .bind(brokerage.ended_at())
            .bind(brokerage.created_at())
            .bind(brokerage.on_net())
            .bind(brokerage.leftover().map(|leftover| leftover.as_str()))
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(brokerage) => {
            let updated = sqlx::query(
                "WITH replaced AS (
                   UPDATE finance.contracts c
                   SET former_partner_ids = c.former_partner_ids || k.broker_id
                   FROM finance.brokerages k
                   WHERE k.id = $1 AND k.company_id = $2 AND k.broker_id <> $3
                     AND c.id = k.contract_id
                 )
                 UPDATE finance.brokerages
                 SET broker_id = $3, rate_kind = $4, rate_value = $5, due_on = $6, ended_at = $7,
                     on_net = $8, leftover = $9
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(brokerage.id())
            .bind(brokerage.company_id())
            .bind(brokerage.broker_id())
            .bind(brokerage.rate().kind().as_str())
            .bind(brokerage.rate().stored_value())
            .bind(brokerage.due_on())
            .bind(brokerage.ended_at())
            .bind(brokerage.on_net())
            .bind(brokerage.leftover().map(|leftover| leftover.as_str()))
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "brokerages")?;
        }
    }
    Ok(())
}

async fn write_commission(
    conn: &mut PgConnection,
    change: &Stored<Commission>,
) -> Result<(), RepositoryError> {
    match change {
        Stored::New(commission) => {
            sqlx::query(
                "INSERT INTO finance.commissions
                   (id, company_id, brokerage_id, origin, origin_id, earned_on, rate_kind,
                    rate_value, value, status, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(commission.id())
            .bind(commission.company_id())
            .bind(commission.brokerage_id())
            .bind(commission.origin().kind().as_str())
            .bind(commission.origin().id())
            .bind(commission.earned_on())
            .bind(commission.rate().kind().as_str())
            .bind(commission.rate().stored_value())
            .bind(commission.value())
            .bind(commission.status().as_str())
            .bind(commission.created_at())
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
        }
        Stored::Changed(commission) => {
            let updated = sqlx::query(
                "UPDATE finance.commissions
                 SET rate_kind = $3, rate_value = $4, value = $5, status = $6, origin = $7,
                     origin_id = $8, earned_on = $9
                 WHERE id = $1 AND company_id = $2",
            )
            .bind(commission.id())
            .bind(commission.company_id())
            .bind(commission.rate().kind().as_str())
            .bind(commission.rate().stored_value())
            .bind(commission.value())
            .bind(commission.status().as_str())
            .bind(commission.origin().kind().as_str())
            .bind(commission.origin().id())
            .bind(commission.earned_on())
            .execute(&mut *conn)
            .await?;
            expect_one(updated.rows_affected(), "commissions")?;
        }
    }
    Ok(())
}

async fn insert_commission_reversal(
    conn: &mut PgConnection,
    reversal: &CommissionReversal,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.commission_reversals
           (id, company_id, commission_id, amount, reason_code, reason, reversed_on, created_by,
            created_at, offset_id, had_payment)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(reversal.id())
    .bind(reversal.company_id())
    .bind(reversal.commission_id())
    .bind(reversal.amount())
    .bind(reversal.reason_code().as_str())
    .bind(reversal.reason())
    .bind(reversal.reversed_on())
    .bind(reversal.created_by())
    .bind(reversal.created_at())
    .bind(reversal.offset_id())
    .bind(reversal.had_payment())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn insert_broker_debit_proposal(
    conn: &mut PgConnection,
    proposal: &BrokerDebitProposal,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.broker_debit_proposals
           (id, company_id, broker_id, brokerage_id, commission_id, commission_reversal_id, amount,
            created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(proposal.id())
    .bind(proposal.company_id())
    .bind(proposal.broker_id())
    .bind(proposal.brokerage_id())
    .bind(proposal.commission_id())
    .bind(proposal.commission_reversal_id())
    .bind(proposal.amount())
    .bind(proposal.created_at())
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn insert_broker_debit_event(
    conn: &mut PgConnection,
    event: &BrokerDebitEvent,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO finance.broker_debit_events
           (id, company_id, proposal_id, seq, kind, cause, amount, title_id, reason, created_by,
            created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(event.id)
    .bind(event.company_id)
    .bind(event.proposal_id)
    .bind(event.seq)
    .bind(event.kind.as_str())
    .bind(event.cause.map(|cause| cause.as_str()))
    .bind(event.amount)
    .bind(event.title_id)
    .bind(&event.reason)
    .bind(event.created_by)
    .bind(event.created_at)
    .execute(&mut *conn)
    .await
    .map_err(write_error)?;
    Ok(())
}

async fn write_brokerages(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = changes
        .deleted_commissions
        .iter()
        .map(Commission::id)
        .collect();
    if !ids.is_empty() {
        sqlx::query("DELETE FROM finance.commissions WHERE id = ANY($1)")
            .bind(&ids)
            .execute(&mut *conn)
            .await
            .map_err(write_error)?;
    }
    let ids: Vec<Uuid> = changes
        .deleted_brokerages
        .iter()
        .map(Brokerage::id)
        .collect();
    if !ids.is_empty() {
        sqlx::query(
            "WITH gone AS (
               DELETE FROM finance.brokerages WHERE id = ANY($1) RETURNING contract_id, broker_id
             )
             UPDATE finance.contracts c
             SET former_partner_ids = c.former_partner_ids || g.broker_ids
             FROM (SELECT contract_id, array_agg(broker_id) AS broker_ids
                   FROM gone GROUP BY contract_id) g
             WHERE c.id = g.contract_id",
        )
        .bind(&ids)
        .execute(&mut *conn)
        .await?;
    }
    let (changed, new): (Vec<_>, Vec<_>) = changes
        .brokerages
        .iter()
        .partition(|change| matches!(change, Stored::Changed(_)));
    for change in changed.into_iter().chain(new) {
        write_brokerage(conn, change).await?;
    }
    for reversal in &changes.commission_reversals {
        insert_commission_reversal(conn, reversal).await?;
    }
    let (changed, new): (Vec<_>, Vec<_>) = changes
        .commissions
        .iter()
        .partition(|change| matches!(change, Stored::Changed(_)));
    for change in changed.into_iter().chain(new) {
        write_commission(conn, change).await?;
    }
    for proposal in &changes.broker_debit_proposals {
        insert_broker_debit_proposal(conn, proposal).await?;
    }
    Ok(())
}

/// `former_partner_ids` keeps once each one who left, and nobody who is in the contract.
async fn tidy_former_partners(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    let ids: Vec<Uuid> = changes
        .contracts
        .iter()
        .map(|change| change.entity().id())
        .chain(
            changes
                .brokerages
                .iter()
                .map(|change| change.entity().contract_id()),
        )
        .chain(
            changes
                .deleted_brokerages
                .iter()
                .map(Brokerage::contract_id),
        )
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE finance.contracts c SET former_partner_ids = g.partner_ids
         FROM finance.contracts s
         CROSS JOIN LATERAL (
           SELECT array_agg(DISTINCT p.id) AS partner_ids
           FROM unnest(s.former_partner_ids) AS p(id)
           WHERE p.id <> s.partner_id
             AND NOT EXISTS (SELECT 1 FROM finance.contract_buyers b
                             WHERE b.contract_id = s.id AND b.partner_id = p.id)
             AND NOT EXISTS (SELECT 1 FROM finance.brokerages k
                             WHERE k.contract_id = s.id AND k.broker_id = p.id)
         ) g
         WHERE s.id = ANY($1) AND c.id = s.id
           AND c.former_partner_ids IS DISTINCT FROM g.partner_ids",
    )
    .bind(&ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(super) async fn enqueue(
    conn: &mut PgConnection,
    actions: &[ActionPerformed],
    events: &[shared_kernel::events::EventEnvelope],
) -> Result<(), RepositoryError> {
    match actions.split_first() {
        Some((first, rest)) => {
            outbox::enqueue(&mut *conn, first, events).await?;
            let rest: Vec<_> = rest.iter().map(ActionPerformed::envelope).collect();
            outbox::enqueue_events(&mut *conn, &rest).await
        }
        None => outbox::enqueue_events(&mut *conn, events).await,
    }
}

#[async_trait]
impl UnitOfWork for PgUnitOfWork {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let tx = self.pool.begin().await?;
        self.commit_in(tx, changes).await
    }
}

pub const WAIVER_REMAINING_CHANGED: &str = "finance.withdrawal_waiver_allocations";

const DEADLOCK_DETECTED: &str = "40P01";
const LOCK_NOT_AVAILABLE: &str = "55P03";
const SERIALIZATION_FAILURE: &str = "40001";
const PERIOD_CLOSED_STATE: &str = "SC001";
const CARD_MISMATCH_STATE: &str = "SC003";
const CARD_CREDIT_DETAIL: &str = "card_credit:";

fn contention_is_conflict(error: RepositoryError) -> RepositoryError {
    let RepositoryError::Unexpected(source) = &error else {
        return error;
    };
    let code = source
        .downcast_ref::<sqlx::Error>()
        .and_then(|error| error.as_database_error())
        .and_then(|database| database.code().map(|code| code.into_owned()));
    match code.as_deref() {
        Some(DEADLOCK_DETECTED | LOCK_NOT_AVAILABLE | SERIALIZATION_FAILURE) => {
            conflict("contention")
        }
        Some(state @ (PERIOD_CLOSED_STATE | CARD_MISMATCH_STATE)) => {
            let detail = source
                .downcast_ref::<sqlx::Error>()
                .and_then(|error| error.as_database_error())
                .and_then(|database| database.try_downcast_ref::<PgDatabaseError>())
                .and_then(PgDatabaseError::detail)
                .unwrap_or_default()
                .to_string();
            if state == CARD_MISMATCH_STATE || detail.starts_with(CARD_CREDIT_DETAIL) {
                tracing::error!(state, detail, "a card guard refused a commit");
                return conflict("card_guard");
            }
            RepositoryError::Conflict(format!("{PERIOD_CLOSED}:{detail}"))
        }
        _ => error,
    }
}

fn touched_in_order(contracts: &[Contract]) -> Result<Vec<&Contract>, RepositoryError> {
    let mut ordered: Vec<&Contract> = contracts.iter().collect();
    ordered.sort_by_key(|contract| contract.id());
    if ordered
        .windows(2)
        .any(|pair| pair[0].id() == pair[1].id() && pair[0].version() != pair[1].version())
    {
        return Err(conflict("contracts"));
    }
    ordered.dedup_by_key(|contract| contract.id());
    Ok(ordered)
}

impl PgUnitOfWork {
    /// `commit` in a transaction already open, which ends here either way.
    pub(super) async fn commit_in(
        &self,
        tx: sqlx::Transaction<'static, Postgres>,
        changes: Changes,
    ) -> Result<bool, RepositoryError> {
        let companies = changes.companies();
        match self.apply(tx, changes).await {
            Ok(written) => Ok(written),
            Err(error) => Err(answered(&self.pool, &companies, error).await),
        }
    }

    async fn apply(
        &self,
        mut tx: sqlx::Transaction<'static, Postgres>,
        mut changes: Changes,
    ) -> Result<bool, RepositoryError> {
        changes.check_salary_month_disjoint()?;
        if let Some((attempt, record_id)) = &changes.idempotency {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, *record_id).await?;
        }
        lock_periods(&mut tx, &changes).await?;
        if let Some(entry) = &changes.inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(false);
        }
        lock_purchase_requests(&mut tx, &mut changes).await?;
        lock_harvests(&mut tx, &changes).await?;
        if let Some((grain, read)) = &changes.grain_bought {
            lock_grain_bought(&mut tx, grain, *read).await?;
        }
        lock_names(&mut tx, &changes).await?;
        lock_reversed_payments(&mut tx, &changes).await?;
        lock_intercompany_settlements(&mut tx, &changes).await?;
        for offer_use in &changes.offer_uses {
            lock_offer_use(&mut tx, offer_use).await?;
        }
        lock_credit_cards(&mut tx, &changes.credit.locks).await?;
        lock_payment_cards(&mut tx, &changes.card_marks).await?;
        for change in &changes.cards {
            write_card(&mut tx, change).await?;
        }
        write_labels(&mut tx, &changes.paid_by_other).await?;
        lock_waiver_targets(&mut tx, &changes).await?;
        if !changes.purchases.is_empty() || !changes.monthly_withholdings.is_empty() {
            sqlx::query("SET LOCAL lock_timeout = '10s'")
                .execute(&mut *tx)
                .await?;
        }
        // Never combine the salary-month guard with the #78 prefixes in one commit (cycle on the
        // inter-company payment row and the payable); `check_salary_month_disjoint` above refuses
        // a commit that does.
        if let Some(guard) = &changes.repeating_lines {
            lock_repeating_lines(&mut tx, guard).await?;
        }
        if let Some(carry) = &changes.advance_carry {
            lock_employee_salaries(&mut tx, carry.company_id, carry.employee_id).await?;
        }
        if let Some(guard) = &changes.salary_month {
            lock_salary_month(&mut tx, guard, &changes).await?;
        }
        if let Some(carry) = &changes.advance_carry {
            check_advance_carry(&mut tx, carry).await?;
        }
        lock_reversed_titles(&mut tx, &changes).await?;
        for change in &changes.sharing_links {
            write_sharing_link(&mut tx, change).await?;
        }
        for change in &changes.account_offers {
            write_account_offer(&mut tx, change).await?;
        }
        for account in &changes.purged_accounts {
            delete_offers_of_account(&mut tx, account.id(), account.company_id()).await?;
        }
        for contract in touched_in_order(&changes.touched_contracts)? {
            touch_contract(&mut tx, contract).await?;
        }
        for change in &changes.categories {
            write_category(&mut tx, change).await?;
        }
        for read in &changes.withholding_taxes_read {
            if lock_tax(&mut tx, read.company_id(), read.id())
                .await?
                .as_ref()
                != Some(read)
            {
                return Err(conflict("withholding_taxes"));
            }
        }
        for change in &changes.withholding_taxes {
            write_withholding_tax(&mut tx, change).await?;
        }
        super::withholding_notices::write_notices(&mut tx, &changes.withholding_notices).await?;
        if let Some(recalculated) = &changes.recalculated_tax {
            check_recalculated_months(&mut tx, recalculated).await?;
        }
        write_producer_withholdings(
            &mut tx,
            &changes.producer_withholdings,
            &changes.cleared_producer_withholdings,
        )
        .await?;
        for change in &changes.accounts {
            write_account(&mut tx, change, changes.closed_months_confirmed).await?;
        }
        write_credit_cards(&mut tx, &changes.credit).await?;
        for entry in &changes.board_prices {
            insert_board_price(&mut tx, entry).await?;
        }
        if let Some(settings) = &changes.settings {
            write_settings(&mut tx, settings).await?;
        }
        for change in &changes.contracts {
            if changes.suggested_numbers.contains(&change.entity().id()) {
                claim_suggested_number(&mut tx, change.entity()).await?;
            }
            write_contract(&mut tx, change).await?;
        }
        for change in &changes.partner_contracts {
            let suggested = changes
                .suggested_partner_numbers
                .contains(&change.entity().id());
            write_partner_contract(&mut tx, change, suggested).await?;
        }
        let seeded = write_service(&mut tx, &changes.service).await?;
        for attachment in &changes.removed_partner_attachments {
            if !partner_attachments::mark_removed(&mut tx, attachment).await? {
                return Err(conflict("partner_contract_attachments"));
            }
        }
        for change in &changes.partner_contracts {
            let contract = change.entity();
            if contract.is_removed()
                && partner_attachments::kept_of(&mut tx, contract.company_id(), contract.id())
                    .await?
                    > 0
            {
                return Err(conflict("partner_contract_attachments"));
            }
        }
        for change in &changes.tolerance_percents {
            let updated = sqlx::query(
                "UPDATE finance.contracts SET tolerance_hundredths = $3
                 WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
            )
            .bind(change.contract_id)
            .bind(change.company_id)
            .bind(change.hundredths)
            .execute(&mut *tx)
            .await?;
            expect_one(updated.rows_affected(), "contracts")?;
        }
        for change in &changes.contract_marks {
            let query = match &change.mark {
                ContractMark::Removed { by, reason } => sqlx::query(
                    "UPDATE finance.contracts SET removed_by = $3, removal_reason = $4
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(change.contract_id)
                .bind(change.company_id)
                .bind(*by)
                .bind(reason),
                ContractMark::RemovalSeen => sqlx::query(
                    "UPDATE finance.contracts SET removal_seen_at = now()
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(change.contract_id)
                .bind(change.company_id),
                ContractMark::OverSeen(grams) => sqlx::query(
                    "UPDATE finance.contracts SET over_seen_grams = $3
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(change.contract_id)
                .bind(change.company_id)
                .bind(*grams),
                ContractMark::OutsideSeen(grams) => sqlx::query(
                    "UPDATE finance.contracts SET outside_seen_grams = $3
                     WHERE id = $1 AND company_id = $2",
                )
                .bind(change.contract_id)
                .bind(change.company_id)
                .bind(*grams),
            };
            let updated = query.execute(&mut *tx).await?;
            expect_one(updated.rows_affected(), "contracts")?;
        }
        for reopening in &changes.reopenings {
            let updated = sqlx::query(
                "UPDATE finance.contracts
                 SET closed_at = NULL, shortfall_owed_by = NULL, shortfall_quantity = NULL,
                     shortfall_contract_price = NULL, shortfall_board_price = NULL,
                     shortfall_suggested_amount = NULL, shortfall_amount = NULL,
                     reopened_at = now(), reopened_by = $4, reopen_reason = $5,
                     version = version + 1
                 WHERE id = $1 AND company_id = $2 AND version = $3
                   AND closed_at IS NOT NULL AND deleted_at IS NULL",
            )
            .bind(reopening.contract.id())
            .bind(reopening.contract.company_id())
            .bind(reopening.contract.version())
            .bind(reopening.by)
            .bind(&reopening.reason)
            .execute(&mut *tx)
            .await?;
            expect_one(updated.rows_affected(), "contracts")?;
        }
        for tolerance in &changes.tolerances {
            let updated = sqlx::query(
                "UPDATE finance.contracts
                 SET tolerated_at = $3, tolerated_by = $4, tolerated_missing = $5
                 WHERE id = $1 AND company_id = $2 AND deleted_at IS NULL",
            )
            .bind(tolerance.contract_id)
            .bind(tolerance.company_id)
            .bind(tolerance.tolerated.map(|(stamp, _)| stamp.at))
            .bind(tolerance.tolerated.map(|(stamp, _)| stamp.by))
            .bind(tolerance.tolerated.map(|(_, missing)| missing))
            .execute(&mut *tx)
            .await?;
            expect_one(updated.rows_affected(), "contracts")?;
        }
        for quality in &changes.contract_qualities {
            write_contract_quality(&mut tx, quality).await?;
        }
        for standard in &changes.quality_standards {
            write_standard(&mut tx, standard).await?;
        }
        for fixation in &changes.fixations {
            insert_fixation(&mut tx, fixation).await?;
        }
        for change in &changes.links {
            write_link(&mut tx, change).await?;
        }
        for link in &changes.deleted_links {
            delete_link(&mut tx, link).await?;
        }
        for change in &changes.purchases {
            write_purchase(&mut tx, change).await?;
        }
        for change in &changes.sales {
            write_sale(&mut tx, change).await?;
        }
        for change in &changes.company_withdrawals {
            super::company_withdrawal_repository::write(&mut tx, change).await?;
        }
        let reversals = reversal_ids(&changes);
        lock_titles(&mut tx, &changes, &reversals).await?;
        if let Some(guard) = &changes.unsettled_titles {
            check_unsettled_titles(&mut tx, guard).await?;
        }
        for proof in &changes.refund_proofs {
            super::document_repository::hold_refund_proof(&mut tx, proof).await?;
        }
        for change in &changes.withdrawals {
            write_withdrawal(&mut tx, change).await?;
        }
        for change in &changes.freights {
            write_freight(&mut tx, change).await?;
        }
        for change in &changes.input_purchases {
            write_input_purchase(&mut tx, change).await?;
        }
        for new in &changes.new_receipts {
            insert_input_receipt(&mut tx, new).await?;
        }
        for change in &changes.input_rest {
            write_input_rest(&mut tx, change).await?;
        }
        for undone in &changes.undone_receipts {
            undo_receipts(
                &mut tx,
                (undone.company_id, undone.input_purchase_id),
                &[undone.id],
                None,
                Some(undone.reason),
            )
            .await?;
        }
        for change in &changes.employee_payments {
            write_employee_payment(&mut tx, change).await?;
        }
        if let Some(carry) = &changes.advance_carry {
            write_advance_parts(&mut tx, carry).await?;
        }
        for change in &changes.harvest_closings {
            match change {
                Stored::New(closing) => insert_closing(&mut tx, closing).await?,
                Stored::Changed(closing) => {
                    if !update_closing(&mut tx, closing).await? {
                        return Err(conflict("harvest_closings"));
                    }
                }
            }
        }
        write_brokerages(&mut tx, &changes).await?;
        tidy_former_partners(&mut tx, &changes).await?;
        for fixation in &changes.deleted_fixations {
            delete_fixation(&mut tx, fixation).await?;
        }
        for change in &changes.offsets {
            if reversals.contains(&change.entity().id()) {
                write_offset(&mut tx, change).await?;
            }
        }
        for change in &changes.settlements {
            if change
                .entity()
                .offset_id()
                .is_some_and(|offset_id| reversals.contains(&offset_id))
            {
                write_settlement(&mut tx, change).await?;
            }
        }
        let mut titles: Vec<&Stored<Title>> = changes.titles.iter().collect();
        titles.sort_by_key(|change| (matches!(change, Stored::New(_)), change.entity().id()));
        for change in titles {
            write_title(&mut tx, change, changes.actions.first()).await?;
        }
        for event in &changes.broker_debit_events {
            insert_broker_debit_event(&mut tx, event).await?;
        }
        shortfall_charges::write(&mut tx, &changes.service).await?;
        apply_months(
            &mut tx,
            &changes.monthly_withholdings,
            false,
            self.second_guide,
        )
        .await?;
        write_month_due_dates(&mut tx, &changes.month_due_dates).await?;
        for title in &changes.purged_titles {
            purge_title(
                &mut tx,
                title,
                &changes.purged_title_links,
                &changes.purged_title_marks,
            )
            .await?;
        }
        for change in &changes.intercompany_settlements {
            write_intercompany_settlement(&mut tx, change).await?;
        }
        for change in &changes.offsets {
            if !reversals.contains(&change.entity().id()) {
                write_offset(&mut tx, change).await?;
            }
        }
        if let Some((company_id, partner_id)) = changes.forgotten_encontros {
            sqlx::query(
                "UPDATE finance.offsets o
                 SET reason = $3,
                     reversal_reason = CASE WHEN o.reversal_reason IS NOT NULL THEN $3 END
                 WHERE o.company_id = $1 AND o.purpose = 'encontro'
                   AND EXISTS (SELECT 1 FROM finance.settlements s
                               JOIN finance.titles t
                                 ON t.id = s.title_id AND t.company_id = s.company_id
                               WHERE s.offset_id = o.id AND s.company_id = $1
                                 AND t.partner_id = $2)",
            )
            .bind(company_id)
            .bind(partner_id)
            .bind(crate::enterprise::entities::offset::FORGOTTEN_REASON)
            .execute(&mut *tx)
            .await?;
            super::partner_credits::forget_reasons(&mut tx, company_id, partner_id).await?;
            super::contract_advances::forget_texts(&mut tx, company_id, partner_id).await?;
            super::input_purchase_repository::forget_reasons(&mut tx, company_id, partner_id)
                .await?;
            super::company_withdrawal_repository::forget_reasons(&mut tx, company_id, partner_id)
                .await?;
            sqlx::query(
                "UPDATE finance.broker_debit_events e SET reason = $3
                 FROM finance.broker_debit_proposals p
                 WHERE p.id = e.proposal_id AND p.company_id = e.company_id
                   AND p.company_id = $1 AND p.broker_id = $2 AND e.reason IS NOT NULL",
            )
            .bind(company_id)
            .bind(partner_id)
            .bind(crate::enterprise::entities::offset::FORGOTTEN_REASON)
            .execute(&mut *tx)
            .await?;
            sqlx::query(concat!(
                "UPDATE finance.sale_allocations a SET correction_note = $3
                 WHERE a.company_id = $1 AND a.correction_note IS NOT NULL
                   AND (EXISTS (SELECT 1 FROM finance.sales s
                                WHERE s.id = a.sale_id AND s.buyer_id = $2)
                        OR EXISTS (
                          SELECT 1 FROM finance.sale_allocations o
                          JOIN finance.contracts c ON c.id = o.contract_id
                          WHERE o.sale_id = a.sale_id AND ",
                is_in_contract!(),
                "))",
            ))
            .bind(company_id)
            .bind(partner_id)
            .bind(crate::enterprise::entities::offset::FORGOTTEN_REASON)
            .execute(&mut *tx)
            .await?;
            sqlx::query(
                "UPDATE finance.contracts
                 SET former_partner_ids = NULLIF(array_remove(former_partner_ids, $2), '{}')
                 WHERE company_id = $1 AND $2 = ANY(former_partner_ids)",
            )
            .bind(company_id)
            .bind(partner_id)
            .execute(&mut *tx)
            .await?;
        }
        write_uses(&mut tx, &changes.paid_by_other.used).await?;
        write_reimbursements(&mut tx, &changes.paid_by_other.reimbursements).await?;
        for change in &changes.intercompany_payments {
            if let Stored::New(payment) = change {
                insert_payment(&mut tx, payment).await?;
            }
        }
        for change in &changes.settlements {
            if !change
                .entity()
                .offset_id()
                .is_some_and(|offset_id| reversals.contains(&offset_id))
            {
                write_settlement(&mut tx, change).await?;
            }
        }
        super::partner_credits::insert(&mut tx, &changes.partner_credits).await?;
        for mark in &changes.commission_marks {
            sqlx::query(
                "INSERT INTO finance.settlement_commissions
                   (settlement_id, commission_id, company_id, amount)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(mark.settlement_id)
            .bind(mark.commission_id)
            .bind(mark.company_id)
            .bind(mark.amount)
            .execute(&mut *tx)
            .await
            .map_err(write_error)?;
        }
        lock_changed_transactions(&mut tx, &changes.transactions).await?;
        invalidate_matches(&mut tx, &changes.transactions).await?;
        for change in &changes.transactions {
            write_transaction(&mut tx, change).await?;
        }
        if let Some((statement, new)) = &changes.statement_match {
            super::bank_statement_repository::write_posted_match(&mut tx, statement, new).await?;
        }
        super::partner_credits::write_moves(&mut tx, &changes.partner_credit_moves).await?;
        if let Some(entry) = &changes.linked_entry {
            super::contract_advances::hold_linked_entry(&mut tx, entry).await?;
            update_transaction(&mut tx, entry).await?;
        }
        super::contract_advances::write(&mut tx, &changes.contract_advances).await?;
        super::contract_advances::write_moves(&mut tx, &changes.contract_advance_moves).await?;
        for mark in &changes.card_marks {
            write_mark(&mut tx, mark).await?;
        }
        write_card_entries(&mut tx, &changes.credit).await?;
        for change in &changes.intercompany_refunds {
            write_intercompany_refund(&mut tx, change).await?;
        }
        for change in &changes.intercompany_payments {
            if let Stored::Changed(payment) = change {
                mark_reversed(&mut tx, payment).await?;
            }
        }
        for account in &changes.purged_accounts {
            purge_account(&mut tx, account).await?;
        }
        for entry in &changes.deleted_board_prices {
            delete_board_price(&mut tx, entry).await?;
        }
        write_shareholder(&mut tx, &changes.shareholder).await?;
        check_titles_cover_settlements(&mut tx, &changes.titles).await?;
        let settled = settled_salaries(&mut tx, &changes).await?;
        let actions: Vec<ActionPerformed> = changes.actions.iter().cloned().chain(seeded).collect();
        if settled.is_empty() {
            enqueue(&mut tx, &actions, &changes.events).await?;
        } else {
            let events: Vec<EventEnvelope> =
                changes.events.iter().cloned().chain(settled).collect();
            enqueue(&mut tx, &actions, &events).await?;
        }
        tx.commit().await?;
        Ok(true)
    }
}

/// The advisory lock key of the expenses of one purchase request.
pub(crate) fn purchase_request_key(company_id: Uuid, purchase_request_id: Uuid) -> String {
    format!("finance.purchase_request:{company_id}:{purchase_request_id}")
}

/// One live expense per purchase request, over both tables: the check is its own statement, after
/// the lock, so it sees what the previous holder committed.
async fn lock_purchase_requests(
    conn: &mut PgConnection,
    changes: &mut Changes,
) -> Result<(), RepositoryError> {
    let requests = changes.named_purchase_requests();
    if requests.is_empty() {
        return Ok(());
    }
    for (company_id, request_id) in requests {
        sqlx::query("SET LOCAL lock_timeout = '10s'")
            .execute(&mut *conn)
            .await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(purchase_request_key(company_id, request_id))
            .execute(&mut *conn)
            .await?;
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                      SELECT 1 FROM finance.input_purchases
                      WHERE company_id = $1 AND purchase_request_id = $2
                        AND status IN ('registered', 'reverted'))
                 OR EXISTS (
                      SELECT 1 FROM finance.titles
                      WHERE company_id = $1 AND purchase_request_id = $2
                        AND deleted_at IS NULL)",
        )
        .bind(company_id)
        .bind(request_id)
        .fetch_one(&mut *conn)
        .await?;
        if taken {
            return Err(RepositoryError::Conflict(
                PURCHASE_REQUEST_HAS_EXPENSE.to_string(),
            ));
        }
    }
    let checked_at = Utc::now();
    for event in &mut changes.events {
        if event.event_type == PurchaseRequestExpenseChanged::TYPE {
            event.occurred_at = checked_at;
        }
    }
    Ok(())
}

/// The advisory lock key of a harvest's closing.
pub(crate) fn harvest_closing_key(company_id: Uuid, harvest_id: Uuid) -> String {
    format!("finance.harvest_closing:{company_id}:{harvest_id}")
}

/// New purchases share their harvest's lock and a new closing takes it whole, so a purchase is
/// either saved before the closing or sees it: the check is its own statement, after the lock.
async fn lock_harvests(conn: &mut PgConnection, changes: &Changes) -> Result<(), RepositoryError> {
    let bought = changes.harvests_bought();
    let closed: Vec<(Uuid, Uuid)> = changes
        .harvest_closings
        .iter()
        .filter_map(|change| match change {
            Stored::New(closing) => Some((closing.company_id(), closing.harvest_id())),
            Stored::Changed(_) => None,
        })
        .collect();
    if bought.is_empty() && closed.is_empty() {
        return Ok(());
    }
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *conn)
        .await?;
    for (company_id, harvest_id) in bought {
        sqlx::query("SELECT pg_advisory_xact_lock_shared(hashtextextended($1, 0))")
            .bind(harvest_closing_key(company_id, harvest_id))
            .execute(&mut *conn)
            .await?;
        let in_force: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                      SELECT 1 FROM finance.harvest_closings
                      WHERE company_id = $1 AND harvest_id = $2 AND reopened_at IS NULL)",
        )
        .bind(company_id)
        .bind(harvest_id)
        .fetch_one(&mut *conn)
        .await?;
        if in_force {
            return Err(RepositoryError::Conflict(HARVEST_CLOSED.to_string()));
        }
    }
    for (company_id, harvest_id) in closed {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(harvest_closing_key(company_id, harvest_id))
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// The advisory lock key of the purchases of one producer's grain.
pub(crate) fn producer_grain_key(grain: &ProducerGrain) -> String {
    let ProducerGrain {
        company_id,
        producer_id,
        product_id,
        harvest_id,
    } = grain;
    let harvest = harvest_id.map_or_else(|| "-".to_string(), |id| id.to_string());
    format!("finance.producer_grain:{company_id}:{producer_id}:{product_id}:{harvest}")
}

/// Two purchases never take the same grain: the one that waits counts one more than the use case
/// read (`read`) and is decided again on what is left.
async fn lock_grain_bought(
    conn: &mut PgConnection,
    grain: &ProducerGrain,
    read: i64,
) -> Result<(), RepositoryError> {
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(producer_grain_key(grain))
        .execute(&mut *conn)
        .await?;
    let saved: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.purchases
         WHERE company_id = $1 AND producer_id = $2 AND product_id = $3
           AND harvest_id IS NOT DISTINCT FROM $4",
    )
    .bind(grain.company_id)
    .bind(grain.producer_id)
    .bind(grain.product_id)
    .bind(grain.harvest_id)
    .fetch_one(&mut *conn)
    .await?;
    if saved != read {
        return Err(RepositoryError::Conflict(
            PRODUCER_GRAIN_CHANGED.to_string(),
        ));
    }
    Ok(())
}

/// The advisory lock key of one employee's reference month (ADR 0015 Delta A.1, K1).
pub(crate) fn salary_month_key(company_id: Uuid, employee_id: Uuid, month: NaiveDate) -> String {
    format!(
        "finance.salary_month:{company_id}:{employee_id}:{}",
        month.format("%Y-%m")
    )
}

async fn lock_employee_salaries(
    conn: &mut PgConnection,
    company_id: Uuid,
    employee_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!(
            "finance.repeating_salary_lines:{company_id}:{employee_id}"
        ))
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Every write that counts an advance over several months waits on the employee's lock, whatever its
/// month: the one that waited finds here what the other saved and decides again, so no cent is taken
/// twice. After the salary month's lock, which other writers take before these rows.
async fn check_advance_carry(
    conn: &mut PgConnection,
    carry: &AdvanceCarryChange,
) -> Result<(), RepositoryError> {
    let payments: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM finance.employee_payments
         WHERE company_id = $1 AND employee_id = $2
           AND kind IN ('salary', 'advance') AND status = 'registered'
         ORDER BY id
         FOR UPDATE",
    )
    .bind(carry.company_id)
    .bind(carry.employee_id)
    .fetch_all(&mut *conn)
    .await?;
    let titles: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT t.id, t.version FROM finance.titles t
         WHERE t.company_id = $1 AND t.origin = 'employee_payment'
           AND t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL
           AND t.origin_id IN (
                 SELECT id FROM finance.employee_payments
                 WHERE company_id = $1 AND employee_id = $2 AND kind = 'salary'
                   AND origin = 'scheduled_salary' AND status = 'registered')
         ORDER BY t.id
         FOR UPDATE OF t",
    )
    .bind(carry.company_id)
    .bind(carry.employee_id)
    .fetch_all(&mut *conn)
    .await?;
    if payments != carry.payments || titles != carry.titles {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    Ok(())
}

/// Taken before the salary month's lock, by the launch of a salary and by a change of the lines:
/// the one that waits finds what the other saved and decides again.
async fn lock_repeating_lines(
    conn: &mut PgConnection,
    guard: &RepeatingLinesGuard,
) -> Result<(), RepositoryError> {
    let changed = || RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string());
    lock_employee_salaries(conn, guard.company_id, guard.employee_id).await?;
    let version: Option<i64> = sqlx::query_scalar(
        "SELECT version FROM finance.repeating_salary_lines
         WHERE company_id = $1 AND employee_id = $2",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .fetch_optional(&mut *conn)
    .await?;
    if version != guard.version {
        return Err(changed());
    }
    let Some(change) = &guard.change else {
        return Ok(());
    };
    let launched: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.employee_payments
         WHERE company_id = $1 AND employee_id = $2 AND reference_month >= $3
           AND kind = 'salary' AND origin = 'scheduled_salary' AND status = 'registered'
         ORDER BY id",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .bind(change.first_month)
    .fetch_all(&mut *conn)
    .await?;
    if launched != change.launched {
        return Err(changed());
    }
    sqlx::query(
        "INSERT INTO finance.repeating_salary_lines (company_id, employee_id, periods)
         VALUES ($1, $2, $3)
         ON CONFLICT (company_id, employee_id)
         DO UPDATE SET periods = EXCLUDED.periods,
                       version = repeating_salary_lines.version + 1",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .bind(salary_lines::periods_to_json(change.lines.periods()))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// ADR 0015 Delta A.1: first statement after the inbox. Takes the month's lock, re-reads what the
/// use case decided on and locks the scheduled payments, then their payables (O1). A payment this
/// commit cancels must still have no settlement at all (O2), and a launch is refused while another
/// automatic salary of the month is registered, paid or not.
async fn lock_salary_month(
    conn: &mut PgConnection,
    guard: &SalaryMonthGuard,
    changes: &Changes,
) -> Result<(), RepositoryError> {
    sqlx::query("SET LOCAL lock_timeout = '10s'")
        .execute(&mut *conn)
        .await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(salary_month_key(
            guard.company_id,
            guard.employee_id,
            guard.reference_month,
        ))
        .execute(&mut *conn)
        .await?;
    let scheduled: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM finance.employee_payments
         WHERE company_id = $1 AND employee_id = $2 AND reference_month = $3
           AND kind = 'salary' AND origin = 'scheduled_salary' AND status = 'registered'
         ORDER BY id
         FOR UPDATE",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .bind(guard.reference_month)
    .fetch_all(&mut *conn)
    .await?;
    let advances: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM finance.employee_payments
         WHERE company_id = $1 AND employee_id = $2 AND reference_month = $3
           AND kind = 'advance' AND status = 'registered'
         ORDER BY id
         FOR UPDATE",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .bind(guard.reference_month)
    .fetch_all(&mut *conn)
    .await?;
    let manual_registered: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM finance.employee_payments
            WHERE company_id = $1 AND employee_id = $2 AND reference_month = $3
              AND kind = 'salary' AND origin = 'manual' AND status = 'registered'
         )",
    )
    .bind(guard.company_id)
    .bind(guard.employee_id)
    .bind(guard.reference_month)
    .fetch_one(&mut *conn)
    .await?;
    if scheduled != guard.scheduled
        || advances != guard.advances
        || manual_registered != guard.manual_registered
    {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    let ids: Vec<Uuid> = scheduled.iter().map(|(id, _)| *id).collect();
    if ids.is_empty() {
        return Ok(());
    }
    if launches_salary(changes) {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    sqlx::query(
        "SELECT id FROM finance.titles
         WHERE company_id = $1 AND origin = 'employee_payment' AND origin_id = ANY($2)
         ORDER BY id
         FOR UPDATE",
    )
    .bind(guard.company_id)
    .bind(&ids)
    .execute(&mut *conn)
    .await?;
    let unpaid: Vec<Uuid> = changes
        .employee_payments
        .iter()
        .filter_map(|change| match change {
            Stored::Changed(payment) if payment.is_canceled() && ids.contains(&payment.id()) => {
                Some(payment.id())
            }
            _ => None,
        })
        .collect();
    if unpaid.is_empty() {
        return Ok(());
    }
    let settled: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM finance.settlements s
            JOIN finance.titles t ON t.id = s.title_id
            WHERE t.company_id = $1 AND t.origin = 'employee_payment' AND t.origin_id = ANY($2)
              AND s.deleted_at IS NULL
         )",
    )
    .bind(guard.company_id)
    .bind(&unpaid)
    .fetch_one(&mut *conn)
    .await?;
    if settled {
        return Err(RepositoryError::Conflict(SALARY_MONTH_CHANGED.to_string()));
    }
    Ok(())
}

async fn settled_salaries(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<Vec<EventEnvelope>, RepositoryError> {
    let mut events = Vec::new();
    for payable in settled_payables(changes) {
        let launch_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT origin_id FROM finance.employee_payments
             WHERE company_id = $1 AND id = $2
               AND origin = 'scheduled_salary' AND status = 'registered'",
        )
        .bind(payable.company_id)
        .bind(payable.employee_payment_id)
        .fetch_optional(&mut *conn)
        .await?
        .flatten();
        let Some(launch_id) = launch_id else {
            continue;
        };
        let settled_on = match payable.settled_on {
            Some(settled_on) => settled_on,
            None => sqlx::query_scalar(
                "SELECT COALESCE(max(settled_on), (now() AT TIME ZONE 'America/Sao_Paulo')::date)
                     FROM finance.settlements
                     WHERE company_id = $1 AND title_id = $2 AND deleted_at IS NULL",
            )
            .bind(payable.company_id)
            .bind(payable.title_id)
            .fetch_one(&mut *conn)
            .await?,
        };
        events.push(settled_event(changes, &payable, launch_id, settled_on));
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::Caller;
    use shared_kernel::events::InboxEntry;

    use super::*;
    use crate::enterprise::entities::category::Category;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn deadlocks_and_serialization_failures_answer_a_contention_conflict(pool: PgPool) {
        for code in ["40001", "40P01"] {
            let error = sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "DO $$ BEGIN RAISE EXCEPTION 'contention' USING ERRCODE = '{code}'; END $$"
            )))
            .execute(&pool)
            .await
            .unwrap_err();

            let mapped = contention_is_conflict(RepositoryError::from(error));

            assert!(
                matches!(&mapped, RepositoryError::Conflict(name) if name == "finance.contention"),
                "{code}: {mapped:?}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_deadlock_on_a_title_or_settlement_write_answers_a_contention_conflict(pool: PgPool) {
        for code in ["40001", "40P01"] {
            let error = sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                "DO $$ BEGIN RAISE EXCEPTION 'contention' USING ERRCODE = '{code}'; END $$"
            )))
            .execute(&pool)
            .await
            .unwrap_err();

            let mapped = contention_is_conflict(write_error(error));

            assert!(
                matches!(&mapped, RepositoryError::Conflict(name) if name == "finance.contention"),
                "{code}: {mapped:?}"
            );
        }
    }

    #[test]
    fn the_salary_month_key_is_pinned() {
        let company_id: Uuid = "0190a6f2-3c4d-7e8f-9a0b-1c2d3e4f5a6b".parse().unwrap();
        let employee_id: Uuid = "0190A6F2-0000-7000-8000-00000000000A".parse().unwrap();

        assert_eq!(
            salary_month_key(company_id, employee_id, "2026-03-01".parse().unwrap()),
            "finance.salary_month:0190a6f2-3c4d-7e8f-9a0b-1c2d3e4f5a6b:0190a6f2-0000-7000-8000-00000000000a:2026-03"
        );
    }

    fn action(entity_id: Uuid) -> ActionPerformed {
        ActionPerformed::new(&Caller::system(None), "finance.test", "test", entity_id)
    }

    async fn title(pool: &PgPool) -> (PgUnitOfWork, Title) {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let category = Category::new(company_id, "Energia", CategoryKind::Expense).unwrap();
        let title = Title::new(TitleDraft {
            company_id,
            kind: TitleKind::Payable,
            partner_id: Some(Uuid::now_v7()),
            description: "Energia",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: Utc::now().date_naive(),
                amount: 1_000,
            }],
        })
        .unwrap();
        let unit_of_work = PgUnitOfWork::new(pool.clone());
        let mut changes = Changes::audited(action(title.id()));
        changes.categories.push(Stored::New(category));
        changes.titles.push(Stored::New(title.clone()));
        assert!(unit_of_work.commit(changes).await.unwrap());
        (unit_of_work, title)
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_on_a_stale_version_writes_nothing(pool: PgPool) {
        let (unit_of_work, title) = title(&pool).await;
        let mut first = title.clone();
        first.describe("Energia de março").unwrap();
        let mut second = title.clone();
        second.describe("Energia de abril").unwrap();

        let mut changes = Changes::audited(action(title.id()));
        changes.titles.push(Stored::Changed(first));
        unit_of_work.commit(changes).await.unwrap();
        let mut stale = Changes::audited(action(title.id()));
        stale.titles.push(Stored::Changed(second));
        let result = unit_of_work.commit(stale).await;

        assert!(matches!(result, Err(RepositoryError::Conflict(_))));
        let description: String =
            sqlx::query_scalar("SELECT description FROM finance.titles WHERE id = $1")
                .bind(title.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(description, "Energia de março");
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_already_recorded_writes_nothing_more(pool: PgPool) {
        let (unit_of_work, title) = title(&pool).await;
        let entry = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "finance.test",
        };
        let mut removed = title.clone();
        removed.remove();

        let first = unit_of_work.commit(Changes::received(entry)).await.unwrap();
        let mut again = Changes::received(entry);
        again.titles.push(Stored::Changed(removed));
        let second = unit_of_work.commit(again).await.unwrap();

        assert!(first);
        assert!(!second);
        let removed_at: Option<DateTime<Utc>> =
            sqlx::query_scalar("SELECT deleted_at FROM finance.titles WHERE id = $1")
                .bind(title.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(removed_at.is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_account_takes_no_transaction(pool: PgPool) {
        use crate::enterprise::entities::transaction::TransactionDraft;
        use crate::enterprise::value_objects::account_kind::AccountKind;
        use crate::enterprise::value_objects::cash_direction::CashDirection;
        use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

        let (unit_of_work, title) = title(&pool).await;
        let mut account = Account::new(
            title.company_id(),
            "Caixa",
            AccountKind::Cash,
            None,
            0,
            Utc::now().date_naive(),
        )
        .unwrap();
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        unit_of_work.commit(changes).await.unwrap();
        account.remove();
        let mut removal = Changes::audited(action(account.id()));
        removal.accounts.push(Stored::Changed(account.clone()));
        unit_of_work.commit(removal).await.unwrap();

        let mut late = Changes::audited(action(account.id()));
        late.transactions.push(Stored::New(
            Transaction::new(TransactionDraft {
                company_id: title.company_id(),
                account_id: account.id(),
                direction: CashDirection::Out,
                amount: 1,
                occurred_on: Utc::now().date_naive(),
                description: "Luz",
                origin: TransactionOrigin::Manual(title.category_id()),
            })
            .unwrap(),
        ));

        assert!(matches!(
            unit_of_work.commit(late).await,
            Err(RepositoryError::Conflict(_))
        ));
    }
}
