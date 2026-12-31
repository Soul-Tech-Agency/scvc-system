//! What the next version keeps of the company's grain that left without a buyer: written here only
//! where the row would stay wrong, or behind, for good.
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::offset::FORGOTTEN_REASON;

/// The exit was undone and the grain is back: the reversal is delivered here, so the next version
/// won't read it again.
pub(super) async fn undo(
    conn: &mut PgConnection,
    actor: &Actor,
    movement_id: Uuid,
) -> Result<Option<ActionPerformed>, RepositoryError> {
    let undone: Option<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(
        "UPDATE finance.company_withdrawals SET status = 'undone', version = version + 1
         WHERE company_id = $1 AND movement_id = $2 AND status IN ('waiting', 'answered')
         RETURNING id, recipient_id, purpose IS NOT NULL",
    )
    .bind(actor.company_id())
    .bind(movement_id)
    .fetch_optional(conn)
    .await?;
    Ok(undone.map(|(id, recipient_id, answered)| {
        let before = if answered { "answered" } else { "waiting" };
        ActionPerformed::new(
            actor,
            "finance.company_withdrawal.apply_movement",
            "company_withdrawal",
            id,
        )
        .before(json!({ "movement_id": movement_id, "status": before }))
        .after(json!({ "movement_id": movement_id, "status": "undone" }))
        .subject_ids(recipient_id)
    }))
}

/// The partner who received the grain was forgotten: what was typed about it goes with him.
pub(super) async fn forget_reasons(
    conn: &mut PgConnection,
    company_id: Uuid,
    partner_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "UPDATE finance.company_withdrawals SET reason = $3, version = version + 1
         WHERE company_id = $1 AND recipient_id = $2",
    )
    .bind(company_id)
    .bind(partner_id)
    .bind(FORGOTTEN_REASON)
    .execute(conn)
    .await?;
    Ok(())
}
