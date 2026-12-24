pub mod company_dashboards;
pub mod dashboard_repository;

const INBOX: &str = "dashboard.inbox";

#[cfg(test)]
pub(crate) mod testing {
    use shared_kernel::events::{ActionPerformed, EventEnvelope};
    use sqlx::PgPool;

    pub async fn migrate(pool: &PgPool) {
        let mut outbox = sqlx::migrate!("../../app/migrations");
        outbox.dangerous_set_table_name("outbox._sqlx_migrations");
        outbox.create_schema("outbox");
        outbox.run(pool).await.unwrap();
        crate::migrate(pool).await.unwrap();
    }

    pub async fn actions(pool: &PgPool) -> Vec<ActionPerformed> {
        let rows: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'
             ORDER BY created_at, id",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        rows.into_iter()
            .map(|row| {
                serde_json::from_value::<EventEnvelope>(row)
                    .unwrap()
                    .decode()
                    .unwrap()
            })
            .collect()
    }
}
