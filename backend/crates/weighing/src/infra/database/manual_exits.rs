use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use sqlx::PgConnection;
use uuid::Uuid;

/// A manual `Exit` of the company's own stock, not reversed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualExit {
    pub id: Uuid,
    pub product_id: Uuid,
    pub partner_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
    pub quantity_grams: i64,
}

/// #150: inventory's manual exits, read by weighing through the composition
/// root.
#[async_trait]
pub trait ManualExits: Send + Sync {
    /// The product's exits, nearest to `near` first.
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        near: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<ManualExit>, RepositoryError>;

    /// Those of `ids` still in the stock.
    async fn find_by_ids(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ManualExit>, RepositoryError>;

    /// Holds the exit against a reversal until the end of the transaction of
    /// `conn` (READ COMMITTED), then reads it. Always that transaction's first
    /// lock.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ManualExit>, RepositoryError>;
}

#[cfg(test)]
pub mod fakes {
    use std::sync::Mutex;

    use super::*;

    /// Holds as inventory does, and fails when the transaction already holds
    /// another lock or doesn't read what was just committed.
    #[derive(Default)]
    pub struct FakeManualExits {
        exits: Mutex<Vec<(Uuid, ManualExit)>>,
    }

    impl FakeManualExits {
        pub fn add(&self, company_id: Uuid, exit: ManualExit) {
            self.exits.lock().unwrap().push((company_id, exit));
        }
    }

    #[async_trait]
    impl ManualExits for FakeManualExits {
        async fn find(
            &self,
            company_id: Uuid,
            product_id: Uuid,
            near: DateTime<Utc>,
            limit: i64,
        ) -> Result<Vec<ManualExit>, RepositoryError> {
            let mut exits: Vec<ManualExit> = self
                .exits
                .lock()
                .unwrap()
                .iter()
                .filter(|(company, exit)| *company == company_id && exit.product_id == product_id)
                .map(|(_, exit)| exit.clone())
                .collect();
            exits.sort_by_key(|exit| (exit.occurred_at - near).abs());
            exits.truncate(usize::try_from(limit).unwrap());
            Ok(exits)
        }

        async fn find_by_ids(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<Vec<ManualExit>, RepositoryError> {
            Ok(self
                .exits
                .lock()
                .unwrap()
                .iter()
                .filter(|(company, exit)| *company == company_id && ids.contains(&exit.id))
                .map(|(_, exit)| exit.clone())
                .collect())
        }

        async fn hold(
            &self,
            conn: &mut PgConnection,
            company_id: Uuid,
            id: Uuid,
        ) -> Result<Option<ManualExit>, RepositoryError> {
            let (isolation, wrote, advisory): (String, bool, i64) = sqlx::query_as(
                "SELECT current_setting('transaction_isolation'),
                        pg_current_xact_id_if_assigned() IS NOT NULL,
                        (SELECT count(*) FROM pg_locks
                         WHERE pid = pg_backend_pid() AND locktype = 'advisory')",
            )
            .fetch_one(&mut *conn)
            .await?;
            if (isolation.as_str(), wrote, advisory) != ("read committed", false, 0) {
                return Err(RepositoryError::Unexpected(
                    "the exit must be the first lock, in READ COMMITTED".into(),
                ));
            }
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(id.to_string())
                .execute(conn)
                .await?;
            Ok(self
                .exits
                .lock()
                .unwrap()
                .iter()
                .find(|(company, exit)| *company == company_id && exit.id == id)
                .map(|(_, exit)| exit.clone()))
        }
    }
}
