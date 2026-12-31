use std::collections::BTreeSet;
use std::time::Duration;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

const OWN_CONNECTIONS: u32 = 4;
const OWN_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(2);

/// For who asks inside a transaction (ADR 0045 R2.3): the answer comes from connections of
/// its own, so the writes that hold every connection of `pool` never wait for each other.
pub(super) fn connections_apart(pool: &PgPool) -> PgPool {
    PgPoolOptions::new()
        .max_connections(OWN_CONNECTIONS)
        .acquire_timeout(OWN_ACQUIRE_TIMEOUT)
        .connect_lazy_with(pool.connect_options().as_ref().clone())
}

pub struct FinanceClosedMonths {
    pool: PgPool,
}

impl FinanceClosedMonths {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn apart(pool: &PgPool) -> Self {
        Self::new(connections_apart(pool))
    }
}

fn without_connection(error: &RepositoryError) -> bool {
    matches!(error, RepositoryError::Unexpected(source)
        if matches!(source.downcast_ref(), Some(sqlx::Error::PoolTimedOut)))
}

#[async_trait]
impl weighing::ClosedMonths for FinanceClosedMonths {
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, UseCaseError> {
        Ok(finance::find_closed_months(&self.pool, company_id, months).await?)
    }
}

#[async_trait]
impl inventory::ClosedMonths for FinanceClosedMonths {
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        finance::find_closed_months(&self.pool, company_id, months)
            .await
            .inspect_err(|error| {
                if without_connection(error) {
                    tracing::error!(%company_id, "the month check of a stock write had no connection: the write is undone");
                }
            })
    }
}

#[async_trait]
impl fiscal::ClosedMonths for FinanceClosedMonths {
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        finance::find_live_month_closes(&self.pool, company_id, months).await
    }
}

#[async_trait]
impl payroll::ClosedMonths for FinanceClosedMonths {
    async fn closed(
        &self,
        company_id: Uuid,
        months: &[NaiveDate],
    ) -> Result<BTreeSet<NaiveDate>, RepositoryError> {
        finance::find_live_month_closes(&self.pool, company_id, months)
            .await
            .inspect_err(|error| {
                if without_connection(error) {
                    tracing::error!(%company_id, "the month check of a payroll write had no connection: the write is undone");
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use futures_util::future::join_all;

    use super::*;
    use crate::middleware::tests::logs;

    #[sqlx::test(migrations = false)]
    async fn the_writes_that_hold_the_whole_pool_still_get_their_answer(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let month: NaiveDate = "2026-07-01".parse().unwrap();
        let mut writes = Vec::new();
        while let Some(write) = pool.try_begin().await.unwrap() {
            writes.push(write);
        }
        while writes.len() < pool.options().get_max_connections() as usize {
            writes.push(pool.begin().await.unwrap());
        }
        let port: &dyn inventory::ClosedMonths = &FinanceClosedMonths::apart(&pool);

        let months = [month];
        let answers = join_all((0..40).map(|_| port.closed(company_id, &months))).await;

        assert!(answers.into_iter().all(|answer| answer.unwrap().is_empty()));
    }

    #[sqlx::test(migrations = false)]
    async fn the_payroll_sees_only_its_company_s_closed_months(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let months: [NaiveDate; 2] = ["2026-07-01".parse().unwrap(), "2026-08-01".parse().unwrap()];
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
        )
        .bind(company_id)
        .bind(months[0])
        .execute(&pool)
        .await
        .unwrap();
        let port: &dyn payroll::ClosedMonths = &FinanceClosedMonths::apart(&pool);

        let own = port.closed(company_id, &months).await.unwrap();
        let other = port.closed(Uuid::now_v7(), &months).await.unwrap();

        assert_eq!(own, BTreeSet::from([months[0]]));
        assert!(other.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_check_without_a_connection_is_logged_and_the_next_one_answers(pool: PgPool) {
        finance::migrate(&pool).await.unwrap();
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let months = [NaiveDate::from_ymd_opt(2026, 7, 1).unwrap()];
        let adapter = FinanceClosedMonths::apart(&pool);
        let port: &dyn inventory::ClosedMonths = &adapter;
        let mut taken = Vec::new();
        for _ in 0..OWN_CONNECTIONS {
            taken.push(adapter.pool.acquire().await.unwrap());
        }

        for _ in 0..5 {
            tracing::callsite::rebuild_interest_cache();
            assert!(port.closed(Uuid::now_v7(), &months).await.is_err());
            if captured.text().contains("had no connection") {
                break;
            }
        }

        assert!(
            captured
                .text()
                .contains("the month check of a stock write had no connection")
        );
        drop(taken);
        assert!(
            port.closed(Uuid::now_v7(), &months)
                .await
                .unwrap()
                .is_empty()
        );
    }
}
