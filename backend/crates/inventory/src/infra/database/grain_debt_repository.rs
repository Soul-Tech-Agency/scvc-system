use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::idempotency::{self, Attempt, Stored};
use shared_kernel::{Page, PageRequest, RepositoryError, inbox, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::movement_repository::{closed_month, lock_references, stage};
use super::queries::find_negative_partner_balances;
use super::write_idempotency::{self, WRITE_IDEMPOTENCY};
use super::{INBOX, corrupt};
use crate::application::ports::closed_months::ClosedMonths;
#[cfg(test)]
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::grain_debt_repository::{
    ChargeOutcome, GrainDebtHistoryFilter, GrainDebtRepository, OpenDebt, OpenDebtFilter,
    PartnerBalance, ProductDebtTotals, RecordForgotten,
};
use crate::application::repositories::traits::movement_repository::{
    Confirmation, RecordMovements, Registration, Shortfall,
};
use crate::enterprise::entities::grain_debt_action::{
    GrainDebtAction, GrainDebtActionRecord, GrainDebtActionReversal,
};
use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::grain_debt_reason::FORGOTTEN_REASON;

/// The table keeps only a waiver's reversal reason; a charge's is on its reversal movement.
macro_rules! select_actions {
    () => {
        "SELECT a.id, a.kind, a.owner_id, a.product_id, a.harvest_id,
                a.from_harvest_id, a.quantity, a.price_per_sack, a.due_on,
                a.reference_board_price_id, a.reference_price_per_sack, a.reason,
                a.movement_id, a.created_by, a.created_at, a.reversal_movement_id,
                a.reversed_by, a.reversed_at,
                COALESCE(a.reversal_reason,
                         (SELECT r.reason FROM inventory.movements r
                          WHERE r.id = a.reversal_movement_id
                            AND r.company_id = a.company_id)) AS reversal_reason"
    };
}

macro_rules! filter_actions {
    () => {
        " FROM inventory.grain_debt_actions a
          WHERE a.company_id = $1
            AND ($2::timestamptz IS NULL OR a.created_at >= $2)
            AND ($3::timestamptz IS NULL OR a.created_at <= $3)
            AND ($4::uuid IS NULL OR a.product_id = $4)
            AND ($5::uuid IS NULL OR a.owner_id = $5)
            AND ($6::text IS NULL OR a.kind = $6)"
    };
}

#[derive(sqlx::FromRow)]
struct ActionRow {
    id: Uuid,
    kind: String,
    owner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from_harvest_id: Option<Uuid>,
    quantity: i64,
    price_per_sack: Option<i64>,
    due_on: Option<NaiveDate>,
    reference_board_price_id: Option<Uuid>,
    reference_price_per_sack: Option<i64>,
    reason: Option<String>,
    movement_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversal_movement_id: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

impl ActionRow {
    fn into_action(self) -> Result<GrainDebtAction, RepositoryError> {
        let reversal = match (
            self.reversal_movement_id,
            self.reversed_by,
            self.reversed_at,
        ) {
            (Some(movement_id), Some(reversed_by), Some(reversed_at)) => {
                Some(GrainDebtActionReversal {
                    movement_id,
                    reversed_by,
                    reversed_at,
                    reason: self.reversal_reason,
                })
            }
            _ => None,
        };
        GrainDebtAction::restore(GrainDebtActionRecord {
            id: self.id,
            kind: self.kind.parse().map_err(corrupt)?,
            owner_id: self.owner_id,
            product_id: self.product_id,
            harvest_id: self.harvest_id,
            from_harvest_id: self.from_harvest_id,
            quantity: self.quantity,
            price_per_sack: self.price_per_sack,
            due_on: self.due_on,
            reference_board_price_id: self.reference_board_price_id,
            reference_price_per_sack: self.reference_price_per_sack,
            reason: self.reason,
            movement_id: self.movement_id,
            created_by: self.created_by,
            created_at: self.created_at,
            reversal,
        })
        .map_err(corrupt)
    }
}

pub struct PgGrainDebtRepository {
    pool: PgPool,
    closed_months: Arc<dyn ClosedMonths>,
}

impl PgGrainDebtRepository {
    pub fn new(pool: PgPool, closed_months: Arc<dyn ClosedMonths>) -> Self {
        Self {
            pool,
            closed_months,
        }
    }

    #[cfg(test)]
    pub fn with_open_months(pool: PgPool) -> Self {
        Self::new(pool, Arc::new(FakeClosedMonths::default()))
    }
}

async fn insert_action(
    conn: &mut PgConnection,
    company_id: Uuid,
    action: &GrainDebtAction,
) -> Result<(), RepositoryError> {
    let reference = action.reference();
    sqlx::query(
        "INSERT INTO inventory.grain_debt_actions
           (id, company_id, kind, owner_id, product_id, harvest_id, from_harvest_id, quantity,
            price_per_sack, due_on, reference_board_price_id, reference_price_per_sack, reason,
            movement_id, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
    )
    .bind(action.id())
    .bind(company_id)
    .bind(action.kind().as_str())
    .bind(action.owner_id())
    .bind(action.product_id())
    .bind(action.harvest_id())
    .bind(action.source_harvest_id())
    .bind(action.quantity())
    .bind(action.price_per_sack())
    .bind(action.due_on())
    .bind(reference.board_price_id)
    .bind(reference.price_per_sack)
    .bind(action.reason())
    .bind(action.movement_id())
    .bind(action.created_by())
    .bind(action.created_at())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn is_residue(
    conn: &mut PgConnection,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<bool, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT p.is_residue OR EXISTS (
           SELECT 1 FROM inventory.products g
           WHERE g.company_id = p.company_id AND g.residue_product_id = p.id)
         FROM inventory.products p
         WHERE p.company_id = $1 AND p.id = $2",
    )
    .bind(company_id)
    .bind(product_id)
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or(false))
}

#[async_trait]
impl GrainDebtRepository for PgGrainDebtRepository {
    async fn charge(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        attempt: Option<&Attempt>,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError> {
        let company_id = movement.company_id();
        let mut tx = self.pool.begin().await?;
        if let Some(attempt) = attempt {
            idempotency::claim(&mut tx, WRITE_IDEMPOTENCY, attempt, action.id()).await?;
        }
        let movements = std::slice::from_ref(movement);
        let closed = closed_month(&mut tx, movements, self.closed_months.as_ref(), None).await?;
        if let Some(closed) = closed {
            return Ok(ChargeOutcome::PeriodClosed(closed));
        }
        if let Err(entity) = lock_references(&mut tx, movements).await? {
            return Ok(ChargeOutcome::Unavailable(entity));
        }
        let residue = is_residue(&mut tx, company_id, action.product_id()).await?;
        if residue && action.kind() == GrainDebtActionKind::Charge {
            return Ok(ChargeOutcome::Residue);
        }
        let locked: Vec<(Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT owner_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND harvest_id IS NOT DISTINCT FROM $3
               AND (owner_id IS NULL OR owner_id = $4)
             ORDER BY company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST
             FOR UPDATE",
        )
        .bind(company_id)
        .bind(action.product_id())
        .bind(action.harvest_id())
        .bind(action.owner_id())
        .fetch_all(&mut *tx)
        .await?;
        let quantity_of = |owner: Option<Uuid>| {
            locked
                .iter()
                .find(|(locked_owner, _)| *locked_owner == owner)
                .map(|(_, quantity)| *quantity)
        };
        let Some(open_quantity) = quantity_of(Some(action.owner_id()))
            .filter(|quantity| *quantity < 0)
            .map(|quantity| -quantity)
        else {
            return Ok(ChargeOutcome::DebtNotFound);
        };
        if open_quantity != expected_open_quantity {
            return Ok(ChargeOutcome::DebtChanged);
        }
        if action.quantity() > open_quantity {
            return Ok(ChargeOutcome::DebtExceeded { open_quantity });
        }
        let own = quantity_of(None).unwrap_or_default();
        if residue && own < action.quantity() {
            return Ok(ChargeOutcome::InsufficientStock(Shortfall {
                index: 0,
                line: 0,
                company_id,
                product_id: action.product_id(),
                owner_id: None,
                harvest_id: action.harvest_id(),
                current: own,
                resulting: own.saturating_sub(action.quantity()),
            }));
        }
        let (settled, negatives, _) = match stage(
            &mut tx,
            movements,
            records,
            Confirmation::AsSent,
            self.closed_months.as_ref(),
            None,
        )
        .await?
        {
            Ok(staged) => staged,
            Err(Registration::InsufficientStock(shortfall))
            | Err(Registration::NegativeUnconfirmed(shortfall)) => {
                return Ok(ChargeOutcome::InsufficientStock(shortfall));
            }
            Err(Registration::Overflow(_, line)) => return Ok(ChargeOutcome::Overflow(line)),
            Err(Registration::Unavailable(entity)) => {
                return Ok(ChargeOutcome::Unavailable(entity));
            }
            Err(Registration::PeriodClosed(closed)) => {
                return Ok(ChargeOutcome::PeriodClosed(closed));
            }
            Err(Registration::Registered(..)) | Err(Registration::AlreadyProcessed) => {
                return Err(RepositoryError::Unexpected(
                    "a staged charge reported an unexpected registration".into(),
                ));
            }
        };
        let partner_after: i64 = sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id = $3
               AND harvest_id IS NOT DISTINCT FROM $4",
        )
        .bind(company_id)
        .bind(action.product_id())
        .bind(action.owner_id())
        .bind(action.harvest_id())
        .fetch_one(&mut *tx)
        .await?;
        if partner_after > 0 {
            return Ok(ChargeOutcome::DebtExceeded { open_quantity });
        }
        insert_action(&mut tx, company_id, action).await?;
        tx.commit().await?;
        let movement = settled.into_iter().next().ok_or_else(|| {
            RepositoryError::Unexpected("the staged charge registered no movement".into())
        })?;
        Ok(ChargeOutcome::Charged(
            Box::new(movement),
            negatives.into_iter().next().map(Box::new),
        ))
    }

    async fn positive_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<PartnerBalance>, RepositoryError> {
        let rows: Vec<(Uuid, Uuid, Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT product_id, owner_id, harvest_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND owner_id = ANY($2) AND quantity > 0",
        )
        .bind(company_id)
        .bind(owner_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(product_id, owner_id, harvest_id, quantity)| PartnerBalance {
                    product_id,
                    owner_id,
                    harvest_id,
                    quantity,
                },
            )
            .collect())
    }

    async fn offset(
        &self,
        action: &GrainDebtAction,
        movement: &Movement,
        expected_open_quantity: i64,
        records: RecordMovements<'_>,
    ) -> Result<ChargeOutcome, RepositoryError> {
        let company_id = movement.company_id();
        let mut tx = self.pool.begin().await?;
        let movements = std::slice::from_ref(movement);
        let closed = closed_month(&mut tx, movements, self.closed_months.as_ref(), None).await?;
        if let Some(closed) = closed {
            return Ok(ChargeOutcome::PeriodClosed(closed));
        }
        if let Err(entity) = lock_references(&mut tx, movements).await? {
            return Ok(ChargeOutcome::Unavailable(entity));
        }
        let locked: Vec<(Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT harvest_id, quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id = $3
               AND (harvest_id IS NOT DISTINCT FROM $4 OR harvest_id IS NOT DISTINCT FROM $5)
             ORDER BY company_id, product_id, owner_id NULLS FIRST, harvest_id NULLS FIRST
             FOR UPDATE",
        )
        .bind(company_id)
        .bind(action.product_id())
        .bind(action.owner_id())
        .bind(action.harvest_id())
        .bind(action.source_harvest_id())
        .fetch_all(&mut *tx)
        .await?;
        let quantity_of = |harvest_id: Option<Uuid>| {
            locked
                .iter()
                .find(|(locked_harvest, _)| *locked_harvest == harvest_id)
                .map(|(_, quantity)| *quantity)
                .unwrap_or_default()
        };
        let debt = quantity_of(action.harvest_id());
        if debt >= 0 {
            return Ok(ChargeOutcome::DebtNotFound);
        }
        let open_quantity = -debt;
        if open_quantity != expected_open_quantity {
            return Ok(ChargeOutcome::DebtChanged);
        }
        if action.quantity() > open_quantity {
            return Ok(ChargeOutcome::DebtExceeded { open_quantity });
        }
        let source = quantity_of(action.source_harvest_id());
        if source < action.quantity() {
            return Ok(ChargeOutcome::InsufficientStock(Shortfall {
                index: 0,
                line: 0,
                company_id,
                product_id: action.product_id(),
                owner_id: Some(action.owner_id()),
                harvest_id: action.source_harvest_id(),
                current: source,
                resulting: source - action.quantity(),
            }));
        }
        let settled = match stage(
            &mut tx,
            movements,
            records,
            Confirmation::AsSent,
            self.closed_months.as_ref(),
            None,
        )
        .await?
        {
            Ok((settled, _, _)) => settled,
            Err(Registration::InsufficientStock(shortfall))
            | Err(Registration::NegativeUnconfirmed(shortfall)) => {
                return Ok(ChargeOutcome::InsufficientStock(shortfall));
            }
            Err(Registration::Overflow(_, line)) => return Ok(ChargeOutcome::Overflow(line)),
            Err(Registration::Unavailable(entity)) => {
                return Ok(ChargeOutcome::Unavailable(entity));
            }
            Err(Registration::PeriodClosed(closed)) => {
                return Ok(ChargeOutcome::PeriodClosed(closed));
            }
            Err(Registration::Registered(..)) | Err(Registration::AlreadyProcessed) => {
                return Err(RepositoryError::Unexpected(
                    "a staged offset reported an unexpected registration".into(),
                ));
            }
        };
        insert_action(&mut tx, company_id, action).await?;
        tx.commit().await?;
        let movement = settled.into_iter().next().ok_or_else(|| {
            RepositoryError::Unexpected("the staged offset registered no movement".into())
        })?;
        Ok(ChargeOutcome::Charged(Box::new(movement), None))
    }

    async fn forget_waiver_reasons(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        entry: &InboxEntry,
        record: RecordForgotten<'_>,
    ) -> Result<Option<u64>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        sqlx::query("SELECT inventory.authorize_partner_anonymization($1, $2)")
            .bind(company_id)
            .bind(partner_id)
            .execute(&mut *tx)
            .await?;
        let waivers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory.grain_debt_actions
             WHERE company_id = $1 AND owner_id = $2 AND kind = 'waive'
             ORDER BY id
             FOR UPDATE",
        )
        .bind(company_id)
        .bind(partner_id)
        .fetch_all(&mut *tx)
        .await?;
        let changed = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reason = $4,
                 reversal_reason = CASE WHEN reversal_reason IS NOT NULL THEN $4 END
             WHERE company_id = $1 AND owner_id = $2 AND kind = 'waive' AND id = ANY($3)
               AND (reason <> $4 OR reversal_reason <> $4)",
        )
        .bind(company_id)
        .bind(partner_id)
        .bind(&waivers)
        .bind(FORGOTTEN_REASON)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed > 0 {
            outbox::enqueue(&mut tx, &record(changed), &[]).await?;
        }
        tx.commit().await?;
        Ok(Some(changed))
    }

    async fn find_attempt(&self, attempt: &Attempt) -> Result<Option<Stored>, RepositoryError> {
        write_idempotency::find(&self.pool, attempt).await
    }

    async fn find_action(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<GrainDebtAction>, RepositoryError> {
        sqlx::query_as::<_, ActionRow>(concat!(
            select_actions!(),
            " FROM inventory.grain_debt_actions a WHERE a.company_id = $1 AND a.id = $2"
        ))
        .bind(company_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(ActionRow::into_action)
        .transpose()
    }

    async fn open_debts(
        &self,
        company_id: Uuid,
        filter: &OpenDebtFilter,
    ) -> Result<Vec<OpenDebt>, RepositoryError> {
        let owners = filter.owner_id.map(|id| vec![id]);
        Ok(
            find_negative_partner_balances(&self.pool, company_id, owners.as_deref())
                .await?
                .into_iter()
                .filter(|balance| {
                    filter.product_id.is_none_or(|id| id == balance.product_id)
                        && filter
                            .harvest_id
                            .is_none_or(|id| Some(id) == balance.harvest_id)
                })
                .map(|balance| OpenDebt {
                    product_id: balance.product_id,
                    owner_id: balance.owner_id,
                    harvest_id: balance.harvest_id,
                    open_quantity: -balance.quantity,
                })
                .collect(),
        )
    }

    async fn residue_product_ids(
        &self,
        company_id: Uuid,
        product_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let found: Vec<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM inventory.products p
             WHERE p.company_id = $1 AND p.id = ANY($2)
               AND (p.is_residue OR EXISTS (
                 SELECT 1 FROM inventory.products g
                 WHERE g.company_id = p.company_id AND g.residue_product_id = p.id))",
        )
        .bind(company_id)
        .bind(product_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(found.into_iter().collect())
    }

    async fn totals(&self, company_id: Uuid) -> Result<Vec<ProductDebtTotals>, RepositoryError> {
        let rows: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT b.product_id,
                    COALESCE(sum(-b.quantity) FILTER (
                      WHERE b.owner_id IS NOT NULL AND b.quantity < 0), 0)::bigint,
                    sum(b.quantity)::bigint
             FROM inventory.stock_balances b
             WHERE b.company_id = $1
             GROUP BY b.product_id
             HAVING bool_or(b.owner_id IS NOT NULL AND b.quantity < 0)
             ORDER BY b.product_id",
        )
        .bind(company_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(product_id, open_quantity, system_total_quantity)| ProductDebtTotals {
                    product_id,
                    open_quantity,
                    system_total_quantity,
                },
            )
            .collect())
    }

    async fn history(
        &self,
        company_id: Uuid,
        filter: &GrainDebtHistoryFilter,
        page: &PageRequest,
    ) -> Result<Page<GrainDebtAction>, RepositoryError> {
        let kind = filter.kind.map(|kind| kind.as_str());
        let total: i64 = sqlx::query_scalar(concat!("SELECT count(*)", filter_actions!()))
            .bind(company_id)
            .bind(filter.period.from())
            .bind(filter.period.to())
            .bind(filter.product_id)
            .bind(filter.owner_id)
            .bind(kind)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<ActionRow> = sqlx::query_as(concat!(
            select_actions!(),
            filter_actions!(),
            " ORDER BY a.created_at DESC, a.id DESC LIMIT $7 OFFSET $8"
        ))
        .bind(company_id)
        .bind(filter.period.from())
        .bind(filter.period.to())
        .bind(filter.product_id)
        .bind(filter.owner_id)
        .bind(kind)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        Ok(Page {
            items: rows
                .into_iter()
                .map(ActionRow::into_action)
                .collect::<Result<_, _>>()?,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    mod guard;

    use chrono::Duration;
    use shared_kernel::UseCaseError;
    use shared_kernel::value_objects::{MovementKind, TransferPurpose};

    use super::*;
    use crate::application::ports::fakes::harvest_closing_directory::FakeHarvestClosingDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::fakes::undo_check::FakeUndoCheck;
    use crate::application::ports::undo_check::{UnappliedCharge, UndoAccounts};
    use crate::application::repositories::traits::company_stock_repository::{
        CompanyStockCounts, CompanyStockRepository,
    };
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::{
        MovementRecords, MovementRepository, NegativeBalance,
    };
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{inbox, owner, soybean, soybean_harvest, urea};
    use crate::application::usecases::movement::reverse::{
        ReverseMovementRequest, ReverseMovementUseCase,
    };
    use crate::enterprise::entities::grain_debt_action::{
        BoardPriceReference, ChargeDraft, OffsetDraft,
    };
    use crate::enterprise::entities::harvest::Harvest;
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::enterprise::value_objects::period::Period;
    use crate::infra::database::company_stock_repository::PgCompanyStockRepository;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate};

    struct Stock {
        company_id: Uuid,
        soybean: Product,
        urea: Product,
        harvest: Harvest,
    }

    async fn stock(pool: &PgPool) -> Stock {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let (soybean, urea) = (soybean(company_id), urea(company_id));
        let products = PgProductRepository::new(pool.clone());
        for product in [&soybean, &urea] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(company_id);
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        Stock {
            company_id,
            soybean,
            urea,
            harvest,
        }
    }

    async fn balance(
        pool: &PgPool,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) {
        sqlx::query(
            "INSERT INTO inventory.stock_balances
               (company_id, product_id, owner_id, harvest_id, quantity, value)
             VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind(company_id)
        .bind(product_id)
        .bind(owner_id)
        .bind(harvest_id)
        .bind(quantity)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn movement(pool: &PgPool, company_id: Uuid, purpose: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, transfer_purpose, occurred_at, created_at)
             VALUES ($1, $2, 'transfer', 'grain_debt', $3, $4, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(purpose)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    struct Row {
        kind: &'static str,
        company_id: Uuid,
        owner_id: Uuid,
        product_id: Uuid,
        harvest_id: Option<Uuid>,
        from_harvest_id: Option<Uuid>,
        price_per_sack: Option<i64>,
        reason: Option<String>,
        reference_price_per_sack: Option<i64>,
        reference_board_price_id: Option<Uuid>,
        created_at: DateTime<Utc>,
    }

    fn row(stock: &Stock, kind: &'static str, owner_id: Uuid) -> Row {
        Row {
            kind,
            company_id: stock.company_id,
            owner_id,
            product_id: stock.soybean.id(),
            harvest_id: Some(stock.harvest.id()),
            from_harvest_id: None,
            price_per_sack: (kind == "charge").then_some(6_000),
            reason: (kind == "waive").then(|| "Acordo com o produtor".to_string()),
            reference_price_per_sack: None,
            reference_board_price_id: None,
            created_at: Utc::now(),
        }
    }

    async fn insert(pool: &PgPool, row: Row) -> Result<Uuid, sqlx::Error> {
        let id = Uuid::now_v7();
        let purpose = match row.kind {
            "charge" => "sale",
            "waive" => "debt_waived",
            _ => "correction",
        };
        let movement_id = movement(pool, row.company_id, purpose).await;
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, harvest_id, from_harvest_id, quantity,
                price_per_sack, reference_price_per_sack, reason, movement_id, created_by,
                created_at, reference_board_price_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 6000000, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(row.company_id)
        .bind(row.kind)
        .bind(row.owner_id)
        .bind(row.product_id)
        .bind(row.harvest_id)
        .bind(row.from_harvest_id)
        .bind(row.price_per_sack)
        .bind(row.reference_price_per_sack)
        .bind(row.reason)
        .bind(movement_id)
        .bind(Uuid::now_v7())
        .bind(row.created_at)
        .bind(row.reference_board_price_id)
        .execute(pool)
        .await?;
        Ok(id)
    }

    fn check_violation(result: Result<Uuid, sqlx::Error>) -> String {
        let error = result.unwrap_err();
        let database = error.as_database_error().unwrap();
        database.constraint().unwrap().to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn open_debts_are_the_partner_balances_below_zero_with_their_filters(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let (company, soy, urea, harvest) = (
            stock.company_id,
            stock.soybean.id(),
            stock.urea.id(),
            Some(stock.harvest.id()),
        );
        balance(&pool, company, soy, Some(ana), harvest, -600_000).await;
        balance(&pool, company, soy, Some(bruno), harvest, -400_000).await;
        balance(&pool, company, soy, Some(bruno), None, 900_000).await;
        balance(&pool, company, urea, Some(ana), None, -50_000).await;
        balance(&pool, company, soy, None, harvest, 1_000_000).await;
        balance(&pool, Uuid::now_v7(), soy, Some(ana), harvest, -7).await;
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());

        let all = repository
            .open_debts(company, &OpenDebtFilter::default())
            .await
            .unwrap();
        let of_ana = repository
            .open_debts(
                company,
                &OpenDebtFilter {
                    owner_id: Some(ana),
                    ..OpenDebtFilter::default()
                },
            )
            .await
            .unwrap();
        let in_harvest = repository
            .open_debts(
                company,
                &OpenDebtFilter {
                    product_id: Some(soy),
                    harvest_id: harvest,
                    ..OpenDebtFilter::default()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.len(), 3);
        assert!(all.contains(&OpenDebt {
            product_id: urea,
            owner_id: ana,
            harvest_id: None,
            open_quantity: 50_000,
        }));
        assert_eq!(of_ana.len(), 2);
        assert_eq!(in_harvest.len(), 2);
        assert!(
            repository
                .open_debts(Uuid::now_v7(), &OpenDebtFilter::default())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_residue_product_is_marked_or_is_some_grain_residue_product(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;
        sqlx::query("UPDATE inventory.products SET residue_product_id = $1 WHERE id = $2")
            .bind(stock.urea.id())
            .bind(stock.soybean.id())
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE inventory.products SET is_residue = true WHERE id = $1")
            .bind(other.id())
            .execute(&pool)
            .await
            .unwrap();
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());

        let found = repository
            .residue_product_ids(
                stock.company_id,
                &[stock.soybean.id(), stock.urea.id(), other.id()],
            )
            .await
            .unwrap();
        let marked = repository
            .residue_product_ids(other.company_id(), &[other.id()])
            .await
            .unwrap();

        assert_eq!(found, HashSet::from([stock.urea.id()]));
        assert_eq!(marked, HashSet::from([other.id()]));
    }

    async fn stock_in_other_company(pool: &PgPool) -> Product {
        let product = urea(Uuid::now_v7());
        PgProductRepository::new(pool.clone())
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        product
    }

    #[sqlx::test(migrations = false)]
    async fn a_residue_product_of_another_company_is_refused(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;

        let error =
            sqlx::query("UPDATE inventory.products SET residue_product_id = $1 WHERE id = $2")
                .bind(other.id())
                .bind(stock.soybean.id())
                .execute(&pool)
                .await
                .unwrap_err();
        let itself =
            sqlx::query("UPDATE inventory.products SET residue_product_id = id WHERE id = $1")
                .bind(stock.soybean.id())
                .execute(&pool)
                .await
                .unwrap_err();

        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("products_residue_product_fkey")
        );
        assert_eq!(
            itself.as_database_error().unwrap().constraint(),
            Some("products_residue_product_check")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn totals_leave_out_the_companys_own_negative_until_a_partner_owes_the_product(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let (company, soy) = (stock.company_id, stock.soybean.id());
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());
        balance(&pool, company, soy, None, None, -700_000).await;
        assert!(repository.totals(company).await.unwrap().is_empty());

        balance(&pool, company, soy, Some(Uuid::now_v7()), None, -100_000).await;

        assert_eq!(
            repository.totals(company).await.unwrap(),
            [ProductDebtTotals {
                product_id: soy,
                open_quantity: 100_000,
                system_total_quantity: -800_000,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn totals_count_every_balance_of_a_product_with_a_debt(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Some(Uuid::now_v7()), Some(Uuid::now_v7()));
        let (company, soy, urea, harvest) = (
            stock.company_id,
            stock.soybean.id(),
            stock.urea.id(),
            Some(stock.harvest.id()),
        );
        balance(&pool, company, soy, ana, harvest, -600_000).await;
        balance(&pool, company, soy, bruno, None, 900_000).await;
        balance(&pool, company, soy, None, harvest, 100_000).await;
        balance(&pool, company, urea, ana, None, 5_000).await;
        balance(&pool, Uuid::now_v7(), soy, ana, harvest, -7).await;
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());

        let totals = repository.totals(company).await.unwrap();

        assert_eq!(
            totals,
            [ProductDebtTotals {
                product_id: soy,
                open_quantity: 600_000,
                system_total_quantity: 400_000,
            }]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn history_lists_the_company_actions_newest_first_with_filters_and_reversal(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let charge = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(3),
                ..row(&stock, "charge", ana)
            },
        )
        .await
        .unwrap();
        let waive = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(2),
                reference_price_per_sack: Some(12_000),
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "waive", bruno)
            },
        )
        .await
        .unwrap();
        let offset = insert(
            &pool,
            Row {
                created_at: now - Duration::hours(1),
                from_harvest_id: None,
                ..row(&stock, "offset", ana)
            },
        )
        .await
        .unwrap();
        let reversal = movement(&pool, stock.company_id, "sale").await;
        let reverser = Uuid::now_v7();
        sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_by = $3, reversed_at = now(),
                 reversal_reason = 'Lançado por engano'
             WHERE id = $1",
        )
        .bind(waive)
        .bind(reversal)
        .bind(reverser)
        .execute(&pool)
        .await
        .unwrap();
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());
        let page = PageRequest::new(None, None).unwrap();

        let all = repository
            .history(stock.company_id, &GrainDebtHistoryFilter::default(), &page)
            .await
            .unwrap();
        let waivers = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter {
                    kind: Some(GrainDebtActionKind::Waive),
                    ..GrainDebtHistoryFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let of_ana_before = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter {
                    owner_id: Some(ana),
                    period: Period::new(None, Some(now - Duration::minutes(90))).unwrap(),
                    ..GrainDebtHistoryFilter::default()
                },
                &page,
            )
            .await
            .unwrap();
        let second_page = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter::default(),
                &PageRequest::new(Some(2), Some(2)).unwrap(),
            )
            .await
            .unwrap();
        let elsewhere = repository
            .history(Uuid::now_v7(), &GrainDebtHistoryFilter::default(), &page)
            .await
            .unwrap();

        assert_eq!(
            all.items
                .iter()
                .map(GrainDebtAction::id)
                .collect::<Vec<_>>(),
            [offset, waive, charge]
        );
        assert_eq!(all.total, 3);
        let waived = &waivers.items[0];
        assert_eq!(waived.reason(), Some("Acordo com o produtor"));
        assert_eq!(waived.reference().price_per_sack, Some(12_000));
        let reversed = waived.reversal().unwrap();
        assert_eq!(
            (
                reversed.movement_id,
                reversed.reversed_by,
                reversed.reason.as_deref()
            ),
            (reversal, reverser, Some("Lançado por engano"))
        );
        assert_eq!(
            of_ana_before
                .items
                .iter()
                .map(GrainDebtAction::id)
                .collect::<Vec<_>>(),
            [charge]
        );
        assert_eq!((second_page.items.len(), second_page.total), (1, 3));
        assert_eq!(second_page.items[0].id(), charge);
        assert_eq!(elsewhere.total, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_waiver_reason_is_refused_under_10_characters_after_the_trim_over_10000_or_with_a_control_character(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();
        let with = |reason: &str| Row {
            reason: Some(reason.to_string()),
            ..row(&stock, "waive", owner)
        };

        for reason in [
            "\u{00a0}  curto   \u{3000}",
            &"a".repeat(10_001),
            "Motivo com\u{0007} sino",
            "Motivo com\u{200b} invisível",
        ] {
            assert_eq!(
                check_violation(insert(&pool, with(reason)).await),
                "grain_debt_actions_reason_check"
            );
        }
        assert!(
            insert(&pool, with("Removido a pedido do titular"))
                .await
                .is_ok()
        );
        assert!(insert(&pool, with(&"a".repeat(200))).await.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_is_refused_when_its_columns_do_not_fit_its_kind(pool: PgPool) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();

        let charge_without_price = Row {
            price_per_sack: None,
            ..row(&stock, "charge", owner)
        };
        let waive_without_reason = Row {
            reason: None,
            ..row(&stock, "waive", owner)
        };
        let offset_from_the_same_harvest = Row {
            from_harvest_id: Some(stock.harvest.id()),
            ..row(&stock, "offset", owner)
        };
        let offset_with_a_price = Row {
            price_per_sack: Some(1),
            ..row(&stock, "offset", owner)
        };
        let shareholder_charge = Row {
            price_per_sack: Some(6_000),
            ..row(&stock, "shareholder_charge", owner)
        };

        assert_eq!(
            check_violation(insert(&pool, charge_without_price).await),
            "gda_charge_shape"
        );
        assert_eq!(
            check_violation(insert(&pool, waive_without_reason).await),
            "gda_waive_shape"
        );
        assert_eq!(
            check_violation(insert(&pool, offset_from_the_same_harvest).await),
            "gda_offset_shape"
        );
        assert!(matches!(
            check_violation(insert(&pool, offset_with_a_price).await).as_str(),
            "gda_offset_shape" | "gda_price_only_charge"
        ));
        assert_eq!(
            check_violation(insert(&pool, shareholder_charge).await),
            "grain_debt_actions_kind_check"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_reference_board_price_is_recorded_as_a_pair(pool: PgPool) {
        let stock = stock(&pool).await;
        let owner = Uuid::now_v7();

        let price_only = insert(
            &pool,
            Row {
                reference_price_per_sack: Some(12_000),
                ..row(&stock, "charge", owner)
            },
        )
        .await;
        let id_only = insert(
            &pool,
            Row {
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "waive", owner)
            },
        )
        .await;
        let both = insert(
            &pool,
            Row {
                reference_price_per_sack: Some(12_000),
                reference_board_price_id: Some(Uuid::now_v7()),
                ..row(&stock, "charge", owner)
            },
        )
        .await;

        assert_eq!(
            check_violation(price_only),
            "grain_debt_actions_reference_pair_check"
        );
        assert_eq!(
            check_violation(id_only),
            "grain_debt_actions_reference_pair_check"
        );
        assert!(both.is_ok());
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_product_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;

        let result = insert(
            &pool,
            Row {
                product_id: other.id(),
                harvest_id: None,
                ..row(&stock, "charge", Uuid::now_v7())
            },
        )
        .await;

        assert_eq!(check_violation(result), "grain_debt_actions_product_fkey");
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_harvest_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = soybean_harvest(Uuid::now_v7());
        PgHarvestRepository::new(pool.clone())
            .register(&other, &action(other.id()))
            .await
            .unwrap();

        let debt_harvest = insert(
            &pool,
            Row {
                harvest_id: Some(other.id()),
                ..row(&stock, "charge", Uuid::now_v7())
            },
        )
        .await;
        let source_harvest = insert(
            &pool,
            Row {
                from_harvest_id: Some(other.id()),
                ..row(&stock, "offset", Uuid::now_v7())
            },
        )
        .await;

        assert_eq!(
            check_violation(debt_harvest),
            "grain_debt_actions_harvest_fkey"
        );
        assert_eq!(
            check_violation(source_harvest),
            "grain_debt_actions_from_harvest_fkey"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_action_never_points_to_a_movement_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let foreign = movement(&pool, Uuid::now_v7(), "sale").await;
        let charge = insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();

        let error = sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, quantity, price_per_sack,
                movement_id, created_by, created_at)
             VALUES ($1, $2, 'charge', $3, $4, 1000, 6000, $5, $6, now())",
        )
        .bind(Uuid::now_v7())
        .bind(stock.company_id)
        .bind(Uuid::now_v7())
        .bind(stock.soybean.id())
        .bind(foreign)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();
        let reversal = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_by = $3, reversed_at = now()
             WHERE id = $1",
        )
        .bind(charge)
        .bind(foreign)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();

        assert_eq!(
            error.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_movement_fkey")
        );
        assert_eq!(
            reversal.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_reversal_movement_fkey")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_reversal_without_its_author_or_a_reason_on_a_charge_reversal_is_refused(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let charge = insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();
        let reversal = movement(&pool, stock.company_id, "sale").await;

        let without_author = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_at = now() WHERE id = $1",
        )
        .bind(charge)
        .bind(reversal)
        .execute(&pool)
        .await
        .unwrap_err();
        let with_reason = sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_at = now(), reversed_by = $3,
                 reversal_reason = 'Lançado por engano'
             WHERE id = $1",
        )
        .bind(charge)
        .bind(reversal)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();

        assert_eq!(
            without_author.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_guard")
        );
        assert_eq!(
            with_reason.as_database_error().unwrap().constraint(),
            Some("grain_debt_actions_guard")
        );
    }

    fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
        MovementRecords {
            actions: saved.iter().map(|movement| action(movement.id())).collect(),
            events: Vec::new(),
        }
    }

    fn line(
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) -> MovementLine {
        MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            harvest_id,
            quantity,
            LineCost::Known(0),
        )
    }

    fn draft(
        kind: MovementKind,
        origin: MovementOrigin,
        transfer_purpose: Option<TransferPurpose>,
        lines: Vec<MovementLine>,
    ) -> Movement {
        Movement::new(MovementDraft {
            company_id: lines[0].company_id(),
            kind,
            origin,
            transfer_purpose,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        })
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_grain_debt_and_residue_movements_are_stored_and_decoded(pool: PgPool) {
        let stock = stock(&pool).await;
        let harvest = Some(stock.harvest.id());
        let partner = Some(Uuid::now_v7());
        let movements = PgMovementRepository::with_open_months(pool.clone());
        let entry = draft(
            MovementKind::Entry,
            MovementOrigin::Manual,
            None,
            vec![line(&stock.soybean, None, harvest, 60_000)],
        );
        let action_id = Uuid::now_v7();
        let waived = draft(
            MovementKind::Transfer,
            MovementOrigin::GrainDebtAction(action_id),
            Some(TransferPurpose::DebtWaived),
            vec![
                line(&stock.soybean, None, harvest, -10_000),
                line(&stock.soybean, partner, harvest, 10_000),
            ],
        );
        let residue = draft(
            MovementKind::Entry,
            MovementOrigin::TicketResidue(Uuid::now_v7()),
            None,
            vec![line(&stock.urea, None, None, 3_000)],
        );
        for movement in [&entry, &waived, &residue] {
            movements
                .register(std::slice::from_ref(movement), None, &records)
                .await
                .unwrap();
        }

        let found = movements
            .find_by_id(stock.company_id, waived.id())
            .await
            .unwrap()
            .unwrap();
        let found_residue = movements
            .find_by_id(stock.company_id, residue.id())
            .await
            .unwrap()
            .unwrap();
        let again = draft(
            MovementKind::Transfer,
            MovementOrigin::GrainDebtAction(action_id),
            Some(TransferPurpose::Sale),
            vec![
                line(&stock.soybean, None, harvest, -10_000),
                line(&stock.soybean, partner, harvest, 10_000),
            ],
        );
        let twice = movements
            .register(std::slice::from_ref(&again), None, &records)
            .await;

        assert_eq!(found.origin(), MovementOrigin::GrainDebtAction(action_id));
        assert_eq!(found.transfer_purpose(), Some(TransferPurpose::DebtWaived));
        assert_eq!(found_residue.origin(), residue.origin());
        assert!(twice.is_err());
        let stored: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM inventory.movements WHERE origin = 'grain_debt'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stored, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_purge_deletes_its_grain_debt_actions(pool: PgPool) {
        let stock = stock(&pool).await;
        insert(&pool, row(&stock, "charge", Uuid::now_v7()))
            .await
            .unwrap();
        let repository = PgCompanyStockRepository::new(pool.clone());
        let record = |_: &CompanyStockCounts| action(stock.company_id);

        repository
            .purge(stock.company_id, &inbox("inventory.CompanyPurged"), &record)
            .await
            .unwrap()
            .unwrap();

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.grain_debt_actions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    const SACK: i64 = 60_000;

    fn charge_of(stock: &Stock, owner_id: Uuid, quantity: i64) -> (GrainDebtAction, Movement) {
        let action_id = Uuid::now_v7();
        let line = |owner: Option<Uuid>, quantity: i64, cost: LineCost| {
            MovementLine::new(
                stock.company_id,
                stock.soybean.id(),
                owner,
                Some(stock.harvest.id()),
                quantity,
                cost,
            )
        };
        let movement = Movement::new(MovementDraft {
            company_id: stock.company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(action_id),
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                line(None, -quantity, LineCost::Average),
                line(Some(owner_id), quantity, LineCost::FromOrigin),
            ],
        })
        .unwrap();
        let action = GrainDebtAction::charge(
            ChargeDraft {
                id: action_id,
                owner_id,
                product_id: stock.soybean.id(),
                harvest_id: Some(stock.harvest.id()),
                quantity,
                price_per_sack: 6_000,
                due_on: None,
                charged_on: Utc::now().date_naive(),
                reference: BoardPriceReference::default(),
                movement_id: movement.id(),
                created_by: Uuid::now_v7(),
            },
            movement.created_at(),
        )
        .unwrap();
        (action, movement)
    }

    fn charge_records(settled: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
        MovementRecords {
            actions: settled
                .iter()
                .map(|movement| action(movement.id()))
                .collect(),
            events: Vec::new(),
        }
    }

    async fn quantity(pool: &PgPool, stock: &Stock, owner_id: Option<Uuid>) -> i64 {
        sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2 AND owner_id IS NOT DISTINCT FROM $3
               AND harvest_id = $4",
        )
        .bind(stock.company_id)
        .bind(stock.soybean.id())
        .bind(owner_id)
        .bind(stock.harvest.id())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn written(pool: &PgPool) -> (i64, i64) {
        let actions: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.grain_debt_actions")
            .fetch_one(pool)
            .await
            .unwrap();
        let movements: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(pool)
            .await
            .unwrap();
        (actions, movements)
    }

    async fn total(pool: &PgPool, stock: &Stock) -> i64 {
        sqlx::query_scalar(
            "SELECT sum(quantity)::bigint FROM inventory.stock_balances
             WHERE company_id = $1 AND product_id = $2",
        )
        .bind(stock.company_id)
        .bind(stock.soybean.id())
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_charge_moves_own_stock_to_the_partner_and_records_the_action_keeping_the_total(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            500 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;
        let before = total(&pool, &stock).await;
        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());

        let outcome = repository
            .charge(&action, &movement, 300 * SACK, None, &charge_records)
            .await
            .unwrap();

        assert!(
            matches!(outcome, ChargeOutcome::Charged(ref charged, None) if charged.id() == movement.id())
        );
        assert_eq!(quantity(&pool, &stock, None).await, 400 * SACK);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -200 * SACK);
        assert_eq!(total(&pool, &stock).await, before);
        let history = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(history.items, vec![action]);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload::text LIKE '%' || $1 || '%'",
        )
        .bind(movement.id().to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_charge_refused_under_the_locks_writes_nothing(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, paid) = (Uuid::now_v7(), Uuid::now_v7());
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            50 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(paid),
            harvest,
            0,
        )
        .await;
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());
        let before = written(&pool).await;

        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        assert!(matches!(
            repository.charge(&action, &movement, 300 * SACK, None, &charge_records).await.unwrap(),
            ChargeOutcome::InsufficientStock(Shortfall { current, .. }) if current == 50 * SACK
        ));
        assert_eq!(
            repository
                .charge(&action, &movement, 200 * SACK, None, &charge_records)
                .await
                .unwrap(),
            ChargeOutcome::DebtChanged
        );
        let (larger, larger_movement) = charge_of(&stock, ana, 301 * SACK);
        assert_eq!(
            repository
                .charge(&larger, &larger_movement, 300 * SACK, None, &charge_records)
                .await
                .unwrap(),
            ChargeOutcome::DebtExceeded {
                open_quantity: 300 * SACK
            }
        );
        let (settled, settled_movement) = charge_of(&stock, paid, SACK);
        assert_eq!(
            repository
                .charge(&settled, &settled_movement, SACK, None, &charge_records)
                .await
                .unwrap(),
            ChargeOutcome::DebtNotFound
        );

        assert_eq!(written(&pool).await, before);
        assert_eq!(quantity(&pool, &stock, None).await, 50 * SACK);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -300 * SACK);
    }

    #[sqlx::test(migrations = false)]
    async fn a_product_marked_as_residue_is_never_charged(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            500 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;
        sqlx::query("UPDATE inventory.products SET is_residue = true WHERE id = $1")
            .bind(stock.soybean.id())
            .execute(&pool)
            .await
            .unwrap();
        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        let before = written(&pool).await;

        assert_eq!(
            PgGrainDebtRepository::with_open_months(pool.clone())
                .charge(&action, &movement, 300 * SACK, None, &charge_records)
                .await
                .unwrap(),
            ChargeOutcome::Residue
        );
        assert_eq!(written(&pool).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn charges_of_one_debt_at_once_never_take_the_partner_above_zero(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            1_000 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;

        for _ in 0..5 {
            let open = -quantity(&pool, &stock, Some(ana)).await;
            if open == 0 {
                break;
            }
            let attempts: Vec<_> = (0..4)
                .map(|_| {
                    let pool = pool.clone();
                    let (action, movement) = charge_of(&stock, ana, open);
                    tokio::spawn(async move {
                        PgGrainDebtRepository::with_open_months(pool)
                            .charge(&action, &movement, open, None, &charge_records)
                            .await
                            .unwrap()
                    })
                })
                .collect();
            let mut charged = 0;
            for attempt in attempts {
                match attempt.await.unwrap() {
                    ChargeOutcome::Charged(..) => charged += 1,
                    ChargeOutcome::DebtChanged | ChargeOutcome::DebtNotFound => {}
                    other => panic!("unexpected {other:?}"),
                }
            }
            assert_eq!(charged, 1);
        }

        assert_eq!(quantity(&pool, &stock, Some(ana)).await, 0);
        assert_eq!(quantity(&pool, &stock, None).await, 700 * SACK);
        assert_eq!(written(&pool).await.0, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_charge_never_reads_or_moves_the_balances_of_another_company(pool: PgPool) {
        let stock = stock(&pool).await;
        let other = stock_in_other_company(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            500 * SACK,
        )
        .await;
        balance(
            &pool,
            other.company_id(),
            other.id(),
            Some(ana),
            None,
            -300 * SACK,
        )
        .await;
        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        let before = written(&pool).await;

        let outcome = PgGrainDebtRepository::with_open_months(pool.clone())
            .charge(&action, &movement, 300 * SACK, None, &charge_records)
            .await
            .unwrap();

        assert_eq!(outcome, ChargeOutcome::DebtNotFound);
        assert_eq!(written(&pool).await, before);
        assert_eq!(quantity(&pool, &stock, None).await, 500 * SACK);
        let foreign: i64 = sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances WHERE company_id = $1 AND owner_id = $2",
        )
        .bind(other.company_id())
        .bind(ana)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(foreign, -300 * SACK);
    }

    #[sqlx::test(migrations = false)]
    async fn charges_of_two_debts_at_once_never_take_the_own_stock_below_zero(pool: PgPool) {
        let stock = stock(&pool).await;
        let (ana, bia) = (Uuid::now_v7(), Uuid::now_v7());
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            150 * SACK,
        )
        .await;
        for partner in [ana, bia] {
            balance(
                &pool,
                stock.company_id,
                stock.soybean.id(),
                Some(partner),
                harvest,
                -100 * SACK,
            )
            .await;
        }

        let before = total(&pool, &stock).await;
        let attempts: Vec<_> = [ana, bia, ana, bia]
            .into_iter()
            .map(|partner| {
                let pool = pool.clone();
                let (action, movement) = charge_of(&stock, partner, 100 * SACK);
                tokio::spawn(async move {
                    PgGrainDebtRepository::with_open_months(pool)
                        .charge(&action, &movement, 100 * SACK, None, &charge_records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let (mut charged, mut short) = (0, 0);
        for attempt in attempts {
            match attempt.await.unwrap() {
                ChargeOutcome::Charged(..) => charged += 1,
                ChargeOutcome::InsufficientStock(_) => short += 1,
                ChargeOutcome::DebtChanged | ChargeOutcome::DebtNotFound => {}
                other => panic!("unexpected {other:?}"),
            }
        }

        assert_eq!(charged, 1);
        assert!(short >= 1);
        assert_eq!(quantity(&pool, &stock, None).await, 50 * SACK);
        assert_eq!(written(&pool).await.0, 1);
        assert_eq!(total(&pool, &stock).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn switched_on_charges_of_two_debts_at_once_all_go_through_and_the_own_stock_goes_negative(
        pool: PgPool,
    ) {
        let _next_release = crate::enterprise::stock_policy::company_negative::switch_on();
        let stock = stock(&pool).await;
        let (ana, bia) = (Uuid::now_v7(), Uuid::now_v7());
        let harvest = Some(stock.harvest.id());
        for (owner, quantity) in [(None, 80), (Some(ana), -100), (Some(bia), -50)] {
            balance(
                &pool,
                stock.company_id,
                stock.soybean.id(),
                owner,
                harvest,
                quantity * SACK,
            )
            .await;
        }
        let before = total(&pool, &stock).await;
        let attempts: Vec<_> = [(ana, 100), (bia, 50), (ana, 100), (bia, 50)]
            .into_iter()
            .map(|(partner, sacks)| {
                let pool = pool.clone();
                let (action, movement) = charge_of(&stock, partner, sacks * SACK);
                tokio::spawn(async move {
                    PgGrainDebtRepository::with_open_months(pool)
                        .charge(&action, &movement, sacks * SACK, None, &charge_records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut left = Vec::new();
        for attempt in attempts {
            match attempt.await.unwrap() {
                ChargeOutcome::Charged(_, negative) => {
                    left.push(negative.map(|negative| negative.quantity));
                }
                ChargeOutcome::DebtChanged | ChargeOutcome::DebtNotFound => {}
                other => panic!("unexpected {other:?}"),
            }
        }

        assert_eq!(left.len(), 2);
        assert!(left.contains(&Some(-70 * SACK)));
        assert_eq!(quantity(&pool, &stock, None).await, -70 * SACK);
        for partner in [ana, bia] {
            assert_eq!(quantity(&pool, &stock, Some(partner)).await, 0);
        }
        assert_eq!(written(&pool).await.0, 2);
        assert_eq!(total(&pool, &stock).await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn switched_on_a_closed_month_still_refuses_a_charge(pool: PgPool) {
        let _next_release = crate::enterprise::stock_policy::company_negative::switch_on();
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            Some(stock.harvest.id()),
            -100 * SACK,
        )
        .await;
        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        let months = Arc::new(FakeClosedMonths::default());
        for (company_id, month) in movement.periods() {
            months.close(company_id, month);
        }

        let outcome = PgGrainDebtRepository::new(pool.clone(), months)
            .charge(&action, &movement, 100 * SACK, None, &charge_records)
            .await
            .unwrap();

        assert!(matches!(outcome, ChargeOutcome::PeriodClosed(_)));
        assert_eq!(written(&pool).await, (0, 0));
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -100 * SACK);
    }

    #[sqlx::test(migrations = false)]
    async fn charges_racing_a_manual_correction_on_the_same_balances_keep_them_consistent(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            1_000 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;
        let before = total(&pool, &stock).await;

        let mut handles = Vec::new();
        for _ in 0..3 {
            let (action, movement) = charge_of(&stock, ana, 300 * SACK);
            let charging = pool.clone();
            handles.push(tokio::spawn(async move {
                matches!(
                    PgGrainDebtRepository::with_open_months(charging)
                        .charge(&action, &movement, 300 * SACK, None, &charge_records)
                        .await
                        .unwrap(),
                    ChargeOutcome::Charged(..)
                )
            }));
            let pool = pool.clone();
            let correction = draft(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                Some(TransferPurpose::Correction),
                vec![
                    line(&stock.soybean, None, harvest, -300 * SACK),
                    line(&stock.soybean, Some(ana), harvest, 300 * SACK),
                ],
            );
            handles.push(tokio::spawn(async move {
                matches!(
                    PgMovementRepository::with_open_months(pool)
                        .register(std::slice::from_ref(&correction), None, &records)
                        .await
                        .unwrap(),
                    Registration::Registered(..)
                )
            }));
        }
        let mut moved = 0;
        let mut charged_ok = 0;
        for (index, handle) in handles.into_iter().enumerate() {
            if handle.await.unwrap() {
                moved += 1;
                if index % 2 == 0 {
                    charged_ok += 1;
                }
            }
        }

        assert!(charged_ok <= 1);
        assert_eq!(total(&pool, &stock).await, before);
        assert_eq!(
            quantity(&pool, &stock, None).await,
            (1_000 - 300 * moved) * SACK
        );
        assert_eq!(
            quantity(&pool, &stock, Some(ana)).await,
            (-300 + 300 * moved) * SACK
        );
        assert_eq!(written(&pool).await.0, charged_ok);
    }

    #[sqlx::test(migrations = false)]
    async fn offsets_at_once_move_the_partners_grain_once_and_the_reversal_returns_it(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -100 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            None,
            150 * SACK,
        )
        .await;
        let attempts: Vec<_> = (0..4)
            .map(|_| {
                let pool = pool.clone();
                let action_id = Uuid::now_v7();
                let movement = draft(
                    MovementKind::Transfer,
                    MovementOrigin::GrainDebtAction(action_id),
                    Some(TransferPurpose::Correction),
                    vec![
                        line(&stock.soybean, Some(ana), None, -100 * SACK),
                        line(&stock.soybean, Some(ana), harvest, 100 * SACK),
                    ],
                );
                let action = GrainDebtAction::offset(
                    OffsetDraft {
                        id: action_id,
                        owner_id: ana,
                        product_id: stock.soybean.id(),
                        harvest_id: harvest,
                        from_harvest_id: None,
                        quantity: 100 * SACK,
                        movement_id: movement.id(),
                        created_by: Uuid::now_v7(),
                    },
                    movement.created_at(),
                )
                .unwrap();
                tokio::spawn(async move {
                    PgGrainDebtRepository::with_open_months(pool)
                        .offset(&action, &movement, 100 * SACK, &charge_records)
                        .await
                        .unwrap()
                })
            })
            .collect();
        let mut done = Vec::new();
        for attempt in attempts {
            match attempt.await.unwrap() {
                ChargeOutcome::Charged(movement, _) => done.push(movement),
                ChargeOutcome::DebtNotFound => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(done.len(), 1);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, 0);

        let user = Uuid::now_v7();
        let reversal = Movement::reversal(&done[0], shared_kernel::now())
            .unwrap()
            .reversing_as(Some(user));
        let outcome = PgMovementRepository::with_open_months(pool.clone())
            .register_reversal(
                std::slice::from_ref(&reversal),
                None,
                &records,
                &UndoAccounts::default(),
            )
            .await
            .unwrap();

        assert!(matches!(outcome, Registration::Registered(..)));
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -100 * SACK);
        let reversed_by: Option<Uuid> =
            sqlx::query_scalar("SELECT reversed_by FROM inventory.grain_debt_actions")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(reversed_by, Some(user));
    }

    async fn charged(pool: &PgPool, stock: &Stock, owner_id: Uuid) -> Movement {
        let harvest = Some(stock.harvest.id());
        for (owner, sacks) in [(None, 500), (Some(owner_id), -100)] {
            balance(
                pool,
                stock.company_id,
                stock.soybean.id(),
                owner,
                harvest,
                sacks * SACK,
            )
            .await;
        }
        let (action, movement) = charge_of(stock, owner_id, 100 * SACK);
        let outcome = PgGrainDebtRepository::with_open_months(pool.clone())
            .charge(&action, &movement, 100 * SACK, None, &charge_records)
            .await
            .unwrap();
        let ChargeOutcome::Charged(movement, _) = outcome else {
            panic!("unexpected {outcome:?}");
        };
        *movement
    }

    #[sqlx::test(migrations = false)]
    async fn the_history_shows_the_reason_of_an_undone_charge(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let charge = charged(&pool, &stock, ana).await;
        let reversal = Movement::reversal(&charge, charge.occurred_at())
            .unwrap()
            .with_reason(Some("Preço digitado errado"))
            .unwrap()
            .reversing_as(Some(Uuid::now_v7()));
        PgMovementRepository::with_open_months(pool.clone())
            .register_reversal(
                std::slice::from_ref(&reversal),
                None,
                &records,
                &UndoAccounts::default(),
            )
            .await
            .unwrap();
        let repository = PgGrainDebtRepository::with_open_months(pool.clone());

        let history = repository
            .history(
                stock.company_id,
                &GrainDebtHistoryFilter::default(),
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        let found = repository
            .find_action(stock.company_id, history.items[0].id())
            .await
            .unwrap()
            .unwrap();

        assert_eq!(history.items, std::slice::from_ref(&found));
        let undone = found.reversal().unwrap();
        assert_eq!(undone.movement_id, reversal.id());
        assert_eq!(undone.reason.as_deref(), Some("Preço digitado errado"));
    }

    #[sqlx::test(migrations = false)]
    async fn undos_of_one_charge_at_once_return_the_debt_once_and_erase_nothing(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let charge = charged(&pool, &stock, ana).await;
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, 0);
        let attempts: Vec<_> = (0..4)
            .map(|_| {
                let pool = pool.clone();
                let reversal = Movement::reversal(&charge, charge.occurred_at())
                    .unwrap()
                    .reversing_as(Some(Uuid::now_v7()));
                tokio::spawn(async move {
                    PgMovementRepository::with_open_months(pool)
                        .register_reversal(
                            std::slice::from_ref(&reversal),
                            None,
                            &records,
                            &UndoAccounts::default(),
                        )
                        .await
                })
            })
            .collect();

        let mut undone = 0;
        for attempt in attempts {
            match attempt.await.unwrap() {
                Ok(Registration::Registered(..)) => undone += 1,
                Err(RepositoryError::Conflict(_)) => {}
                other => panic!("unexpected {:?}", other.map(|_| ())),
            }
        }

        assert_eq!(undone, 1);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -100 * SACK);
        assert_eq!(quantity(&pool, &stock, None).await, 500 * SACK);
        assert_eq!(written(&pool).await, (1, 2));
    }

    #[sqlx::test(migrations = false)]
    async fn two_owners_at_once_undo_a_charge_only_after_finance_applies_it_and_only_once(
        pool: PgPool,
    ) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let charge = charged(&pool, &stock, ana).await;
        let finance = Arc::new(
            FakeUndoCheck::default()
                .with_account(Uuid::now_v7(), 0)
                .with_unapplied(stock.company_id, charge.id(), UnappliedCharge::Waiting),
        );
        let usecase = Arc::new(
            ReverseMovementUseCase::new(
                Arc::new(
                    PgMovementRepository::with_open_months(pool.clone())
                        .with_undo_guard(finance.clone()),
                ),
                Arc::new(PgProductRepository::new(pool.clone())),
                Arc::new(PgHarvestRepository::new(pool.clone())),
                Arc::new(FakePartnerDirectory::default()),
                Arc::new(FakeHarvestClosingDirectory::default()),
                finance.clone(),
            )
            .undoing_charges(),
        );
        let undo = || {
            let usecase = usecase.clone();
            let actor = owner(stock.company_id);
            let request = ReverseMovementRequest {
                id: charge.id(),
                reason: Some("Quantidade digitada errada".to_string()),
                confirm_negative_balance: false,
            };
            tokio::spawn(async move { usecase.handle(&actor, request).await.map(|_| ()) })
        };

        for attempt in [undo(), undo()] {
            assert!(matches!(
                attempt.await.unwrap(),
                Err(UseCaseError::Conflict {
                    code: "grain_debt_charge_pending",
                    ..
                })
            ));
        }
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, 0);
        assert_eq!(written(&pool).await, (1, 1));

        finance.apply_charges();
        let mut undone = 0;
        for attempt in [undo(), undo()] {
            match attempt.await.unwrap() {
                Ok(()) => undone += 1,
                Err(
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                    | UseCaseError::Refused {
                        code: "movement_not_reversible",
                        ..
                    },
                ) => {}
                Err(other) => panic!("unexpected {other:?}"),
            }
        }

        assert_eq!(undone, 1);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -100 * SACK);
        assert_eq!(quantity(&pool, &stock, None).await, 500 * SACK);
        assert_eq!(written(&pool).await, (1, 2));
    }

    #[sqlx::test(migrations = false)]
    async fn the_undo_of_a_charge_of_a_closed_month_is_refused_and_writes_nothing(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let charge = charged(&pool, &stock, ana).await;
        let months = Arc::new(FakeClosedMonths::default());
        for (company_id, month) in charge.periods() {
            months.close(company_id, month);
        }
        let reversal = Movement::reversal(&charge, charge.occurred_at())
            .unwrap()
            .reversing_as(Some(Uuid::now_v7()));

        let outcome = PgMovementRepository::new(pool.clone(), months)
            .register_reversal(
                std::slice::from_ref(&reversal),
                None,
                &records,
                &UndoAccounts::default(),
            )
            .await
            .unwrap();

        assert!(matches!(outcome, Registration::PeriodClosed(_)));
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, 0);
        assert_eq!(written(&pool).await, (1, 1));
    }

    #[sqlx::test(migrations = false)]
    async fn a_delivery_committed_while_the_charge_waits_makes_it_a_conflict(pool: PgPool) {
        let stock = stock(&pool).await;
        let ana = Uuid::now_v7();
        let harvest = Some(stock.harvest.id());
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            None,
            harvest,
            1_000 * SACK,
        )
        .await;
        balance(
            &pool,
            stock.company_id,
            stock.soybean.id(),
            Some(ana),
            harvest,
            -300 * SACK,
        )
        .await;
        let mut delivery = pool.begin().await.unwrap();
        sqlx::query(
            "UPDATE inventory.stock_balances SET quantity = quantity + $3
             WHERE company_id = $1 AND owner_id = $2",
        )
        .bind(stock.company_id)
        .bind(ana)
        .bind(100 * SACK)
        .execute(&mut *delivery)
        .await
        .unwrap();
        let (action, movement) = charge_of(&stock, ana, 100 * SACK);
        let waiting = {
            let pool = pool.clone();
            tokio::spawn(async move {
                PgGrainDebtRepository::with_open_months(pool)
                    .charge(&action, &movement, 300 * SACK, None, &charge_records)
                    .await
                    .unwrap()
            })
        };
        loop {
            let blocked: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock'
                   AND datname = current_database()",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if blocked > 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        delivery.commit().await.unwrap();

        assert_eq!(waiting.await.unwrap(), ChargeOutcome::DebtChanged);
        assert_eq!(written(&pool).await.0, 0);
        assert_eq!(quantity(&pool, &stock, None).await, 1_000 * SACK);
        assert_eq!(quantity(&pool, &stock, Some(ana)).await, -200 * SACK);
    }
}
