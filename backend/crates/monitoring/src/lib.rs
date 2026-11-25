mod application;
mod enterprise;
mod infra;

use shared_kernel::value_objects::CompanyKind;
use sqlx::{Acquire, Postgres};

pub use application::gateways::media_server::{LivePath, MediaServer};
pub use application::repositories::traits::stream_event_repository::PruneCount;
pub use application::usecases::stream_event::watch::WatchSummary;
pub use infra::database::export::export_company;
pub use infra::events::subscribers;
pub use infra::gateways::mediamtx::MediaMtxGateway;
pub use infra::http::{ApiDoc, internal_router, router};
pub use infra::jobs::{StreamWatch, prune_stream_events};
pub use infra::{InternalReaderSettings, MediaSettings};

pub const PERMISSIONS: &[&str] = &[
    "camera:create",
    "camera:read",
    "camera:update",
    "camera:delete",
    "camera:watch",
];

pub const COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];

pub const MEDIA_AUTH_PATH: &str = infra::http::MEDIA_AUTH_PATH;

pub async fn migrate(db: impl Acquire<'_, Database = Postgres>) -> sqlx::Result<()> {
    sqlx::migrate!().run(db).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn exports_the_slice_1_camera_permissions() {
        assert_eq!(
            PERMISSIONS,
            [
                "camera:create",
                "camera:read",
                "camera:update",
                "camera:delete",
                "camera:watch"
            ]
        );
    }

    #[test]
    fn serves_farms_and_grain_merchants() {
        assert_eq!(
            COMPANY_KINDS,
            [CompanyKind::Farm, CompanyKind::GrainMerchant]
        );
    }

    async fn camera(pool: &PgPool) -> (Uuid, Uuid) {
        let (id, company_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO monitoring.cameras
               (id, company_id, name, publish_secret_hash, secret_rotated_at, created_at)
             VALUES ($1, $2, 'Portaria', $3, now(), now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(HASH)
        .execute(pool)
        .await
        .unwrap();
        (id, company_id)
    }

    async fn event(
        pool: &PgPool,
        (camera_id, company_id): (Uuid, Uuid),
        kind: &str,
        reason: Option<&str>,
        has_audio: Option<bool>,
    ) -> Option<String> {
        sqlx::query(
            "INSERT INTO monitoring.camera_stream_events
               (id, company_id, camera_id, kind, reason, has_audio, occurred_at)
             VALUES ($1, $2, $3, $4, $5, $6, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(camera_id)
        .bind(kind)
        .bind(reason)
        .bind(has_audio)
        .execute(pool)
        .await
        .err()
        .and_then(|error| {
            error
                .as_database_error()
                .and_then(|error| error.code())
                .map(|code| code.to_string())
        })
    }

    #[sqlx::test(migrations = false)]
    async fn migrate_keeps_its_history_in_the_monitoring_schema(pool: PgPool) {
        migrate(&pool).await.unwrap();

        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('monitoring._sqlx_migrations')::text")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(table.as_deref(), Some("monitoring._sqlx_migrations"));
    }

    #[sqlx::test(migrations = false)]
    async fn a_rejection_without_reason_is_refused(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let camera = camera(&pool).await;

        assert_eq!(
            event(&pool, camera, "publish_rejected", None, None)
                .await
                .as_deref(),
            Some("23514")
        );
        assert_eq!(
            event(
                &pool,
                camera,
                "publish_rejected",
                Some("media_server_unreachable"),
                None
            )
            .await
            .as_deref(),
            Some("23514")
        );
        assert_eq!(
            event(
                &pool,
                camera,
                "publish_rejected",
                Some("invalid_credential"),
                None
            )
            .await,
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_kind_reason_and_audio_checks_hold(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let camera = camera(&pool).await;

        for (kind, reason, has_audio) in [
            ("publish_started", None, None),
            ("publish_started", Some("invalid_credential"), Some(true)),
            ("publish_stopped", None, Some(false)),
            ("publish_stopped", Some("camera_removed"), None),
            ("publish_paused", None, None),
            ("publish_rejected", Some("other"), None),
        ] {
            assert_eq!(
                event(&pool, camera, kind, reason, has_audio)
                    .await
                    .as_deref(),
                Some("23514"),
                "{kind} {reason:?} {has_audio:?}"
            );
        }
        assert_eq!(
            event(&pool, camera, "publish_started", None, Some(false)).await,
            None
        );
        assert_eq!(
            event(
                &pool,
                camera,
                "publish_stopped",
                Some("media_server_unreachable"),
                None
            )
            .await,
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_of_an_unknown_camera_or_of_another_company_is_refused(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let (camera_id, _) = camera(&pool).await;

        assert_eq!(
            event(
                &pool,
                (camera_id, Uuid::now_v7()),
                "publish_started",
                None,
                Some(false)
            )
            .await
            .as_deref(),
            Some("23503")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_camera_checks_hold(pool: PgPool) {
        migrate(&pool).await.unwrap();

        for (name, location, retention, hash) in [
            ("", None, 7, HASH),
            (&"a".repeat(101) as &str, None, 7, HASH),
            ("Portaria", Some(&"b".repeat(101) as &str), 7, HASH),
            ("Portaria", None, 0, HASH),
            ("Portaria", None, 31, HASH),
            ("Portaria", None, 7, "ABC"),
        ] {
            let error = sqlx::query(
                "INSERT INTO monitoring.cameras
                   (id, company_id, name, location, retention_days, publish_secret_hash,
                    secret_rotated_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, now(), now())",
            )
            .bind(Uuid::now_v7())
            .bind(Uuid::now_v7())
            .bind(name)
            .bind(location)
            .bind(retention as i16)
            .bind(hash)
            .execute(&pool)
            .await
            .unwrap_err();
            assert_eq!(
                error
                    .as_database_error()
                    .and_then(|error| error.code())
                    .as_deref(),
                Some("23514")
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_event_text_limits_and_the_name_index_hold(pool: PgPool) {
        migrate(&pool).await.unwrap();
        let (camera_id, company_id) = camera(&pool).await;

        for (codec, ip) in [
            ("c".repeat(33), None),
            (String::new(), Some("1".repeat(65))),
        ] {
            let code = sqlx::query(
                "INSERT INTO monitoring.camera_stream_events
                   (id, company_id, camera_id, kind, has_audio, codec, remote_ip, occurred_at)
                 VALUES ($1, $2, $3, 'publish_started', false, NULLIF($4, ''), $5, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(camera_id)
            .bind(codec)
            .bind(ip)
            .execute(&pool)
            .await
            .unwrap_err();
            assert_eq!(
                code.as_database_error()
                    .and_then(|error| error.code())
                    .as_deref(),
                Some("23514")
            );
        }

        let insert = |id: Uuid, deleted: bool| {
            let pool = pool.clone();
            async move {
                sqlx::query(
                    "INSERT INTO monitoring.cameras
                       (id, company_id, name, publish_secret_hash, secret_rotated_at, created_at, deleted_at)
                     VALUES ($1, $2, 'Portaria', $3, now(), now(), CASE WHEN $4 THEN now() END)",
                )
                .bind(id)
                .bind(company_id)
                .bind(HASH)
                .bind(deleted)
                .execute(&pool)
                .await
            }
        };
        let duplicate = insert(Uuid::now_v7(), false).await.unwrap_err();
        assert_eq!(
            duplicate
                .as_database_error()
                .and_then(|error| error.code())
                .as_deref(),
            Some("23505")
        );
        insert(Uuid::now_v7(), true).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_down_migration_drops_what_the_up_one_creates(pool: PgPool) {
        migrate(&pool).await.unwrap();

        sqlx::raw_sql(include_str!(
            "../migrations/20261125120000_create_monitoring_tables.down.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();

        let tables: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM information_schema.tables
             WHERE table_schema = 'monitoring' AND table_name <> '_sqlx_migrations'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(tables, 0);
    }
}
