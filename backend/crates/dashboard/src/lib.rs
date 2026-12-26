mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::ports::catalog_options::{
    AccountOption, CatalogOptions, CategoryOption, ProductOption,
};
pub use application::ports::evaluation_sources::{
    EvaluationSession, EvaluationSources, SourceCall,
};
pub use application::ports::field_figures::{FieldFigures, PlantingCost, PlantingYield};
pub use application::ports::finance_figures::{
    AccountBalance, AccountMonth, AccountMonths, AccountProblem, CategoryAmount, CategoryKind,
    CategoryMonths, CategoryOpen, FinanceFigures, MonthAmount, OpenByDue, OpenContracts,
    OpenSchedule, OpenSide, PartnerAmount, Position, ReceivingCapacity, TitlesTotals, Traded,
    TradesOfMonth, WithdrawnMonth,
};
pub use application::ports::harvest_calendar::{Harvest, HarvestCalendar};
pub use application::ports::partner_names::PartnerNames;
pub use application::ports::product_catalog::{Product, ProductCatalog, ProductMeasure};
pub use application::ports::stock_figures::{GrainStock, StockFigures, ThirdPartyGrain};
pub use application::ports::weighing_figures::{WeighedMonth, WeighingFigures};
pub use application::queries::company_dashboard::CompanyDashboard;
pub use enterprise::value_objects::crop::CROPS;
pub use enterprise::value_objects::formula::StockOwner;
pub use enterprise::value_objects::month_window::MonthWindow;
pub use infra::database::company_dashboards::{
    find_cards_naming_accounts, find_company_dashboards,
};
pub use infra::events::subscribers;
pub use infra::http::{ApiDoc, router};

pub const PERMISSIONS: &[&str] = &[];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    async fn insert(
        pool: &PgPool,
        company_id: Uuid,
        user_id: Uuid,
        version: i32,
        layout: &str,
    ) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO dashboard.dashboards
               (id, company_id, user_id, version, layout_schema, layout, created_at, updated_at)
             VALUES ($1, $2, $3, $4, 1, $5::jsonb, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(user_id)
        .bind(version)
        .bind(layout)
        .execute(pool)
        .await
        .map(|_| ())
    }

    #[sqlx::test(migrations = false)]
    async fn the_table_refuses_a_second_row_and_a_bad_one(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let (company_id, user_id) = (Uuid::now_v7(), Uuid::now_v7());
        let empty = r#"{"cards":[]}"#;

        insert(&pool, company_id, user_id, 1, empty).await.unwrap();

        assert!(insert(&pool, company_id, user_id, 1, empty).await.is_err());
        let other = Uuid::now_v7();
        assert!(insert(&pool, company_id, other, 0, empty).await.is_err());
        assert!(insert(&pool, company_id, other, 1, "[]").await.is_err());
    }

    #[sqlx::test(migrations = false)]
    async fn the_migration_goes_down_and_up_again(pool: PgPool) {
        migrate(&pool).await.unwrap();
        migrate(&pool).await.unwrap();

        sqlx::migrate!().undo(&pool, 0).await.unwrap();
        let tables: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_tables
             WHERE schemaname = 'dashboard' AND tablename <> '_sqlx_migrations'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(tables, 0);

        migrate(&pool).await.unwrap();
        insert(&pool, Uuid::now_v7(), Uuid::now_v7(), 1, r#"{"cards":[]}"#)
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn counts_the_saved_cards_that_name_an_account(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let (company_id, one, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let (named, unnamed) = (Uuid::now_v7(), Uuid::now_v7());
        let balance = |account: Uuid| {
            format!(
                r#"{{"metric":"finance.account_balance","params":{{"account_id":"{account}"}}}}"#
            )
        };
        let twice_in_a_formula = format!(
            r#"{{"kind":"number","formula":{{"op":"subtract","left":{0},"right":{0}}}}}"#,
            balance(named)
        );
        let chart =
            format!(r#"{{"kind":"chart","ready":{{"options":{{"account_id":"{named}"}}}}}}"#);
        let titled = format!(r#"{{"kind":"number","title":"{named}"}}"#);
        let layout = format!(r#"{{"cards":[{twice_in_a_formula},{chart},{titled}]}}"#);
        insert(&pool, company_id, one, 1, &layout).await.unwrap();
        let single = format!(r#"{{"cards":[{chart}]}}"#);
        insert(&pool, company_id, other, 1, &single).await.unwrap();
        insert(&pool, Uuid::now_v7(), Uuid::now_v7(), 1, &single)
            .await
            .unwrap();

        let found = find_cards_naming_accounts(&pool, company_id, &[named, unnamed])
            .await
            .unwrap();

        assert_eq!(found, [(one, named, 2), (other, named, 1)]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_export_pages_every_dashboard_of_one_company(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        for _ in 0..201 {
            insert(&pool, company_id, Uuid::now_v7(), 1, r#"{"cards":[]}"#)
                .await
                .unwrap();
        }
        insert(&pool, Uuid::now_v7(), Uuid::now_v7(), 1, r#"{"cards":[]}"#)
            .await
            .unwrap();

        let (first, more) = find_company_dashboards(&pool, company_id, 1).await.unwrap();
        let (second, end) = find_company_dashboards(&pool, company_id, 2).await.unwrap();

        assert_eq!((first.len(), more), (200, true));
        assert_eq!((second.len(), end), (1, false));
        assert!(!first.iter().any(|row| row.user_id == second[0].user_id));
    }
}
