use async_trait::async_trait;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// User, 2026-12-29: inventory's view of the accounts of what a reversal undoes. The check reads
/// from the pool, before the reversal's transaction; the hold runs on that transaction's connection.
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
            input_purchase_ids: operations.input_purchase_ids.clone(),
            movement_ids: operations.movement_ids.clone(),
        };
        finance::check_undo(&self.pool, actor, &targets).await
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
        finance::hold_undo(conn, company_id, accounts).await
    }
}
