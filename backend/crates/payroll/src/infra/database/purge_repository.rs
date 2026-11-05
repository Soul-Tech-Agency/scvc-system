use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::purge_repository::{PurgeCounts, PurgeRepository};

const INBOX: &str = "payroll.inbox";

pub const PURGE_ORDER: [&str; 19] = [
    "run_rubric_lines",
    "run_employees",
    "run_documents",
    "run_versions",
    "runs",
    "imports",
    "import_mappings",
    "guide_lines",
    "guide_titles",
    "guides",
    "revenue_codes",
    "allocation_shares",
    "allocations",
    "provision_openings",
    "cost_centers",
    "rubrics",
    "charge_profile_third_parties",
    "charge_profiles",
    "documents",
];

/// The only way to open the payroll history guard: transaction-local and bound to this
/// transaction's id, so it can never outlive the purge on a pooled connection.
pub async fn authorize_purge(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "SELECT set_config('payroll.purging_company', $1::text || ':' || txid_current()::text, true)",
    )
    .bind(company_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub struct PgPurgeRepository {
    pool: PgPool,
}

impl PgPurgeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PurgeRepository for PgPurgeRepository {
    async fn purge(
        &self,
        company_id: Uuid,
        entry: Option<InboxEntry>,
        action: &(dyn for<'x> Fn(&'x PurgeCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<Option<PurgeCounts>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        authorize_purge(&mut tx, company_id).await?;
        if let Some(entry) = &entry
            && !inbox::record(&mut tx, INBOX, entry).await?
        {
            return Ok(None);
        }
        let mut counts = PurgeCounts::new();
        for table in PURGE_ORDER {
            let deleted = sqlx::query(AssertSqlSafe(format!(
                "DELETE FROM payroll.{table} WHERE company_id = $1"
            )))
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
            counts.insert(table, deleted.rows_affected());
        }
        outbox::enqueue(&mut tx, &action(&counts), &[]).await?;
        tx.commit().await?;
        Ok(Some(counts))
    }
}
