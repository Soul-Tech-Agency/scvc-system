mod company_export;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use serde::Deserialize;
use sqlx::PgPool;
use utoipa::{IntoParams, OpenApi};

use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::application::usecases::company_export::download::DownloadCompanyExportUseCase;
use crate::application::usecases::company_export::list::ListCompanyExportsUseCase;
use crate::infra::database::company_export_repository::PgCompanyExportRepository;
use shared_kernel::storage::FileStorage;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

struct UseCases {
    list_company_exports: ListCompanyExportsUseCase,
    download_company_export: DownloadCompanyExportUseCase,
}

type DataExportState = axum::extract::State<Arc<UseCases>>;

pub fn router(pool: PgPool, file_storage: Arc<dyn FileStorage>) -> Router {
    let company_exports: Arc<dyn CompanyExportRepository> =
        Arc::new(PgCompanyExportRepository::new(pool));
    let usecases = UseCases {
        list_company_exports: ListCompanyExportsUseCase::new(company_exports.clone()),
        download_company_export: DownloadCompanyExportUseCase::new(company_exports, file_storage),
    };

    Router::new()
        .route("/company-exports", get(company_export::list))
        .route(
            "/company-exports/{id}/download",
            get(company_export::download),
        )
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(company_export::list, company_export::download),
    components(schemas(
        company_export::CompanyExportStatus,
        company_export::CompanyExportData,
        company_export::CompanyExportListBody,
    )),
    tags((name = "data_export", description = "The .zip with a purged company's data, for each one who owned it when the purge was requested"))
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use axum::body::{Body, to_bytes};
    use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE};
    use axum::http::{Request, StatusCode};
    use chrono::{TimeDelta, Utc};
    use serde_json::Value;
    use shared_kernel::events::{ActionPerformed, InboxEntry};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::company_export::tests::file_of;
    use crate::enterprise::entities::company_export::{CompanyExport, NewCompanyExport};
    use crate::enterprise::value_objects::company_export::refusal::Refusal;
    use crate::infra::database::testing::migrate;
    use shared_kernel::storage::InMemoryFileStorage;

    const ZIP: &[u8] = b"PK\x03\x04 the company zip";

    struct Reply {
        status: StatusCode,
        headers: axum::http::HeaderMap,
        body: Vec<u8>,
    }

    impl Reply {
        fn json(&self) -> Value {
            serde_json::from_slice(&self.body).unwrap()
        }
    }

    async fn send(app: &Router, caller: Caller, uri: &str) -> Reply {
        let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        request.extensions_mut().insert(caller);
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Reply {
            status,
            headers,
            body,
        }
    }

    fn user(user_id: Uuid) -> Caller {
        Caller::new(None, CallerKind::User(user_id))
    }

    async fn saved(
        repository: &PgCompanyExportRepository,
        requested_by: Uuid,
        ready_at: Option<chrono::DateTime<Utc>>,
    ) -> CompanyExport {
        saved_of(repository, &[requested_by], ready_at).await
    }

    async fn saved_of(
        repository: &PgCompanyExportRepository,
        owner_ids: &[Uuid],
        ready_at: Option<chrono::DateTime<Utc>>,
    ) -> CompanyExport {
        let mut export = CompanyExport::new(NewCompanyExport {
            company_id: Uuid::now_v7(),
            purge_request_id: Uuid::now_v7(),
            company_name: "Fazenda Santa Rita".to_string(),
            requested_by: owner_ids[0],
            owner_ids: owner_ids.to_vec(),
        })
        .unwrap();
        let action = ActionPerformed::new(
            &Actor::system(None, export.company_id()),
            "data_export.company_export.register",
            "company_export",
            export.id(),
        );
        repository
            .register(
                &export,
                &action,
                &InboxEntry {
                    event_id: Uuid::now_v7(),
                    subscriber: "data_export.CompanyExportRequested",
                },
            )
            .await
            .unwrap();
        if let Some(ready_at) = ready_at {
            let file = file_of(&export);
            export.mark_ready(file, ready_at).unwrap();
            repository.save_ready(&export, &action, &[]).await.unwrap();
        }
        export
    }

    async fn setup(pool: &PgPool) -> (PgCompanyExportRepository, Arc<InMemoryFileStorage>) {
        migrate(pool).await;
        (
            PgCompanyExportRepository::new(pool.clone()),
            Arc::new(InMemoryFileStorage::default()),
        )
    }

    #[sqlx::test(migrations = false)]
    async fn lists_the_exports_the_user_asked_for_without_the_storage_key(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let building = saved(&repository, ana, None).await;
        let ready = saved(&repository, ana, Some(Utc::now())).await;
        saved(&repository, Uuid::now_v7(), Some(Utc::now())).await;
        let app = router(pool, storage);

        let reply = send(&app, user(ana), "/company-exports?page=1&per_page=20").await;

        assert_eq!(reply.status, StatusCode::OK);
        let body = reply.json();
        assert_eq!(body["meta"]["total"], 2);
        let data = body["data"].as_array().unwrap();
        assert_eq!(data[0]["id"], ready.id().to_string());
        assert_eq!(data[0]["company_name"], "Fazenda Santa Rita");
        assert_eq!(data[0]["status"], "ready");
        assert_eq!(data[0]["size_bytes"], 2048);
        assert!(data[0]["ready_at"].is_string());
        assert!(data[0]["expires_at"].is_string());
        assert_eq!(data[1]["id"], building.id().to_string());
        assert_eq!(data[1]["status"], "building");
        assert!(data[1]["size_bytes"].is_null());
        assert!(
            !String::from_utf8(reply.body.clone())
                .unwrap()
                .contains("company-exports/")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_refused_export_lists_with_why_its_file_is_not_going_to_be_built(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let mut refused = saved(&repository, ana, None).await;
        refused
            .record_failure(&Refusal::TooLarge.key(), Utc::now())
            .unwrap();
        repository.save_failure(&refused, None).await.unwrap();
        let mut failed = saved(&repository, ana, None).await;
        failed
            .record_failure("source:fiscal/unexpected", Utc::now())
            .unwrap();
        repository.save_failure(&failed, None).await.unwrap();
        let app = router(pool, storage);

        let reply = send(&app, user(ana), "/company-exports").await;

        let body = reply.json();
        assert_eq!(body["data"][0]["id"], failed.id().to_string());
        assert!(body["data"][0]["refusal"].is_null());
        assert_eq!(body["data"][1]["status"], "building");
        assert_eq!(
            body["data"][1]["refusal"],
            "Esta companhia tem dados demais para um arquivo só, por isso ele não foi montado. \
             Nada foi apagado. Fale com o suporte."
        );
        assert!(!body.to_string().contains("last_error"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_ready_export_past_its_expires_at_lists_as_expired_without_its_size(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        saved(&repository, ana, Some(Utc::now() - TimeDelta::days(31))).await;
        let app = router(pool, storage);

        let reply = send(&app, user(ana), "/company-exports").await;

        assert_eq!(reply.status, StatusCode::OK);
        let body = reply.json();
        assert_eq!(body["data"][0]["status"], "expired");
        assert!(body["data"][0]["size_bytes"].is_null());
        assert!(body["data"][0]["ready_at"].is_string());
        assert!(body["data"][0]["expires_at"].is_string());
    }

    #[sqlx::test(migrations = false)]
    async fn a_ready_export_reads_as_expired_from_its_expires_at_while_its_row_and_file_wait_for_the_job(
        pool: PgPool,
    ) {
        use crate::infra::jobs::expire_company_exports;

        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let export = saved(&repository, ana, Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool.clone(), storage.clone());
        let download = format!("/company-exports/{}/download", export.id());
        let stored_status = || async {
            sqlx::query_scalar::<_, String>(
                "SELECT status FROM data_export.company_exports WHERE id = $1",
            )
            .bind(export.id())
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let stored_files = || async {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM data_export.export_files WHERE export_id = $1",
            )
            .bind(export.id())
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        let fresh = send(&app, user(ana), "/company-exports").await.json();
        assert_eq!(fresh["data"][0]["status"], "ready");
        assert_eq!(fresh["data"][0]["size_bytes"], 2048);
        assert_eq!(
            send(&app, user(ana), &download).await.status,
            StatusCode::OK
        );

        sqlx::query(
            "UPDATE data_export.company_exports
             SET ready_at = ready_at - interval '31 days', expires_at = expires_at - interval '31 days'
             WHERE id = $1",
        )
        .bind(export.id())
        .execute(&pool)
        .await
        .unwrap();
        let stale = send(&app, user(ana), "/company-exports").await.json();

        assert_eq!(stale["data"][0]["status"], "expired");
        assert!(stale["data"][0]["size_bytes"].is_null());
        assert!(stale["data"][0]["ready_at"].is_string());
        assert!(stale["data"][0]["expires_at"].is_string());
        assert_eq!(stale["meta"]["total"], 1);
        assert_eq!(
            send(&app, user(ana), &download).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(stored_status().await, "ready");
        assert_eq!(stored_files().await, 1);
        assert!(storage.object(&export.storage_key()).is_some());

        let expired = expire_company_exports(pool.clone(), None, storage.clone())
            .await
            .unwrap();

        assert_eq!(expired, 1);
        assert_eq!(stored_status().await, "expired");
        assert_eq!(stored_files().await, 0);
        assert!(storage.keys().is_empty());
        let after = send(&app, user(ana), "/company-exports").await.json();
        assert_eq!(after["data"][0], stale["data"][0]);
    }

    #[sqlx::test(migrations = false)]
    async fn another_users_stale_export_is_not_listed(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        saved(
            &repository,
            Uuid::now_v7(),
            Some(Utc::now() - TimeDelta::days(31)),
        )
        .await;
        let app = router(pool, storage);

        let reply = send(&app, user(Uuid::now_v7()), "/company-exports").await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["meta"]["total"], 0);
        assert_eq!(reply.json()["data"], serde_json::json!([]));
    }

    #[sqlx::test(migrations = false)]
    async fn listing_needs_a_logged_in_user(pool: PgPool) {
        let (_, storage) = setup(&pool).await;
        let app = router(pool, storage);

        let reply = send(
            &app,
            Caller::new(None, CallerKind::Anonymous),
            "/company-exports",
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.json()["error"]["code"], "unauthenticated");
    }

    #[sqlx::test(migrations = false)]
    async fn the_requester_downloads_the_zip_as_an_attachment(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let export = saved(&repository, ana, Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool, storage);

        let reply = send(
            &app,
            user(ana),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, ZIP);
        assert_eq!(reply.headers[CONTENT_TYPE], "application/zip");
        assert_eq!(
            reply.headers[CONTENT_DISPOSITION],
            "attachment; filename=\"Fazenda-Santa-Rita-11222333000181-2026-10-15.zip\""
        );
        assert_eq!(reply.headers[CONTENT_LENGTH], ZIP.len().to_string());
        assert_eq!(reply.headers[CACHE_CONTROL], "no-store");
    }

    #[sqlx::test(migrations = false)]
    async fn each_owner_downloads_until_his_account_is_purged(pool: PgPool) {
        use shared_kernel::events::{EventEnvelope, UserPurged};

        let (repository, storage) = setup(&pool).await;
        let (ana, bruno, member) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let export = saved_of(&repository, &[ana, bruno], Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool.clone(), storage.clone());
        let uri = format!("/company-exports/{}/download", export.id());
        let subscribers = crate::subscribers(pool, storage.clone());
        let user_purged = subscribers
            .iter()
            .find(|subscriber| subscriber.name() == "data_export.UserPurged")
            .unwrap();

        let of_bruno = send(&app, user(bruno), &uri).await;
        assert_eq!(of_bruno.status, StatusCode::OK);
        assert_eq!(of_bruno.body, ZIP);
        assert_eq!(of_bruno.headers[CACHE_CONTROL], "no-store");
        let listed = send(&app, user(bruno), "/company-exports").await.json();
        assert_eq!(listed["data"][0]["id"], export.id().to_string());
        assert_eq!(
            send(&app, user(member), &uri).await.status,
            StatusCode::NOT_FOUND
        );
        let nothing = send(&app, user(member), "/company-exports").await.json();
        assert_eq!(nothing["meta"]["total"], 0);

        let purged = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id: ana });
        user_purged.handle(&purged).await.unwrap();

        assert_eq!(
            send(&app, user(ana), &uri).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(send(&app, user(bruno), &uri).await.status, StatusCode::OK);

        let purged = EventEnvelope::new(&Caller::system(None), &UserPurged { user_id: bruno });
        user_purged.handle(&purged).await.unwrap();

        assert_eq!(
            send(&app, user(bruno), &uri).await.status,
            StatusCode::NOT_FOUND
        );
        assert!(storage.keys().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn anyone_else_gets_not_found(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let export = saved(&repository, Uuid::now_v7(), Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool, storage);

        let reply = send(
            &app,
            user(Uuid::now_v7()),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.json()["error"]["code"], "not_found");
    }

    #[sqlx::test(migrations = false)]
    async fn after_30_days_the_download_is_not_found(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let export = saved(&repository, ana, Some(Utc::now() - TimeDelta::days(30))).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool, storage);

        let reply = send(
            &app,
            user(ana),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn a_malformed_id_is_a_bad_request(pool: PgPool) {
        let (_, storage) = setup(&pool).await;
        let app = router(pool, storage);

        let reply = send(&app, user(Uuid::now_v7()), "/company-exports/abc/download").await;

        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json()["error"]["code"], "bad_request");
    }

    struct UnsizedStorage(InMemoryFileStorage);

    #[async_trait::async_trait]
    impl FileStorage for UnsizedStorage {
        async fn put(
            &self,
            key: &str,
            body: shared_kernel::storage::ByteStream,
        ) -> Result<(), shared_kernel::UseCaseError> {
            self.0.put(key, body).await
        }

        async fn get(
            &self,
            key: &str,
        ) -> Result<Option<shared_kernel::storage::StoredFile>, shared_kernel::UseCaseError>
        {
            Ok(self.0.get(key).await?.map(|mut file| {
                file.size_bytes = None;
                file
            }))
        }

        async fn delete(&self, key: &str) -> Result<(), shared_kernel::UseCaseError> {
            self.0.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, shared_kernel::UseCaseError> {
            self.0.delete_prefix(prefix).await
        }
    }

    fn integration(key_id: Uuid) -> Caller {
        Caller::new(None, CallerKind::Integration(key_id))
    }

    #[sqlx::test(migrations = false)]
    async fn an_integration_key_is_forbidden_on_both_routes(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let export = saved(&repository, Uuid::now_v7(), Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool, storage);

        for uri in [
            "/company-exports".to_string(),
            format!("/company-exports/{}/download", export.id()),
        ] {
            let reply = send(&app, integration(Uuid::now_v7()), &uri).await;

            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{uri}");
            assert_eq!(reply.json()["error"]["code"], "forbidden");
            assert!(!String::from_utf8_lossy(&reply.body).contains(".zip"));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn downloading_needs_a_logged_in_user(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let export = saved(&repository, Uuid::now_v7(), Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        let app = router(pool, storage);

        let reply = send(
            &app,
            Caller::new(None, CallerKind::Anonymous),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.json()["error"]["code"], "unauthenticated");
        assert!(reply.headers.get(CONTENT_DISPOSITION).is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_page_is_unprocessable_and_a_malformed_one_is_a_bad_request(pool: PgPool) {
        let (_, storage) = setup(&pool).await;
        let app = router(pool, storage);
        let ana = Uuid::now_v7();

        for query in ["page=0", "per_page=0", "per_page=101"] {
            let reply = send(&app, user(ana), &format!("/company-exports?{query}")).await;

            assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
            assert_eq!(reply.json()["error"]["code"], "invalid");
            assert!(reply.json()["error"]["field"].is_string());
        }
        for query in ["page=abc", "per_page=-1"] {
            let reply = send(&app, user(ana), &format!("/company-exports?{query}")).await;

            assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{query}");
            assert_eq!(reply.json()["error"]["code"], "bad_request");
        }
        let reply = send(&app, user(ana), "/company-exports?per_page=100").await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.json()["meta"]["per_page"], 100);
    }

    #[sqlx::test(migrations = false)]
    async fn the_list_shows_only_the_documented_fields(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let mut expired = saved(&repository, ana, Some(Utc::now() - TimeDelta::days(31))).await;
        expired.expire().unwrap();
        repository
            .save_expired(
                &expired,
                &ActionPerformed::new(
                    &Actor::system(None, expired.company_id()),
                    "data_export.company_export.expire",
                    "company_export",
                    expired.id(),
                ),
            )
            .await
            .unwrap();
        saved(&repository, ana, Some(Utc::now())).await;
        saved(&repository, ana, None).await;
        let app = router(pool, storage);

        let reply = send(&app, user(ana), "/company-exports").await;

        assert_eq!(reply.status, StatusCode::OK);
        let body = reply.json();
        let data = body["data"].as_array().unwrap();
        assert_eq!(data.len(), 3);
        for item in data {
            let mut fields: Vec<&str> = item
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            fields.sort_unstable();
            assert_eq!(
                fields,
                [
                    "company_name",
                    "expires_at",
                    "id",
                    "ready_at",
                    "refusal",
                    "size_bytes",
                    "status"
                ]
            );
        }
        let statuses: Vec<&str> = data
            .iter()
            .map(|item| item["status"].as_str().unwrap())
            .collect();
        assert_eq!(statuses, ["building", "ready", "expired"]);
        assert!(data[2]["size_bytes"].is_null());
        assert!(data[2]["ready_at"].is_string());
        let text = String::from_utf8(reply.body.clone()).unwrap();
        assert!(!text.contains(".zip"));
        assert!(!text.contains("sha256"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_building_an_expired_and_a_file_less_export_are_all_not_found(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let building = saved(&repository, ana, None).await;
        let mut expired = saved(&repository, ana, Some(Utc::now() - TimeDelta::days(31))).await;
        storage.insert(&expired.storage_key(), ZIP);
        expired.expire().unwrap();
        repository
            .save_expired(
                &expired,
                &ActionPerformed::new(
                    &Actor::system(None, expired.company_id()),
                    "data_export.company_export.expire",
                    "company_export",
                    expired.id(),
                ),
            )
            .await
            .unwrap();
        let missing = saved(&repository, ana, Some(Utc::now())).await;
        let app = router(pool, storage);

        for export in [&building, &expired, &missing] {
            let reply = send(
                &app,
                user(ana),
                &format!("/company-exports/{}/download", export.id()),
            )
            .await;

            assert_eq!(reply.status, StatusCode::NOT_FOUND);
            assert_eq!(reply.json()["error"]["code"], "not_found");
            assert!(reply.headers.get(CONTENT_DISPOSITION).is_none());
        }
        let unknown = send(
            &app,
            user(ana),
            &format!("/company-exports/{}/download", Uuid::now_v7()),
        )
        .await;
        assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn a_storage_failure_while_downloading_is_a_bad_gateway(pool: PgPool) {
        let (repository, storage) = setup(&pool).await;
        let ana = Uuid::now_v7();
        let export = saved(&repository, ana, Some(Utc::now())).await;
        storage.insert(&export.storage_key(), ZIP);
        storage.fail_gets(true);
        let app = router(pool, storage);

        let reply = send(
            &app,
            user(ana),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::BAD_GATEWAY);
        assert_eq!(reply.json()["error"]["code"], "gateway_error");
        assert!(reply.headers.get(CONTENT_DISPOSITION).is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn the_download_has_no_content_length_when_the_storage_does_not_give_the_size(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let repository = PgCompanyExportRepository::new(pool.clone());
        let ana = Uuid::now_v7();
        let export = saved(&repository, ana, Some(Utc::now())).await;
        let storage = UnsizedStorage(InMemoryFileStorage::with(&export.storage_key(), ZIP));
        let app = router(pool, Arc::new(storage));

        let reply = send(
            &app,
            user(ana),
            &format!("/company-exports/{}/download", export.id()),
        )
        .await;

        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, ZIP);
        assert!(reply.headers.get(CONTENT_LENGTH).is_none());
        assert_eq!(reply.headers[CACHE_CONTROL], "no-store");
    }

    #[sqlx::test(migrations = false)]
    async fn an_export_goes_from_building_to_downloaded_to_expired_for_its_requester_only(
        pool: PgPool,
    ) {
        use std::io::Read;

        use crate::application::ports::company_data_source::CompanyDataSource;
        use crate::application::ports::fakes::company_data_source::FakeCompanyDataSource;
        use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
        use crate::infra::jobs::{build_company_exports, expire_company_exports};

        let (repository, storage) = setup(&pool).await;
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let export = saved(&repository, ana, None).await;
        let app = router(pool.clone(), storage.clone());
        let download = format!("/company-exports/{}/download", export.id());
        let status_of = |reply: &Reply| reply.json()["data"][0]["status"].clone();

        let waiting = send(&app, user(ana), "/company-exports").await;
        assert_eq!(status_of(&waiting), "building");
        assert_eq!(
            send(&app, user(ana), &download).await.status,
            StatusCode::NOT_FOUND
        );

        let built = build_company_exports(
            pool.clone(),
            None,
            Arc::new(FakeCompanyDirectory::with(
                export.company_id(),
                "11222333000181",
            )),
            vec![Arc::new(FakeCompanyDataSource::new(
                "balanca",
                &[(
                    "balanca/tickets.csv",
                    "\u{feff}Id;Peso líquido (kg)\r\n1;18000,5\r\n".as_bytes(),
                )],
            )) as Arc<dyn CompanyDataSource>],
            storage.clone(),
        )
        .await
        .unwrap();
        assert_eq!(built, 1);

        let ready = send(&app, user(ana), "/company-exports").await;
        assert_eq!(status_of(&ready), "ready");
        let stored = storage.object(&export.storage_key()).unwrap();
        assert_eq!(ready.json()["data"][0]["size_bytes"], stored.len());
        let zip = send(&app, user(ana), &download).await;
        assert_eq!(zip.status, StatusCode::OK);
        assert_eq!(zip.body, stored);
        assert!(
            zip.headers[CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .starts_with("attachment; filename=\"Fazenda-Santa-Rita-11222333000181-")
        );
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip.body.clone())).unwrap();
        let mut tickets = String::new();
        archive
            .by_name("balanca/tickets.csv")
            .unwrap()
            .read_to_string(&mut tickets)
            .unwrap();
        assert!(tickets.contains("18000,5"));
        assert!(archive.by_name("LEIA-ME.txt").is_ok());
        assert_eq!(
            send(&app, user(bruno), &download).await.status,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            send(&app, user(bruno), "/company-exports").await.json()["meta"]["total"],
            0
        );

        sqlx::query(
            "UPDATE data_export.company_exports
             SET ready_at = ready_at - interval '31 days', expires_at = expires_at - interval '31 days'
             WHERE id = $1",
        )
        .bind(export.id())
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            send(&app, user(ana), &download).await.status,
            StatusCode::NOT_FOUND
        );
        assert!(storage.object(&export.storage_key()).is_some());

        let expired = expire_company_exports(pool.clone(), None, storage.clone())
            .await
            .unwrap();
        assert_eq!(expired, 1);
        assert!(storage.keys().is_empty());
        let after = send(&app, user(ana), "/company-exports").await;
        assert_eq!(status_of(&after), "expired");
        assert!(after.json()["data"][0]["size_bytes"].is_null());
        assert_eq!(
            send(&app, user(ana), &download).await.status,
            StatusCode::NOT_FOUND
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_routes_only_answer_get(pool: PgPool) {
        let (_, storage) = setup(&pool).await;
        let app = router(pool, storage);
        let mut request = Request::builder()
            .method("POST")
            .uri("/company-exports")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(user(Uuid::now_v7()));

        let response = app.clone().oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[test]
    fn the_spec_documents_every_response_and_the_download_headers() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let codes = |path: &str| -> Vec<String> {
            let mut codes: Vec<String> = spec["paths"][path]["get"]["responses"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            codes.sort();
            codes
        };

        assert_eq!(
            codes("/company-exports"),
            ["200", "400", "401", "403", "422", "500"]
        );
        assert_eq!(
            codes("/company-exports/{id}/download"),
            ["200", "400", "401", "403", "404", "500", "502"]
        );
        let ok = &spec["paths"]["/company-exports/{id}/download"]["get"]["responses"]["200"];
        assert!(ok["content"]["application/zip"].is_object());
        assert!(ok["headers"]["Content-Disposition"].is_object());
        assert_eq!(ok["headers"]["Cache-Control"]["description"], "`no-store`");
        for path in ["/company-exports", "/company-exports/{id}/download"] {
            assert_eq!(
                spec["paths"][path]["get"]["security"][0]["session"],
                serde_json::json!([])
            );
            assert_eq!(spec["paths"][path]["get"]["tags"][0], "data_export");
        }
        let list =
            serde_json::to_string(&spec["components"]["schemas"]["CompanyExportData"]).unwrap();
        assert!(!list.contains("sha256"));
        assert!(!list.contains("\"key\""));
        assert!(!list.contains("\"name\""));
    }

    #[test]
    fn the_list_spec_says_a_ready_export_is_expired_from_its_expires_at_without_a_size() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        let description =
            spec["paths"]["/company-exports"]["get"]["responses"]["200"]["description"]
                .as_str()
                .unwrap();

        assert!(description.contains("`expired` from `expires_at` on"));
        assert!(description.contains("no `size_bytes`"));
    }

    #[test]
    fn every_operation_has_its_module_operation_id() {
        let spec = ApiDoc::openapi();
        let ids: Vec<String> = spec
            .paths
            .paths
            .values()
            .flat_map(|item| [&item.get, &item.post, &item.patch, &item.delete])
            .flatten()
            .filter_map(|operation| operation.operation_id.clone())
            .collect();

        assert_eq!(
            ids,
            [
                "data_export_company_export_list",
                "data_export_company_export_download"
            ]
        );
    }
}
