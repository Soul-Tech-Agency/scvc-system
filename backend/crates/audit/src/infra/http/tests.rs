use std::sync::Arc;

use axum::extract::State;
use serde_json::{Value, json};
use shared_kernel::UseCaseError;
use shared_kernel::http::{ApiPath, ApiQuery};
use utoipa::OpenApi;
use uuid::Uuid;

use super::change_records::{self, ListChangeRecordsQuery};
use super::request_records::{self, ListRequestRecordsQuery};
use super::{ApiDoc, UseCases};
use crate::application::ports::fakes::FakeActorDirectory;
use crate::application::repositories::fakes::FakeAudit;
use crate::application::usecases::support::{owner, restricted};
use crate::enterprise::entities::{
    ChangeRecord, ChangeRecordFields, RequestRecord, RequestRecordFields, change_record,
    request_record,
};
use crate::enterprise::value_objects::ActorKind;

fn state(fake: &Arc<FakeAudit>) -> State<Arc<UseCases>> {
    state_with(fake, FakeActorDirectory::new())
}

fn state_with(fake: &Arc<FakeAudit>, directory: Arc<FakeActorDirectory>) -> State<Arc<UseCases>> {
    State(Arc::new(UseCases::with(
        fake.clone(),
        fake.clone(),
        directory,
    )))
}

fn json_of<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

fn request_query() -> ListRequestRecordsQuery {
    ListRequestRecordsQuery {
        page: None,
        per_page: None,
        from: None,
        to: None,
        actor_id: None,
        route: None,
        method: None,
        status: None,
        request_id: None,
    }
}

fn change_query() -> ListChangeRecordsQuery {
    ListChangeRecordsQuery {
        page: None,
        per_page: None,
        from: None,
        to: None,
        actor_id: None,
        action: None,
        entity: None,
        entity_id: None,
        request_id: None,
    }
}

fn request_record(company_id: Uuid) -> RequestRecord {
    RequestRecord::new(RequestRecordFields {
        company_id: Some(company_id),
        ..request_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap()
}

fn change_record(company_id: Uuid) -> ChangeRecord {
    ChangeRecord::new(ChangeRecordFields {
        company_id: Some(company_id),
        subject_ids: vec![Uuid::now_v7()],
        ..change_record::tests::fields(ActorKind::User, Some(Uuid::now_v7()))
    })
    .unwrap()
}

#[tokio::test]
async fn lists_request_records_with_every_field_and_the_page() {
    let fake = FakeAudit::new();
    let company_id = Uuid::now_v7();
    let record = request_record(company_id);
    fake.state().requests.push(record.clone());

    let response = request_records::list(
        state(&fake),
        restricted(company_id, &["request_record:read"]),
        ApiQuery(request_query()),
    )
    .await
    .unwrap();

    let body = json_of(&response.0);
    assert_eq!(
        body["meta"],
        json!({ "page": 1, "per_page": 20, "total": 1 })
    );
    let data = &body["data"][0];
    assert_eq!(data["id"], json!(record.id()));
    assert_eq!(data["actor_kind"], json!("user"));
    assert_eq!(data["actor_id"], json!(record.actor_id()));
    assert_eq!(data["actor_name"], Value::Null);
    assert_eq!(data["route"], json!("/partners/{id}"));
    assert_eq!(data["params"], json!({ "id": "1" }));
    assert_eq!(data["status"], json!(200));
    assert_eq!(data["ip"], json!("[masked]"));
    assert_eq!(data["user_agent"], json!("[masked]"));
    assert_eq!(data["anonymized"], Value::Bool(false));
    assert!(data.get("anonymized_at").is_none());
}

#[tokio::test]
async fn gets_a_change_record_with_before_after_and_subjects() {
    let fake = FakeAudit::new();
    let company_id = Uuid::now_v7();
    let record = change_record(company_id);
    fake.state().changes.push(record.clone());

    let response = change_records::get(state(&fake), owner(company_id), ApiPath(record.id()))
        .await
        .unwrap();

    let data = json_of(&response.0)["data"].clone();
    assert_eq!(data["id"], json!(record.id()));
    assert_eq!(data["action"], json!("party.partner.update"));
    assert_eq!(data["before"]["name"], json!("Ana"));
    assert_eq!(data["after"]["name"], json!("Ana Souza"));
    assert_eq!(data["personal_fields"], json!(["/name", "/phone"]));
    assert_eq!(data["subject_ids"], json!(record.subject_ids()));
}

#[tokio::test]
async fn returns_the_actors_name_in_both_records() {
    let fake = FakeAudit::new();
    let directory = FakeActorDirectory::new();
    let company_id = Uuid::now_v7();
    let request = request_record(company_id);
    let change = change_record(company_id);
    directory.add_user(company_id, request.actor_id().unwrap(), "Ana Souza");
    directory.add_user(company_id, change.actor_id().unwrap(), "Bruno Lima");
    fake.state().requests.push(request.clone());
    fake.state().changes.push(change.clone());

    let requests = request_records::list(
        state_with(&fake, directory.clone()),
        owner(company_id),
        ApiQuery(request_query()),
    )
    .await
    .unwrap();
    let got_request = request_records::get(
        state_with(&fake, directory.clone()),
        owner(company_id),
        ApiPath(request.id()),
    )
    .await
    .unwrap();
    let changes = change_records::list(
        state_with(&fake, directory.clone()),
        restricted(company_id, &["change_record:read"]),
        ApiQuery(change_query()),
    )
    .await
    .unwrap();
    let got_change = change_records::get(
        state_with(&fake, directory),
        owner(company_id),
        ApiPath(change.id()),
    )
    .await
    .unwrap();

    assert_eq!(
        json_of(&requests.0)["data"][0]["actor_name"],
        json!("Ana Souza")
    );
    assert_eq!(json_of(&requests.0)["data"][0]["ip"], json!("10.0.0.1"));
    assert_eq!(
        json_of(&got_request.0)["data"]["actor_name"],
        json!("Ana Souza")
    );
    assert_eq!(
        json_of(&changes.0)["data"][0]["actor_name"],
        json!("Bruno Lima")
    );
    assert_eq!(
        json_of(&changes.0)["data"][0]["before"]["name"],
        json!("[masked]")
    );
    assert_eq!(
        json_of(&got_change.0)["data"]["actor_name"],
        json!("Bruno Lima")
    );
}

#[tokio::test]
async fn a_record_of_another_company_is_not_found() {
    let fake = FakeAudit::new();
    let record = request_record(Uuid::now_v7());
    fake.state().requests.push(record.clone());

    let result =
        request_records::get(state(&fake), owner(Uuid::now_v7()), ApiPath(record.id())).await;

    assert!(matches!(result, Err(UseCaseError::NotFound(_))));
}

#[tokio::test]
async fn the_change_list_filters_by_entity() {
    let fake = FakeAudit::new();
    let company_id = Uuid::now_v7();
    let record = change_record(company_id);
    fake.state()
        .changes
        .extend([record.clone(), change_record(company_id)]);

    let response = change_records::list(
        state(&fake),
        owner(company_id),
        ApiQuery(ListChangeRecordsQuery {
            entity_id: Some(record.entity_id()),
            ..change_query()
        }),
    )
    .await
    .unwrap();

    let body = json_of(&response.0);
    assert_eq!(body["meta"]["total"], json!(1));
    assert_eq!(body["data"][0]["id"], json!(record.id()));
}

#[tokio::test]
async fn the_request_list_filters_by_request_id() {
    let fake = FakeAudit::new();
    let company_id = Uuid::now_v7();
    let record = request_record(company_id);
    fake.state()
        .requests
        .extend([record.clone(), request_record(company_id)]);

    let response = request_records::list(
        state(&fake),
        owner(company_id),
        ApiQuery(ListRequestRecordsQuery {
            request_id: Some(record.request_id()),
            ..request_query()
        }),
    )
    .await
    .unwrap();

    let body = json_of(&response.0);
    assert_eq!(body["meta"]["total"], json!(1));
    assert_eq!(body["data"][0]["id"], json!(record.id()));
}

#[tokio::test]
async fn an_invalid_page_is_rejected() {
    let result = request_records::list(
        state(&FakeAudit::new()),
        owner(Uuid::now_v7()),
        ApiQuery(ListRequestRecordsQuery {
            per_page: Some(101),
            ..request_query()
        }),
    )
    .await;

    assert!(matches!(result, Err(UseCaseError::Domain(_))));
}

#[tokio::test]
async fn reading_without_the_permission_is_forbidden() {
    let fake = FakeAudit::new();
    let company_id = Uuid::now_v7();

    let requests = request_records::list(
        state(&fake),
        restricted(company_id, &["change_record:read"]),
        ApiQuery(request_query()),
    )
    .await;
    let changes = change_records::list(
        state(&fake),
        restricted(company_id, &["request_record:read"]),
        ApiQuery(change_query()),
    )
    .await;

    assert!(matches!(requests, Err(UseCaseError::Forbidden(_))));
    assert!(matches!(changes, Err(UseCaseError::Forbidden(_))));
}

#[test]
fn the_spec_documents_the_four_routes_under_the_audit_tag() {
    let spec = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let paths = spec["paths"].as_object().unwrap();

    for path in [
        "/request-records",
        "/request-records/{id}",
        "/change-records",
        "/change-records/{id}",
    ] {
        let get = &paths[path]["get"];
        assert_eq!(get["tags"], json!(["audit"]), "{path}");
        assert!(get["responses"]["200"].is_object(), "{path}");
    }
    assert_eq!(paths.len(), 4);
    let params: Vec<&str> = paths["/change-records"]["get"]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|param| param["name"].as_str().unwrap())
        .collect();
    for name in [
        "from",
        "to",
        "actor_id",
        "action",
        "entity",
        "entity_id",
        "request_id",
    ] {
        assert!(params.contains(&name), "{name}");
    }
}
