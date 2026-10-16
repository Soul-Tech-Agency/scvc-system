mod company_export_requested;
mod user_purged;

use std::sync::Arc;

use shared_kernel::events::{EventEnvelope, EventSubscriber};
use sqlx::PgPool;

use crate::application::gateways::file_storage::FileStorage;
use crate::application::repositories::traits::company_export_repository::CompanyExportRepository;
use crate::application::usecases::company_export::purge_user::PurgeUserExportsUseCase;
use crate::application::usecases::company_export::register::RegisterCompanyExportUseCase;
use crate::infra::database::company_export_repository::PgCompanyExportRepository;
use company_export_requested::CompanyExportRequestedSubscriber;
use user_purged::UserPurgedSubscriber;

pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let company_exports: Arc<dyn CompanyExportRepository> =
        Arc::new(PgCompanyExportRepository::new(pool));

    vec![
        Arc::new(CompanyExportRequestedSubscriber::new(
            RegisterCompanyExportUseCase::new(company_exports.clone()),
        )),
        Arc::new(UserPurgedSubscriber::new(PurgeUserExportsUseCase::new(
            company_exports,
            file_storage,
        ))),
    ]
}

fn span(subscriber: &'static str, event: &EventEnvelope) -> tracing::Span {
    tracing::info_span!(
        "subscriber",
        subscriber,
        event_id = %event.id,
        request_id = ?event.request_id
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::file_storage::FakeFileStorage;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(pool, Arc::new(FakeFileStorage::default()))
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_the_module_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                (
                    "data_export.CompanyExportRequested",
                    "CompanyExportRequested"
                ),
                ("data_export.UserPurged", "UserPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn a_payload_no_subscriber_can_decode_fails_without_showing_its_values() {
        let value = serde_json::json!(52998224725_i64);
        let payload: serde_json::Map<String, serde_json::Value> = [
            "purge_request_id",
            "company_id",
            "company_name",
            "requested_by",
            "owner_ids",
            "user_id",
        ]
        .into_iter()
        .map(|field| (field.to_string(), value.clone()))
        .collect();

        for subscriber in registered() {
            let mut event = EventEnvelope::new(
                &shared_kernel::Caller::system(None),
                &shared_kernel::events::UserPurged {
                    user_id: uuid::Uuid::now_v7(),
                },
            );
            event.event_type = subscriber.event_type().to_string();
            event.payload = serde_json::Value::Object(payload.clone());

            let error = subscriber.handle(&event).await.unwrap_err().to_string();

            assert!(
                !error.contains("52998224725"),
                "{}: {error}",
                subscriber.name()
            );
            assert!(error.starts_with("could not decode the"), "{error}");
        }
    }
}
