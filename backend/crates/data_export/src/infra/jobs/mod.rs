use std::sync::Arc;

use shared_kernel::{Caller, RunFailures, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::ports::company_data_source::CompanyDataSource;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::usecases::company_export::build::{
    BuildCompanyExportsRequest, BuildCompanyExportsUseCase,
};
use crate::application::usecases::company_export::expire::{
    ExpireCompanyExportsRequest, ExpireCompanyExportsUseCase,
};
use crate::enterprise::value_objects::company_export::export_status::ExportStatus;
use crate::infra::database::company_export_repository::PgCompanyExportRepository;
use shared_kernel::storage::FileStorage;

pub async fn build_company_exports(
    pool: PgPool,
    request_id: Option<Uuid>,
    company_directory: Arc<dyn CompanyDirectory>,
    company_data_sources: Vec<Arc<dyn CompanyDataSource>>,
    file_storage: Arc<dyn FileStorage>,
) -> Result<usize, UseCaseError> {
    let usecase = BuildCompanyExportsUseCase::new(
        Arc::new(PgCompanyExportRepository::new(pool)),
        company_directory,
        company_data_sources,
        file_storage,
    );
    let response = usecase
        .handle(&Caller::system(request_id), BuildCompanyExportsRequest)
        .await?;
    Ok(response
        .data
        .iter()
        .filter(|export| export.status() != ExportStatus::Building)
        .count())
}

pub async fn expire_company_exports(
    pool: PgPool,
    request_id: Option<Uuid>,
    file_storage: Arc<dyn FileStorage>,
) -> Result<usize, UseCaseError> {
    let usecase = ExpireCompanyExportsUseCase::new(
        Arc::new(PgCompanyExportRepository::new(pool)),
        file_storage,
    );
    let response = usecase
        .handle(&Caller::system(request_id), ExpireCompanyExportsRequest)
        .await?;
    RunFailures::check(response.failures)?;
    Ok(response.data.len())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::Actor;
    use shared_kernel::events::{ActionPerformed, InboxEntry};

    use super::*;
    use crate::application::ports::fakes::company_data_source::FakeCompanyDataSource;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
    use crate::enterprise::entities::company_export::tests::file_of;
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};
    use crate::infra::database::testing::{migrate, outbox_types};
    use shared_kernel::storage::InMemoryFileStorage;

    async fn registered(pool: &PgPool) -> CompanyExport {
        let export = CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Cerealista Boa Safra".to_string(),
            requested_by: Uuid::now_v7(),
            owner_ids: Vec::new(),
        })
        .unwrap();
        PgCompanyExportRepository::new(pool.clone())
            .register(
                &export,
                &ActionPerformed::new(
                    &Actor::system(None, export.company_id()),
                    "data_export.company_export.register",
                    "company_export",
                    export.id(),
                ),
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "data_export.CompanyExportRequested",
                },
            )
            .await
            .unwrap();
        export
    }

    async fn status_of(pool: &PgPool, export: &CompanyExport) -> String {
        sqlx::query_scalar("SELECT status FROM data_export.company_exports WHERE id = $1")
            .bind(export.id())
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_build_job_stores_the_zip_and_publishes_that_it_is_ready(pool: PgPool) {
        migrate(&pool).await;
        let export = registered(&pool).await;
        let storage = Arc::new(InMemoryFileStorage::default());

        let built = build_company_exports(
            pool.clone(),
            None,
            Arc::new(FakeCompanyDirectory::with(
                export.company_id(),
                "11222333000181",
            )),
            vec![Arc::new(FakeCompanyDataSource::new(
                "balanca",
                &[("balanca/tickets.csv", b"\xef\xbb\xbfId\r\n")],
            ))],
            storage.clone(),
        )
        .await
        .unwrap();

        assert_eq!(built, 1);
        assert_eq!(status_of(&pool, &export).await, "ready");
        assert!(storage.object(&export.storage_key()).is_some());
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed", "CompanyExportReady"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_build_job_counts_a_failed_attempt_and_publishes_nothing(pool: PgPool) {
        migrate(&pool).await;
        let export = registered(&pool).await;
        let source = Arc::new(FakeCompanyDataSource::new("estoque", &[]));
        source.fail(true);

        let built = build_company_exports(
            pool.clone(),
            None,
            Arc::new(FakeCompanyDirectory::with(
                export.company_id(),
                "11222333000181",
            )),
            vec![source],
            Arc::new(InMemoryFileStorage::default()),
        )
        .await
        .unwrap();

        assert_eq!(built, 0);
        assert_eq!(status_of(&pool, &export).await, "building");
        let attempts: i32 =
            sqlx::query_scalar("SELECT attempts FROM data_export.company_exports WHERE id = $1")
                .bind(export.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(attempts, 1);
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed"]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_build_job_waits_before_trying_a_failed_export_again(pool: PgPool) {
        migrate(&pool).await;
        let export = registered(&pool).await;
        let source = Arc::new(FakeCompanyDataSource::new("estoque", &[]));
        source.fail(true);
        let run = || {
            build_company_exports(
                pool.clone(),
                None,
                Arc::new(FakeCompanyDirectory::with(
                    export.company_id(),
                    "11222333000181",
                )),
                vec![source.clone()],
                Arc::new(InMemoryFileStorage::default()),
            )
        };
        run().await.unwrap();

        run().await.unwrap();

        assert_eq!(source.calls().len(), 1);
        let (attempts, waits): (i32, bool) = sqlx::query_as(
            "SELECT attempts, next_attempt_at > now() + interval '50 seconds'
             FROM data_export.company_exports WHERE id = $1",
        )
        .bind(export.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(attempts, 1);
        assert!(waits);
    }

    #[sqlx::test(migrations = false)]
    async fn the_expiry_job_deletes_the_files_whose_30_days_passed(pool: PgPool) {
        migrate(&pool).await;
        let mut export = registered(&pool).await;
        let file = file_of(&export);
        export
            .mark_ready(file, Utc::now() - TimeDelta::days(31))
            .unwrap();
        PgCompanyExportRepository::new(pool.clone())
            .save_ready(
                &export,
                &ActionPerformed::new(
                    &Actor::system(None, export.company_id()),
                    "data_export.company_export.build",
                    "company_export",
                    export.id(),
                ),
                &[],
            )
            .await
            .unwrap();
        let storage = Arc::new(InMemoryFileStorage::with(&export.storage_key(), b"zip"));

        storage.fail_deletes(true);

        let failed = expire_company_exports(pool.clone(), None, storage.clone())
            .await
            .unwrap_err();

        assert!(format!("{failed:?}").contains("RunFailures"), "{failed:?}");
        assert_eq!(status_of(&pool, &export).await, "ready");
        storage.fail_deletes(false);

        let expired = expire_company_exports(pool.clone(), None, storage.clone())
            .await
            .unwrap();

        assert_eq!(expired, 1);
        assert_eq!(status_of(&pool, &export).await, "expired");
        assert!(storage.keys().is_empty());
    }
}
