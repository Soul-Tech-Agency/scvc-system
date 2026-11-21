use async_trait::async_trait;
use shared_kernel::{RepositoryError, inbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::writes::{check_transactions, insert_settlement, insert_transaction, write_title};
use super::{INBOX, record, stale};
use crate::application::repositories::{
    Changes, OperationWriter, Outcome, Refusal, TitleChange, Write,
};
use crate::enterprise::entities::{
    BoardPrice, Freight, InputPurchase, Purchase, Sale, Settings, Withdrawal,
};
use crate::enterprise::value_objects::{CommercialStatus, InputPurchaseStatus, SaleSource};

const UPSERT_SETTINGS: &str = "
INSERT INTO finance.settings (company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack)
VALUES ($1, $2, $3)
ON CONFLICT (company_id) DO UPDATE
SET withdrawal_markup_per_sack = EXCLUDED.withdrawal_markup_per_sack,
    drying_cleaning_fee_per_sack = EXCLUDED.drying_cleaning_fee_per_sack";

const INSERT_BOARD_PRICE: &str = "
INSERT INTO finance.board_prices (id, company_id, product_id, effective_at, price_per_sack, created_at)
VALUES ($1, $2, $3, $4, $5, $6)";

const LOCK_SETTINGS: &str = "
SELECT withdrawal_markup_per_sack, drying_cleaning_fee_per_sack FROM finance.settings
WHERE company_id = $1 FOR UPDATE";

const PENDING_WITHDRAWAL: &str = "
SELECT EXISTS (SELECT 1 FROM finance.withdrawals WHERE company_id = $1 AND status = 'pending')";

const SALE_WAITING: &str = "
SELECT EXISTS (
  SELECT 1 FROM finance.sales
  WHERE company_id = $1 AND product_id = $2 AND occurred_at >= $3
    AND status = 'pending' AND source = 'transfer' AND price_per_sack IS NULL AND contract_id IS NULL
)";

const BOARD_PRICE_IN_EFFECT: &str = "
SELECT id FROM finance.board_prices
WHERE company_id = $1 AND product_id = $2 AND effective_at <= $3
ORDER BY effective_at DESC LIMIT 1";

const SHARE_BOARD_PRICE: &str =
    "SELECT id FROM finance.board_prices WHERE company_id = $1 AND id = $2 FOR SHARE";

const INSERT_PURCHASE: &str = "
INSERT INTO finance.purchases (id, company_id, producer_id, product_id, quantity, purchased_on, harvest_id, contract_id, status, version, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)";

const UPDATE_PURCHASE: &str = "
UPDATE finance.purchases SET status = $3, rejection_code = $6, version = version + 1
WHERE company_id = $1 AND id = $2 AND status = $4 AND version = $5";

const DELETE_SPOT: &str =
    "DELETE FROM finance.purchase_spot_prices WHERE company_id = $1 AND purchase_id = $2";

const INSERT_SPOT: &str = "
INSERT INTO finance.purchase_spot_prices (purchase_id, company_id, board_price_id, board_price, premium)
VALUES ($1, $2, $3, $4, $5)";

const DELETE_PURCHASE_ITEMS: &str =
    "DELETE FROM finance.purchase_items WHERE company_id = $1 AND purchase_id = $2";

const INSERT_PURCHASE_ITEM: &str = "
INSERT INTO finance.purchase_items (purchase_id, line, company_id, quantity, price_per_sack, board_price_id, value)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const INSERT_SALE: &str = "
INSERT INTO finance.sales (id, company_id, movement_id, source, ticket_id, buyer_id, product_id, quantity, sold_on,
                           occurred_at, harvest_id, price_per_sack, contract_id, status, version, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)";

const UPDATE_SALE: &str = "
UPDATE finance.sales SET buyer_id = $3, price_per_sack = $4, status = $5, version = version + 1
WHERE company_id = $1 AND id = $2 AND status = $6 AND version = $7";

const DELETE_SALE_ITEMS: &str =
    "DELETE FROM finance.sale_items WHERE company_id = $1 AND sale_id = $2";

const INSERT_SALE_ITEM: &str = "
INSERT INTO finance.sale_items (sale_id, line, company_id, quantity, price_per_sack, fixation_id, board_price_id, value)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const INSERT_WITHDRAWAL: &str = "
INSERT INTO finance.withdrawals (id, company_id, movement_id, ticket_id, producer_id, product_id, quantity, withdrawn_on, harvest_id, status, version, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)";

const UPDATE_WITHDRAWAL: &str = "
UPDATE finance.withdrawals SET status = $3, version = version + 1
WHERE company_id = $1 AND id = $2 AND status = $4 AND version = $5";

const DELETE_CHARGE: &str =
    "DELETE FROM finance.withdrawal_charges WHERE company_id = $1 AND withdrawal_id = $2";

const INSERT_CHARGE: &str = "
INSERT INTO finance.withdrawal_charges (withdrawal_id, company_id, fee_per_sack, value)
VALUES ($1, $2, $3, $4)";

const INSERT_INPUT_PURCHASE: &str = "
INSERT INTO finance.input_purchases (id, company_id, supplier_id, invoice_number, purchased_on, category_id, status, created_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)";

const UPDATE_INPUT_PURCHASE: &str = "
UPDATE finance.input_purchases SET status = $3 WHERE company_id = $1 AND id = $2 AND status = $4";

const INSERT_INPUT_PURCHASE_ITEM: &str = "
INSERT INTO finance.input_purchase_items (input_purchase_id, line, company_id, product_id, quantity, cost)
VALUES ($1, $2, $3, $4, $5, $6)";

const INSERT_FREIGHT: &str = "
INSERT INTO finance.freights (id, company_id, ticket_id, carrier_id, terms, company_pays, informed_value, version, created_at, deleted_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)";

const UPDATE_FREIGHT: &str = "
UPDATE finance.freights
SET carrier_id = $3, terms = $4, company_pays = $5, informed_value = $6, deleted_at = $7,
    version = version + 1
WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL AND version = $8";

const DELETE_FREIGHT_PAYMENT: &str =
    "DELETE FROM finance.freight_payments WHERE company_id = $1 AND freight_id = $2";

const INSERT_FREIGHT_PAYMENT: &str = "
INSERT INTO finance.freight_payments (freight_id, company_id, method, rate, measure, value, due_on)
VALUES ($1, $2, $3, $4, $5, $6, $7)";

const SHARE_CATEGORY: &str = "
SELECT id FROM finance.categories WHERE company_id = $1 AND id = $2 AND deleted_at IS NULL FOR SHARE";

pub(crate) struct PgOperationWriter {
    pool: PgPool,
}

impl PgOperationWriter {
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn guarded(
    conn: &mut PgConnection,
    query: sqlx::query::Query<'_, sqlx::Postgres, sqlx::postgres::PgArguments>,
    what: &str,
) -> Result<(), RepositoryError> {
    if query.execute(&mut *conn).await?.rows_affected() == 0 {
        return Err(stale(what));
    }
    Ok(())
}

async fn share(
    conn: &mut PgConnection,
    sql: &'static str,
    company_id: Uuid,
    id: Uuid,
) -> Result<bool, RepositoryError> {
    let found: Option<Uuid> = sqlx::query_scalar(sql)
        .bind(company_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(found.is_some())
}

async fn settings_unchanged(
    conn: &mut PgConnection,
    read: &Settings,
) -> Result<bool, RepositoryError> {
    let current: Option<(i64, Option<i64>)> = sqlx::query_as(LOCK_SETTINGS)
        .bind(read.company_id())
        .fetch_optional(&mut *conn)
        .await?;
    Ok(current
        == Some((
            read.withdrawal_markup_per_sack(),
            read.drying_cleaning_fee_per_sack(),
        )))
}

async fn exists(
    conn: &mut PgConnection,
    query: sqlx::query::QueryScalar<'_, sqlx::Postgres, bool, sqlx::postgres::PgArguments>,
) -> Result<bool, RepositoryError> {
    Ok(query.fetch_one(&mut *conn).await?)
}

async fn pricing_still_holds(
    conn: &mut PgConnection,
    changes: &Changes,
) -> Result<bool, RepositoryError> {
    if let Some(settings) = &changes.settings
        && settings.drying_cleaning_fee_per_sack().is_some()
        && exists(
            conn,
            sqlx::query_scalar(PENDING_WITHDRAWAL).bind(settings.company_id()),
        )
        .await?
    {
        return Ok(false);
    }
    if let Some(board_price) = &changes.board_price
        && exists(
            conn,
            sqlx::query_scalar(SALE_WAITING)
                .bind(board_price.company_id())
                .bind(board_price.product_id())
                .bind(board_price.effective_at()),
        )
        .await?
    {
        return Ok(false);
    }
    for write in &changes.sales {
        let Write::Insert(sale) = write else {
            continue;
        };
        if sale.source() != SaleSource::Transfer || sale.contract_id().is_some() {
            continue;
        }
        let in_effect: Option<Uuid> = sqlx::query_scalar(BOARD_PRICE_IN_EFFECT)
            .bind(sale.company_id())
            .bind(sale.product_id())
            .bind(sale.occurred_at())
            .fetch_optional(&mut *conn)
            .await?;
        if in_effect != sale.items().first().and_then(|i| i.board_price_id) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn titles_in_lock_order(titles: &[TitleChange]) -> Vec<&TitleChange> {
    let mut ordered: Vec<&TitleChange> = titles.iter().collect();
    ordered.sort_by_key(|change| match change {
        TitleChange::Insert(_) => (true, Uuid::nil()),
        TitleChange::Update(title) | TitleChange::Remove(title) => (false, title.id()),
    });
    ordered
}

async fn write_settings(
    conn: &mut PgConnection,
    settings: &Settings,
) -> Result<(), RepositoryError> {
    sqlx::query(UPSERT_SETTINGS)
        .bind(settings.company_id())
        .bind(settings.withdrawal_markup_per_sack())
        .bind(settings.drying_cleaning_fee_per_sack())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn insert_board_price(
    conn: &mut PgConnection,
    board_price: &BoardPrice,
) -> Result<(), RepositoryError> {
    sqlx::query(INSERT_BOARD_PRICE)
        .bind(board_price.id())
        .bind(board_price.company_id())
        .bind(board_price.product_id())
        .bind(board_price.effective_at())
        .bind(board_price.price_per_sack())
        .bind(board_price.created_at())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn board_prices_live(
    conn: &mut PgConnection,
    company_id: Uuid,
    mut ids: Vec<Uuid>,
) -> Result<bool, RepositoryError> {
    ids.sort();
    ids.dedup();
    for id in ids {
        if !share(conn, SHARE_BOARD_PRICE, company_id, id).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

async fn write_purchase(
    conn: &mut PgConnection,
    write: &Write<Purchase, CommercialStatus>,
) -> Result<Option<Refusal>, RepositoryError> {
    let purchase = write.entity();
    let fresh = match write {
        Write::Insert(_) => true,
        Write::Update(_, expected) => *expected == CommercialStatus::Pending,
    };
    if fresh {
        let ids = purchase
            .spot_price()
            .map(|s| s.board_price_id())
            .into_iter()
            .chain(purchase.items().iter().filter_map(|i| i.board_price_id))
            .collect();
        if !board_prices_live(conn, purchase.company_id(), ids).await? {
            return Ok(Some(Refusal::BoardPriceNotFound));
        }
    }
    match write {
        Write::Insert(_) => {
            sqlx::query(INSERT_PURCHASE)
                .bind(purchase.id())
                .bind(purchase.company_id())
                .bind(purchase.producer_id())
                .bind(purchase.product_id())
                .bind(purchase.quantity())
                .bind(purchase.purchased_on())
                .bind(purchase.harvest_id())
                .bind(purchase.contract_id())
                .bind(purchase.status().as_str())
                .bind(purchase.version())
                .bind(purchase.created_at())
                .execute(&mut *conn)
                .await?;
        }
        Write::Update(_, expected) => {
            guarded(
                conn,
                sqlx::query(UPDATE_PURCHASE)
                    .bind(purchase.company_id())
                    .bind(purchase.id())
                    .bind(purchase.status().as_str())
                    .bind(expected.as_str())
                    .bind(purchase.version())
                    .bind(purchase.rejection_code()),
                "purchases_version",
            )
            .await?;
            if !fresh {
                return Ok(None);
            }
            sqlx::query(DELETE_SPOT)
                .bind(purchase.company_id())
                .bind(purchase.id())
                .execute(&mut *conn)
                .await?;
            sqlx::query(DELETE_PURCHASE_ITEMS)
                .bind(purchase.company_id())
                .bind(purchase.id())
                .execute(&mut *conn)
                .await?;
        }
    }
    if let Some(spot) = purchase.spot_price() {
        sqlx::query(INSERT_SPOT)
            .bind(purchase.id())
            .bind(purchase.company_id())
            .bind(spot.board_price_id())
            .bind(spot.board_price())
            .bind(spot.premium())
            .execute(&mut *conn)
            .await?;
    }
    for (index, item) in purchase.items().iter().enumerate() {
        sqlx::query(INSERT_PURCHASE_ITEM)
            .bind(purchase.id())
            .bind(index as i16 + 1)
            .bind(purchase.company_id())
            .bind(item.quantity)
            .bind(item.price_per_sack)
            .bind(item.board_price_id)
            .bind(item.value)
            .execute(&mut *conn)
            .await?;
    }
    Ok(None)
}

async fn write_sale(
    conn: &mut PgConnection,
    write: &Write<Sale, CommercialStatus>,
) -> Result<Option<Refusal>, RepositoryError> {
    let sale = write.entity();
    let fresh = match write {
        Write::Insert(_) => true,
        Write::Update(_, expected) => *expected == CommercialStatus::Pending,
    };
    if fresh {
        let ids = sale
            .items()
            .iter()
            .filter_map(|i| i.board_price_id)
            .collect();
        if !board_prices_live(conn, sale.company_id(), ids).await? {
            return Ok(Some(Refusal::BoardPriceNotFound));
        }
    }
    match write {
        Write::Insert(_) => {
            sqlx::query(INSERT_SALE)
                .bind(sale.id())
                .bind(sale.company_id())
                .bind(sale.movement_id())
                .bind(sale.source().as_str())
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
                .execute(&mut *conn)
                .await?;
        }
        Write::Update(_, expected) => {
            guarded(
                conn,
                sqlx::query(UPDATE_SALE)
                    .bind(sale.company_id())
                    .bind(sale.id())
                    .bind(sale.buyer_id())
                    .bind(sale.price_per_sack())
                    .bind(sale.status().as_str())
                    .bind(expected.as_str())
                    .bind(sale.version()),
                "sales_version",
            )
            .await?;
            if !fresh {
                return Ok(None);
            }
            sqlx::query(DELETE_SALE_ITEMS)
                .bind(sale.company_id())
                .bind(sale.id())
                .execute(&mut *conn)
                .await?;
        }
    }
    for (index, item) in sale.items().iter().enumerate() {
        sqlx::query(INSERT_SALE_ITEM)
            .bind(sale.id())
            .bind(index as i16 + 1)
            .bind(sale.company_id())
            .bind(item.quantity)
            .bind(item.price_per_sack)
            .bind(item.fixation_id)
            .bind(item.board_price_id)
            .bind(item.value)
            .execute(&mut *conn)
            .await?;
    }
    Ok(None)
}

async fn write_withdrawal(
    conn: &mut PgConnection,
    write: &Write<Withdrawal, CommercialStatus>,
) -> Result<(), RepositoryError> {
    let withdrawal = write.entity();
    match write {
        Write::Insert(_) => {
            sqlx::query(INSERT_WITHDRAWAL)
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
                .execute(&mut *conn)
                .await?;
        }
        Write::Update(_, expected) => {
            guarded(
                conn,
                sqlx::query(UPDATE_WITHDRAWAL)
                    .bind(withdrawal.company_id())
                    .bind(withdrawal.id())
                    .bind(withdrawal.status().as_str())
                    .bind(expected.as_str())
                    .bind(withdrawal.version()),
                "withdrawals_version",
            )
            .await?;
            sqlx::query(DELETE_CHARGE)
                .bind(withdrawal.company_id())
                .bind(withdrawal.id())
                .execute(&mut *conn)
                .await?;
        }
    }
    if let Some(charge) = withdrawal.charge() {
        sqlx::query(INSERT_CHARGE)
            .bind(withdrawal.id())
            .bind(withdrawal.company_id())
            .bind(charge.fee_per_sack())
            .bind(charge.value())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn write_input_purchase(
    conn: &mut PgConnection,
    write: &Write<InputPurchase, InputPurchaseStatus>,
) -> Result<Option<Refusal>, RepositoryError> {
    let purchase = write.entity();
    match write {
        Write::Insert(_) => {
            if !share(
                conn,
                SHARE_CATEGORY,
                purchase.company_id(),
                purchase.category_id(),
            )
            .await?
            {
                return Ok(Some(Refusal::CategoryNotFound));
            }
            sqlx::query(INSERT_INPUT_PURCHASE)
                .bind(purchase.id())
                .bind(purchase.company_id())
                .bind(purchase.supplier_id())
                .bind(purchase.invoice_number())
                .bind(purchase.purchased_on())
                .bind(purchase.category_id())
                .bind(purchase.status().as_str())
                .bind(purchase.created_at())
                .execute(&mut *conn)
                .await?;
            for (index, item) in purchase.items().iter().enumerate() {
                sqlx::query(INSERT_INPUT_PURCHASE_ITEM)
                    .bind(purchase.id())
                    .bind(index as i16 + 1)
                    .bind(purchase.company_id())
                    .bind(item.product_id())
                    .bind(item.quantity())
                    .bind(item.cost())
                    .execute(&mut *conn)
                    .await?;
            }
        }
        Write::Update(_, expected) => {
            guarded(
                conn,
                sqlx::query(UPDATE_INPUT_PURCHASE)
                    .bind(purchase.company_id())
                    .bind(purchase.id())
                    .bind(purchase.status().as_str())
                    .bind(expected.as_str()),
                "input_purchases_status",
            )
            .await?;
        }
    }
    Ok(None)
}

async fn write_freight(
    conn: &mut PgConnection,
    write: &Write<Freight, ()>,
) -> Result<(), RepositoryError> {
    let freight = write.entity();
    match write {
        Write::Insert(_) => {
            sqlx::query(INSERT_FREIGHT)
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
        }
        Write::Update(_, ()) => {
            guarded(
                conn,
                sqlx::query(UPDATE_FREIGHT)
                    .bind(freight.company_id())
                    .bind(freight.id())
                    .bind(freight.carrier_id())
                    .bind(freight.terms().as_str())
                    .bind(freight.company_pays())
                    .bind(freight.informed_value())
                    .bind(freight.deleted_at())
                    .bind(freight.version()),
                "freights_version",
            )
            .await?;
            sqlx::query(DELETE_FREIGHT_PAYMENT)
                .bind(freight.company_id())
                .bind(freight.id())
                .execute(&mut *conn)
                .await?;
        }
    }
    if let Some(payment) = freight.payment() {
        sqlx::query(INSERT_FREIGHT_PAYMENT)
            .bind(freight.id())
            .bind(freight.company_id())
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

#[async_trait]
impl OperationWriter for PgOperationWriter {
    async fn commit(&self, changes: Changes) -> Result<Outcome<bool>, RepositoryError> {
        if let Some(error) = changes.refusal() {
            return Err(error);
        }
        let mut tx = self.pool.begin().await?;
        if let Some(entry) = &changes.inbox
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(Outcome::Done(false));
        }
        if let Some(read) = &changes.settings_read
            && !settings_unchanged(&mut tx, read).await?
        {
            return Err(stale("settings"));
        }
        if let Some(settings) = &changes.settings {
            write_settings(&mut tx, settings).await?;
        }
        if let Some(board_price) = &changes.board_price {
            insert_board_price(&mut tx, board_price).await?;
        }
        for write in &changes.purchases {
            if let Some(refusal) = write_purchase(&mut tx, write).await? {
                return Ok(Outcome::Refused(refusal));
            }
        }
        for write in &changes.sales {
            if let Some(refusal) = write_sale(&mut tx, write).await? {
                return Ok(Outcome::Refused(refusal));
            }
        }
        for write in &changes.withdrawals {
            write_withdrawal(&mut tx, write).await?;
        }
        for write in &changes.input_purchases {
            if let Some(refusal) = write_input_purchase(&mut tx, write).await? {
                return Ok(Outcome::Refused(refusal));
            }
        }
        for write in &changes.freights {
            write_freight(&mut tx, write).await?;
        }
        if !pricing_still_holds(&mut tx, &changes).await? {
            return Err(stale("pricing"));
        }
        let transactions: Vec<_> = changes.settlements.iter().map(|(_, t)| t).collect();
        if let Some(refusal) = check_transactions(&mut tx, &transactions).await? {
            return Ok(Outcome::Refused(refusal));
        }
        for change in titles_in_lock_order(&changes.titles) {
            if let Some(refusal) = write_title(&mut tx, change).await? {
                return Ok(Outcome::Refused(refusal));
            }
        }
        for (settlement, transaction) in &changes.settlements {
            insert_settlement(&mut tx, settlement).await?;
            insert_transaction(&mut tx, transaction).await?;
        }
        record(&mut tx, &changes.actions, &changes.events).await?;
        tx.commit().await?;
        Ok(Outcome::Done(true))
    }
}
