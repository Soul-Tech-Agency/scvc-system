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
            input_purchase: operations.input_purchase.as_ref().map(|purchase| {
                finance::UndoneInputPurchase {
                    id: purchase.id,
                    receipt_ids: purchase.receipt_ids.clone(),
                    whole: purchase.whole,
                    reason: purchase.reason.clone(),
                }
            }),
            movement_ids: operations.movement_ids.clone(),
        };
        let notes = FiscalNoteDirectory::new(self.pool.clone());
        let accounts = finance::check_undo(&self.pool, &notes, actor, &targets).await?;
        Ok(inventory::UndoAccounts {
            titles: accounts.titles,
            input_purchase: accounts
                .input_purchase
                .map(|hold| inventory::InputPurchaseHold {
                    id: hold.id,
                    version: hold.version,
                    receipt_ids: hold.receipt_ids,
                    whole: hold.whole,
                    reason: hold.reason,
                    action: hold.action,
                }),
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
        let accounts = finance::UndoAccounts {
            titles: accounts.titles.clone(),
            input_purchase: accounts.input_purchase.as_ref().map(|hold| {
                finance::InputPurchaseHold {
                    id: hold.id,
                    version: hold.version,
                    receipt_ids: hold.receipt_ids.clone(),
                    whole: hold.whole,
                    reason: hold.reason.clone(),
                    action: hold.action.clone(),
                }
            }),
        };
        finance::hold_undo(conn, company_id, &accounts).await
    }
}
