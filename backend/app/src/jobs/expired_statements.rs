use std::sync::Arc;

use chrono::Utc;
use chrono_tz::America::Sao_Paulo;
use shared_kernel::Actor;
use uuid::Uuid;

use super::{DAY, Job, certificate_expiry};
use crate::adapters::{
    FarmingPlantingDirectory, InventoryHarvestCatalog, InventoryProductCatalog,
    InventoryStockDirectory, PartyMemberDirectory, PartyPartnerDirectory,
    ProcurementPurchaseRequestDirectory, WeighingTicketDirectory,
};

/// The hour and minute in Brasília the job runs, away from the day's peak and after the
/// expired documents.
const RUNS_AT_HOUR: u32 = 3;
const RUNS_AT_MINUTE: u32 = 30;

/// The daily "Expired statements" job (ADR 0045 D5, R2.4, R2.9 F6): purges the bank statements
/// whose retention ended, as `System`, under the job's advisory lock. Then it prices the loads left
/// waiting for the lousa (#149), whose failure never fails the purge.
pub fn job() -> Job {
    Job::new(
        "expired_statements",
        certificate_expiry::until_next_at(Utc::now(), RUNS_AT_HOUR, RUNS_AT_MINUTE),
        DAY,
        |pool, request_id| {
            Box::pin(async move {
                let actor = Actor::system(request_id, Uuid::nil());
                let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
                let report = finance::purge_expired_statements(&pool, &actor, today).await;
                let priced = price_waiting_loads(&pool, &actor).await;
                Ok(report?.purged + priced)
            })
        },
    )
}

async fn price_waiting_loads(pool: &sqlx::PgPool, actor: &Actor) -> usize {
    finance::price_waiting_loads(
        pool,
        actor,
        Arc::new(PartyPartnerDirectory::new(pool.clone())),
        Arc::new(InventoryProductCatalog::new(pool.clone())),
        Arc::new(InventoryHarvestCatalog::new(pool.clone())),
        Arc::new(WeighingTicketDirectory::new(pool.clone())),
        Arc::new(InventoryStockDirectory::new(pool.clone())),
        Arc::new(PartyMemberDirectory::new(pool.clone())),
        Arc::new(FarmingPlantingDirectory::new(pool.clone())),
        Arc::new(ProcurementPurchaseRequestDirectory::new(pool.clone())),
    )
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "the loads waiting for the lousa could not be read");
        0
    })
}

#[cfg(test)]
mod tests {
    use chrono::{Datelike, Days, NaiveDate};
    use sqlx::PgPool;

    use super::*;
    use crate::adapters::testing::statement_of as seed;
    use crate::jobs::{Outcome, run_once};

    async fn remaining(pool: &PgPool) -> Vec<Uuid> {
        sqlx::query_scalar("SELECT id FROM finance.bank_statements ORDER BY id")
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[test]
    fn it_is_the_daily_job_named_for_the_statements() {
        let job = job();

        assert_eq!(job.name, "expired_statements");
        assert_eq!(job.every, DAY);
        assert!(!job.once);
        assert!(job.first_run_after <= DAY);
    }

    #[sqlx::test(migrations = false)]
    async fn purges_what_expired_before_todays_date_in_sao_paulo_and_audits_each_as_system(
        pool: PgPool,
    ) {
        sqlx::migrate!().run(&pool).await.unwrap();
        finance::migrate(&pool).await.unwrap();
        let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
        let company_id = Uuid::now_v7();
        let other_company = Uuid::now_v7();
        let june = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let expired = seed(
            &pool,
            company_id,
            june,
            today.checked_sub_days(Days::new(1)).unwrap(),
        )
        .await;
        let other_expired = seed(
            &pool,
            other_company,
            june,
            today.checked_sub_days(Days::new(30)).unwrap(),
        )
        .await;
        let through_today = seed(&pool, company_id, june.with_month(7).unwrap(), today).await;
        let later = seed(
            &pool,
            company_id,
            june.with_month(8).unwrap(),
            today.checked_add_days(Days::new(1)).unwrap(),
        )
        .await;

        let outcome = run_once(&pool, &job()).await;

        assert!(matches!(outcome, Outcome::Ran(2)), "{outcome:?}");
        let mut kept = vec![through_today, later];
        kept.sort();
        assert_eq!(remaining(&pool).await, kept);
        assert!(!kept.contains(&expired) && !kept.contains(&other_expired));
        let audits: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'finance.bank_statement.purge'
             ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(audits.len(), 2, "{audits:?}");
        for (audit, company) in audits.iter().zip([other_company, company_id]) {
            let text = audit.to_string();
            assert!(text.contains(&company.to_string()), "{text}");
        }
    }
}
