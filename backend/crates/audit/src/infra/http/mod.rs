mod change_record;
mod common;
mod request_record;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::actor_directory::ActorDirectory;
use crate::application::ports::pay_directory::PayDirectory;
use crate::application::repositories::traits::change_record_repository::ChangeRecordRepository;
use crate::application::repositories::traits::request_record_repository::RequestRecordRepository;
use crate::application::usecases::change_record::get::GetChangeRecordUseCase;
use crate::application::usecases::change_record::list::ListChangeRecordsUseCase;
use crate::application::usecases::request_record::get::GetRequestRecordUseCase;
use crate::application::usecases::request_record::list::ListRequestRecordsUseCase;
use crate::infra::database::change_record_repository::PgChangeRecordRepository;
use crate::infra::database::request_record_repository::PgRequestRecordRepository;

struct UseCases {
    list_request_records: ListRequestRecordsUseCase,
    get_request_record: GetRequestRecordUseCase,
    list_change_records: ListChangeRecordsUseCase,
    get_change_record: GetChangeRecordUseCase,
}

type AuditState = axum::extract::State<Arc<UseCases>>;

pub fn router(pool: PgPool, actors: Arc<dyn ActorDirectory>, pay: Arc<dyn PayDirectory>) -> Router {
    let requests: Arc<dyn RequestRecordRepository> =
        Arc::new(PgRequestRecordRepository::new(pool.clone()));
    let changes: Arc<dyn ChangeRecordRepository> = Arc::new(PgChangeRecordRepository::new(pool));

    let usecases = UseCases {
        list_request_records: ListRequestRecordsUseCase::new(requests.clone(), actors.clone()),
        get_request_record: GetRequestRecordUseCase::new(requests, actors.clone()),
        list_change_records: ListChangeRecordsUseCase::new(
            changes.clone(),
            actors.clone(),
            pay.clone(),
        ),
        get_change_record: GetChangeRecordUseCase::new(changes, actors, pay),
    };

    Router::new()
        .route("/request-records", get(request_record::list))
        .route("/request-records/{id}", get(request_record::get))
        .route("/change-records", get(change_record::list))
        .route("/change-records/{id}", get(change_record::get))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        request_record::list,
        request_record::get,
        change_record::list,
        change_record::get,
    ),
    components(schemas(
        common::ActorKindData,
        request_record::RequestRecordData,
        request_record::RequestRecordSummaryData,
        request_record::RequestRecordBody,
        request_record::RequestRecordListBody,
        change_record::ChangeRecordData,
        change_record::ChangeRecordBody,
        change_record::ChangeRecordListBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "audit", description = "Records of every request and every change"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode};
    use chrono::{TimeDelta, Utc};
    use serde_json::{Value, json};
    use shared_kernel::{Actor, Caller, CallerKind};
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::actor_directory::FakeActorDirectory;
    use crate::application::ports::fakes::pay_directory::FakePayDirectory;
    use crate::application::usecases::fixtures::{
        change_record, change_record_fields, inbox, minutes_ago, request_record,
        request_record_fields,
    };
    use crate::enterprise::entities::change_record::ChangeRecord;
    use crate::enterprise::entities::request_record::RequestRecord;
    use crate::infra::database::testing::migrate;

    enum As {
        Anonymous,
        User(Uuid),
        Owner(Uuid, Uuid),
        Member(Uuid, Uuid, &'static [&'static str]),
    }

    struct Api {
        pool: PgPool,
        directory: Arc<FakeActorDirectory>,
        pay: Arc<FakePayDirectory>,
    }

    impl Api {
        async fn new(pool: PgPool, directory: FakeActorDirectory) -> Self {
            migrate(&pool).await;
            Self {
                pool,
                directory: Arc::new(directory),
                pay: Arc::new(FakePayDirectory::default()),
            }
        }

        async fn request(&self, record: RequestRecord) -> RequestRecord {
            PgRequestRecordRepository::new(self.pool.clone())
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap()
                .unwrap()
        }

        async fn change(&self, record: ChangeRecord) -> ChangeRecord {
            PgChangeRecordRepository::new(self.pool.clone())
                .register(record, Utc::now(), &inbox())
                .await
                .unwrap()
                .unwrap()
        }

        async fn get(&self, who: As, uri: &str) -> (StatusCode, Value) {
            send(
                router(self.pool.clone(), self.directory.clone(), self.pay.clone()),
                who,
                Method::GET,
                uri,
            )
            .await
        }
    }

    async fn send(router: Router, who: As, method: Method, uri: &str) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let extensions = request.extensions_mut();
        match who {
            As::Anonymous => {
                extensions.insert(Caller::new(None, CallerKind::Anonymous));
            }
            As::User(user_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
            }
            As::Owner(user_id, company_id) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    true,
                    BTreeSet::new(),
                ));
            }
            As::Member(user_id, company_id, granted) => {
                extensions.insert(Caller::new(None, CallerKind::User(user_id)));
                extensions.insert(Actor::user(
                    None,
                    user_id,
                    company_id,
                    false,
                    granted.iter().map(|value| value.to_string()).collect(),
                ));
            }
        }

        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn encoded(time: chrono::DateTime<Utc>) -> String {
        time.with_timezone(&chrono::FixedOffset::west_opt(3 * 3600).unwrap())
            .to_rfc3339()
            .replace('+', "%2B")
    }

    #[sqlx::test(migrations = false)]
    async fn change_records_are_listed_newest_first_with_the_actor_name(pool: PgPool) {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let api = Api::new(
            pool,
            FakeActorDirectory::default().with_user(ana, "Ana Souza"),
        )
        .await;
        let older = api
            .change(
                ChangeRecord::new(change_record_fields(
                    Some(company_id),
                    CallerKind::User(ana),
                    minutes_ago(5),
                ))
                .unwrap(),
            )
            .await;
        let newer = api
            .change(
                ChangeRecord::new(change_record_fields(
                    Some(company_id),
                    CallerKind::System,
                    minutes_ago(1),
                ))
                .unwrap(),
            )
            .await;
        api.change(
            ChangeRecord::new(change_record_fields(
                Some(Uuid::now_v7()),
                CallerKind::System,
                minutes_ago(1),
            ))
            .unwrap(),
        )
        .await;
        api.change(
            ChangeRecord::new(change_record_fields(
                None,
                CallerKind::System,
                minutes_ago(1),
            ))
            .unwrap(),
        )
        .await;

        let (status, body) = api
            .get(As::Owner(Uuid::now_v7(), company_id), "/change-records")
            .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["meta"],
            json!({ "page": 1, "per_page": 20, "total": 2 })
        );
        assert_eq!(body["data"][0]["id"], newer.id().to_string());
        assert_eq!(body["data"][0]["actor_kind"], "system");
        assert_eq!(body["data"][0]["actor_id"], Value::Null);
        assert_eq!(body["data"][0]["actor_name"], Value::Null);
        let first = &body["data"][1];
        assert_eq!(first["id"], older.id().to_string());
        assert_eq!(first["actor_kind"], "user");
        assert_eq!(first["actor_id"], ana.to_string());
        assert_eq!(first["actor_name"], "Ana Souza");
        assert_eq!(first["action"], "party.partner.update");
        assert_eq!(first["entity"], "partner");
        assert_eq!(first["entity_id"], older.entity_id().to_string());
        assert_eq!(first["before"]["name"], "João");
        assert_eq!(first["after"]["name"], "João Silva");
        assert_eq!(first["request_id"], older.request_id().unwrap().to_string());
        assert_eq!(first["anonymized_at"], Value::Null);
        assert!(first["occurred_at"].is_string());
        assert!(first.get("personal_fields").is_none());
        assert!(first.get("subject_ids").is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn change_records_are_filtered_by_the_query(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let mut fields =
            change_record_fields(Some(company_id), CallerKind::System, minutes_ago(30));
        fields.action = "inventory.product.register".to_string();
        fields.entity = "product".to_string();
        let product = api.change(ChangeRecord::new(fields).unwrap()).await;
        let partner = api
            .change(
                ChangeRecord::new(change_record_fields(
                    Some(company_id),
                    CallerKind::System,
                    minutes_ago(1),
                ))
                .unwrap(),
            )
            .await;
        let owner = || As::Owner(Uuid::now_v7(), company_id);
        let ids = |body: &Value| -> Vec<String> {
            body["data"]
                .as_array()
                .unwrap()
                .iter()
                .map(|record| record["id"].as_str().unwrap().to_string())
                .collect()
        };

        for (query, expected) in [
            ("entity=product".to_string(), &product),
            ("action=party.partner.update".to_string(), &partner),
            (format!("entity_id={}", product.entity_id()), &product),
            (
                format!("request_id={}", partner.request_id().unwrap()),
                &partner,
            ),
            (
                format!(
                    "from={}&to={}",
                    encoded(minutes_ago(40)),
                    encoded(minutes_ago(20))
                ),
                &product,
            ),
            (format!("from={}", encoded(minutes_ago(10))), &partner),
        ] {
            let (status, body) = api.get(owner(), &format!("/change-records?{query}")).await;
            assert_eq!(status, StatusCode::OK, "{query}: {body}");
            assert_eq!(ids(&body), [expected.id().to_string()], "{query}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_end_before_the_start_answers_422_on_to(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let uri = format!(
            "/change-records?from={}&to={}",
            encoded(minutes_ago(1)),
            encoded(minutes_ago(2))
        );

        let (status, body) = api.get(As::Owner(Uuid::now_v7(), company_id), &uri).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid");
        assert_eq!(body["error"]["field"], "to");
        assert_eq!(
            body["error"]["message"],
            "O fim do período deve ser igual ou posterior ao início."
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_time_without_an_offset_or_a_malformed_id_answers_400(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;

        for uri in [
            "/change-records?from=2026-10-01T00:00:00",
            "/request-records?to=ontem",
            "/change-records?actor_id=ana",
            "/request-records?status=70000",
            "/change-records/42",
            "/request-records/42",
        ] {
            let (status, body) = api.get(As::Owner(Uuid::now_v7(), company_id), uri).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
            assert_eq!(body["error"]["code"], "bad_request", "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_change_record_is_read_by_id_only_in_its_company(pool: PgPool) {
        let (company_id, key) = (Uuid::now_v7(), Uuid::now_v7());
        let api = Api::new(
            pool,
            FakeActorDirectory::default().with_key(company_id, key, "Automação da balança"),
        )
        .await;
        let record = api
            .change(
                ChangeRecord::new(change_record_fields(
                    Some(company_id),
                    CallerKind::Integration(key),
                    minutes_ago(1),
                ))
                .unwrap(),
            )
            .await;
        let uri = format!("/change-records/{}", record.id());

        let (status, body) = api
            .get(
                As::Member(Uuid::now_v7(), company_id, &["change_record:read"]),
                &uri,
            )
            .await;
        let (elsewhere, error) = api
            .get(As::Owner(Uuid::now_v7(), Uuid::now_v7()), &uri)
            .await;
        let (unknown, _) = api
            .get(
                As::Owner(Uuid::now_v7(), company_id),
                &format!("/change-records/{}", Uuid::now_v7()),
            )
            .await;

        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["data"]["id"], record.id().to_string());
        assert_eq!(body["data"]["actor_kind"], "integration");
        assert_eq!(body["data"]["actor_name"], "Automação da balança");
        assert_eq!(elsewhere, StatusCode::NOT_FOUND);
        assert_eq!(error["error"]["code"], "not_found");
        assert_eq!(unknown, StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = false)]
    async fn request_records_are_listed_without_ip_and_read_with_it(pool: PgPool) {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let api = Api::new(
            pool,
            FakeActorDirectory::default().with_user(ana, "Ana Souza"),
        )
        .await;
        let mut fields =
            request_record_fields(Some(company_id), CallerKind::User(ana), minutes_ago(1));
        fields.method = "DELETE".to_string();
        fields.route = "/partners/{id}".to_string();
        fields.status = 403;
        let refused = api.request(RequestRecord::new(fields).unwrap()).await;
        api.request(request_record(
            Some(company_id),
            CallerKind::Anonymous,
            minutes_ago(2),
        ))
        .await;
        api.request(request_record(
            Some(Uuid::now_v7()),
            CallerKind::Anonymous,
            minutes_ago(1),
        ))
        .await;
        let owner = || As::Owner(Uuid::now_v7(), company_id);

        let (status, all) = api.get(owner(), "/request-records").await;
        let (_, filtered) = api
            .get(
                owner(),
                &format!(
                    "/request-records?actor_id={ana}&method=delete&status=403&route=/partners/%7Bid%7D"
                ),
            )
            .await;
        let (_, one) = api
            .get(owner(), &format!("/request-records/{}", refused.id()))
            .await;

        assert_eq!(status, StatusCode::OK, "{all}");
        assert_eq!(all["meta"]["total"], 2);
        let listed = &all["data"][0];
        assert_eq!(listed["id"], refused.id().to_string());
        assert_eq!(listed["actor_name"], "Ana Souza");
        assert_eq!(listed["method"], "DELETE");
        assert_eq!(listed["route"], "/partners/{id}");
        assert_eq!(listed["status"], 403);
        assert_eq!(listed["duration_ms"], 12);
        assert!(listed.get("ip").is_none());
        assert!(listed.get("user_agent").is_none());
        assert!(listed.get("params").is_none());
        assert_eq!(filtered["meta"]["total"], 1, "{filtered}");
        assert_eq!(filtered["data"][0]["id"], refused.id().to_string());
        assert_eq!(one["data"]["ip"], "203.0.113.7");
        assert_eq!(one["data"]["user_agent"], "Mozilla/5.0");
        assert_eq!(
            one["data"]["params"],
            json!({ "path": {}, "query": { "page": "1" } })
        );
        assert_eq!(one["data"]["request_id"], refused.request_id().to_string());
    }

    #[sqlx::test(migrations = false)]
    async fn the_assistant_connection_is_shown_on_list_and_get_and_null_otherwise(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let connection_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let mut fields = request_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.assistant_connection_id = Some(connection_id);
        let marked_request = api.request(RequestRecord::new(fields).unwrap()).await;
        let plain_request = api
            .request(request_record(
                Some(company_id),
                CallerKind::Anonymous,
                minutes_ago(2),
            ))
            .await;
        let mut fields = change_record_fields(
            Some(company_id),
            CallerKind::User(Uuid::now_v7()),
            minutes_ago(1),
        );
        fields.assistant_connection_id = Some(connection_id);
        let marked_change = api.change(ChangeRecord::new(fields).unwrap()).await;
        let plain_change = api
            .change(change_record(
                Some(company_id),
                CallerKind::System,
                minutes_ago(2),
            ))
            .await;
        let owner = || As::Owner(Uuid::now_v7(), company_id);
        let expected = connection_id.to_string();

        let (_, requests) = api.get(owner(), "/request-records").await;
        let (_, changes) = api.get(owner(), "/change-records").await;
        let (_, marked_one) = api
            .get(
                owner(),
                &format!("/request-records/{}", marked_request.id()),
            )
            .await;
        let (_, plain_one) = api
            .get(owner(), &format!("/request-records/{}", plain_request.id()))
            .await;
        let (_, marked_change_one) = api
            .get(owner(), &format!("/change-records/{}", marked_change.id()))
            .await;
        let (_, plain_change_one) = api
            .get(owner(), &format!("/change-records/{}", plain_change.id()))
            .await;

        assert_eq!(requests["data"][0]["assistant_connection_id"], expected);
        assert_eq!(requests["data"][1]["assistant_connection_id"], Value::Null);
        assert_eq!(changes["data"][0]["assistant_connection_id"], expected);
        assert_eq!(changes["data"][1]["assistant_connection_id"], Value::Null);
        assert_eq!(marked_one["data"]["assistant_connection_id"], expected);
        assert_eq!(plain_one["data"]["assistant_connection_id"], Value::Null);
        assert_eq!(
            marked_change_one["data"]["assistant_connection_id"],
            expected
        );
        assert_eq!(
            plain_change_one["data"]["assistant_connection_id"],
            Value::Null
        );
    }

    fn keys(value: &Value) -> BTreeSet<String> {
        value
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>()
    }

    fn names(fields: &[&str]) -> BTreeSet<String> {
        fields.iter().map(|field| field.to_string()).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn responses_carry_exactly_the_documented_fields(pool: PgPool) {
        let (company_id, ana) = (Uuid::now_v7(), Uuid::now_v7());
        let api = Api::new(
            pool,
            FakeActorDirectory::default().with_user(ana, "Ana Souza"),
        )
        .await;
        let request = api
            .request(request_record(
                Some(company_id),
                CallerKind::User(ana),
                minutes_ago(1),
            ))
            .await;
        let mut fields =
            change_record_fields(Some(company_id), CallerKind::User(ana), minutes_ago(1));
        fields.subject_ids = vec![Uuid::now_v7()];
        let change = api.change(ChangeRecord::new(fields).unwrap()).await;
        let owner = || As::Owner(Uuid::now_v7(), company_id);

        let (_, request_list) = api.get(owner(), "/request-records").await;
        let (_, request_one) = api
            .get(owner(), &format!("/request-records/{}", request.id()))
            .await;
        let (_, change_list) = api.get(owner(), "/change-records").await;
        let (_, change_one) = api
            .get(owner(), &format!("/change-records/{}", change.id()))
            .await;

        let summary = names(&[
            "id",
            "request_id",
            "actor_kind",
            "actor_id",
            "actor_name",
            "method",
            "route",
            "status",
            "duration_ms",
            "assistant_connection_id",
            "occurred_at",
            "anonymized_at",
        ]);
        let detail = names(&[
            "id",
            "request_id",
            "actor_kind",
            "actor_id",
            "actor_name",
            "method",
            "route",
            "params",
            "status",
            "duration_ms",
            "assistant_connection_id",
            "ip",
            "user_agent",
            "occurred_at",
            "anonymized_at",
        ]);
        let changed = names(&[
            "id",
            "request_id",
            "actor_kind",
            "actor_id",
            "actor_name",
            "action",
            "entity",
            "entity_id",
            "before",
            "after",
            "assistant_connection_id",
            "occurred_at",
            "anonymized_at",
        ]);
        assert_eq!(keys(&request_list["data"][0]), summary);
        assert_eq!(keys(&request_one["data"]), detail);
        assert_eq!(keys(&change_list["data"][0]), changed);
        assert_eq!(keys(&change_one["data"]), changed);
        for body in [&request_list, &request_one, &change_list, &change_one] {
            assert!(!body.to_string().contains(&company_id.to_string()));
        }
        assert_eq!(
            keys(&request_list["meta"]),
            names(&["page", "per_page", "total"])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn no_filter_reaches_the_records_of_another_company(pool: PgPool) {
        let (company_id, elsewhere, ana) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let foreign_request = api
            .request(request_record(
                Some(elsewhere),
                CallerKind::User(ana),
                minutes_ago(1),
            ))
            .await;
        let foreign_change = api
            .change(change_record(
                Some(elsewhere),
                CallerKind::User(ana),
                minutes_ago(1),
            ))
            .await;
        let owner = || As::Owner(Uuid::now_v7(), company_id);

        for uri in [
            format!("/request-records?actor_id={ana}"),
            "/request-records?route=/partners&method=GET&status=200".to_string(),
            format!("/change-records?actor_id={ana}"),
            format!("/change-records?entity_id={}", foreign_change.entity_id()),
            format!(
                "/change-records?request_id={}",
                foreign_change.request_id().unwrap()
            ),
            "/change-records?entity=partner&action=party.partner.update".to_string(),
        ] {
            let (status, body) = api.get(owner(), &uri).await;
            assert_eq!(status, StatusCode::OK, "{uri}");
            assert_eq!(body["meta"]["total"], 0, "{uri}");
            assert_eq!(body["data"], json!([]), "{uri}");
        }
        for uri in [
            format!("/request-records/{}", foreign_request.id()),
            format!("/change-records/{}", foreign_change.id()),
        ] {
            let (status, body) = api.get(owner(), &uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
            assert_eq!(body["error"]["code"], "not_found", "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_invalid_filter_answers_422_on_its_field(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;

        for (uri, field) in [
            ("/request-records?status=99".to_string(), "status"),
            ("/request-records?method=G3T".to_string(), "method"),
            (
                format!("/request-records?route={}", "a".repeat(201)),
                "route",
            ),
            (
                format!("/change-records?action={}", "a".repeat(201)),
                "action",
            ),
            ("/change-records?entity=a%00b".to_string(), "entity"),
            ("/change-records?per_page=101".to_string(), "per_page"),
        ] {
            let (status, body) = api.get(As::Owner(Uuid::now_v7(), company_id), &uri).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{uri}: {body}");
            assert_eq!(body["error"]["field"], field, "{uri}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn each_list_needs_its_own_permission(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let requests_only = || As::Member(Uuid::now_v7(), company_id, &["request_record:read"]);
        let changes_only = || As::Member(Uuid::now_v7(), company_id, &["change_record:read"]);

        let answers = [
            (
                api.get(requests_only(), "/request-records").await,
                StatusCode::OK,
            ),
            (
                api.get(requests_only(), "/change-records").await,
                StatusCode::FORBIDDEN,
            ),
            (
                api.get(changes_only(), "/change-records").await,
                StatusCode::OK,
            ),
            (
                api.get(changes_only(), "/request-records").await,
                StatusCode::FORBIDDEN,
            ),
            (
                api.get(
                    changes_only(),
                    &format!("/request-records/{}", Uuid::now_v7()),
                )
                .await,
                StatusCode::FORBIDDEN,
            ),
        ];

        for ((status, body), expected) in answers {
            assert_eq!(status, expected, "{body}");
            if expected == StatusCode::FORBIDDEN {
                assert_eq!(body["error"]["code"], "forbidden");
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_audit_needs_a_login_and_an_active_company(pool: PgPool) {
        let api = Api::new(pool, FakeActorDirectory::default()).await;

        let (anonymous, _) = api.get(As::Anonymous, "/change-records").await;
        let (without_company, body) = api.get(As::User(Uuid::now_v7()), "/request-records").await;

        assert_eq!(anonymous, StatusCode::UNAUTHORIZED);
        assert_eq!(without_company, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"]["code"], "company_required");
    }

    #[sqlx::test(migrations = false)]
    async fn the_lists_page_through_records_without_repeating_them(pool: PgPool) {
        let company_id = Uuid::now_v7();
        let api = Api::new(pool, FakeActorDirectory::default()).await;
        let now = Utc::now();
        let mut expected = Vec::new();
        for days in [0, 35, 70] {
            let record = api
                .request(request_record(
                    Some(company_id),
                    CallerKind::Anonymous,
                    now - TimeDelta::days(days),
                ))
                .await;
            expected.push(record.id().to_string());
        }

        let mut seen = Vec::new();
        for page in 1..=2 {
            let (_, body) = api
                .get(
                    As::Owner(Uuid::now_v7(), company_id),
                    &format!("/request-records?page={page}&per_page=2"),
                )
                .await;
            assert_eq!(body["meta"]["total"], 3);
            for record in body["data"].as_array().unwrap() {
                seen.push(record["id"].as_str().unwrap().to_string());
            }
        }

        assert_eq!(seen, expected);
    }

    fn documented_operations() -> Vec<(Method, String)> {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        spec["paths"]
            .as_object()
            .unwrap()
            .iter()
            .flat_map(|(path, methods)| {
                methods.as_object().unwrap().keys().map(move |method| {
                    (
                        Method::from_bytes(method.to_uppercase().as_bytes()).unwrap(),
                        path.clone(),
                    )
                })
            })
            .collect()
    }

    async fn status_without_credentials(method: &Method, path: &str) -> StatusCode {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let uri = path.replace("{id}", &Uuid::now_v7().to_string());
        send(
            router(
                pool,
                Arc::new(FakeActorDirectory::default()),
                Arc::new(FakePayDirectory::default()),
            ),
            As::Anonymous,
            method.clone(),
            &uri,
        )
        .await
        .0
    }

    #[tokio::test]
    async fn every_documented_operation_is_routed_and_answers_401_to_an_anonymous_caller() {
        let operations = documented_operations();

        assert_eq!(operations.len(), 4);
        for (method, path) in operations {
            assert_eq!(
                status_without_credentials(&method, &path).await,
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn the_records_can_not_be_changed_through_the_api() {
        for (_, path) in documented_operations() {
            for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
                assert_eq!(
                    status_without_credentials(&method, &path).await,
                    StatusCode::METHOD_NOT_ALLOWED,
                    "{method} {path}"
                );
            }
        }
    }

    #[test]
    fn always_present_nullable_fields_are_required_and_nullable() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
        let expected: [(&str, &[&str]); 3] = [
            (
                "ChangeRecordData",
                &[
                    "request_id",
                    "actor_id",
                    "actor_name",
                    "before",
                    "after",
                    "anonymized_at",
                ],
            ),
            (
                "RequestRecordData",
                &[
                    "actor_id",
                    "actor_name",
                    "ip",
                    "user_agent",
                    "anonymized_at",
                ],
            ),
            (
                "RequestRecordSummaryData",
                &["actor_id", "actor_name", "anonymized_at"],
            ),
        ];

        for (name, fields) in expected {
            let schema = &spec["components"]["schemas"][name];
            let required = schema["required"].as_array().unwrap();
            for field in fields {
                assert!(
                    required.contains(&json!(field)),
                    "{name}.{field} is not required"
                );
                assert!(
                    schema["properties"][field].to_string().contains("\"null\""),
                    "{name}.{field} is not nullable"
                );
            }
        }
    }

    #[test]
    fn every_route_references_the_company_header_component_once() {
        let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let parameters = operation["parameters"].as_array().unwrap();
                assert_eq!(
                    parameters
                        .iter()
                        .filter(|parameter| parameter["$ref"] == COMPANY_HEADER)
                        .count(),
                    1,
                    "{method} {path}"
                );
                assert_eq!(operation["tags"], json!(["audit"]), "{method} {path}");
            }
        }
    }
}
