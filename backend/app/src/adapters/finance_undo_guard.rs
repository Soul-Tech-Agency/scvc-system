use async_trait::async_trait;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::FiscalNoteDirectory;

/// User, 2026-12-29: inventory's view of the accounts and the NF-e of what a reversal undoes. The
/// check reads from the pool, before the reversal's transaction; the hold runs on that transaction's
/// connection.
pub struct FinanceUndoGuard {
    pool: PgPool,
}

impl FinanceUndoGuard {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl inventory::UndoCheck for FinanceUndoGuard {
    async fn check(
        &self,
        actor: &Actor,
        operations: &inventory::UndoneOperations,
    ) -> Result<inventory::UndoAccounts, UseCaseError> {
        let targets = finance::UndoTargets {
            purchase_ids: operations.purchase_ids.clone(),
            input_purchase_ids: operations
                .input_purchase
                .iter()
                .filter(|purchase| purchase.whole)
                .map(|purchase| purchase.id)
                .collect(),
            movement_ids: operations.movement_ids.clone(),
        };
        let notes = FiscalNoteDirectory::new(self.pool.clone());
        Ok(inventory::UndoAccounts {
            titles: finance::check_undo(&self.pool, &notes, actor, &targets).await?,
            input_purchase: None,
        })
    }

    /// The message is read before the sale: finance saves the sale before the message leaves the
    /// queue, so there is no moment in which both seem to be missing.
    async fn unapplied_charge(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<inventory::UnappliedCharge>, UseCaseError> {
        let gave_up: Option<bool> = sqlx::query_scalar(
            "SELECT failed_at IS NOT NULL FROM outbox.events
             WHERE event_type = 'MovementRegistered'
               AND payload -> 'payload' ->> 'movement_id' = $1
               AND payload -> 'payload' ->> 'company_id' = $2",
        )
        .bind(movement_id.to_string())
        .bind(company_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(RepositoryError::from)?;
        let Some(gave_up) = gave_up else {
            return Ok(None);
        };
        let sale =
            finance::find_sale_titles_by_movement(&self.pool, company_id, &[movement_id]).await?;
        Ok(match (sale.is_empty(), gave_up) {
            (false, _) => None,
            (true, true) => Some(inventory::UnappliedCharge::GaveUp),
            (true, false) => Some(inventory::UnappliedCharge::Waiting),
        })
    }
}

#[async_trait]
impl inventory::UndoGuard for FinanceUndoGuard {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        accounts: &inventory::UndoAccounts,
    ) -> Result<(), RepositoryError> {
        finance::hold_undo(conn, company_id, &accounts.titles).await
    }
}
