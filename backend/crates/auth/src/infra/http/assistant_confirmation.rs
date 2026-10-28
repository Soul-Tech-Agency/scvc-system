use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;

use super::NO_STORE;
use super::assistant::AssistantUseCases;
use crate::application::usecases::assistant::issue_confirmation::IssueConfirmationRequest;
use crate::enterprise::entities::assistant_confirmation::ItemInput;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmationItemBody {
    #[schema(example = "POST")]
    method: String,
    #[schema(example = "/partners")]
    path: String,
    #[serde(default)]
    #[schema(value_type = Object)]
    body: Value,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IssueConfirmationBody {
    #[schema(example = "party_preview_partners")]
    tool: String,
    items: Vec<ConfirmationItemBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmationItemData {
    index: usize,
    item_sha256: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmationData {
    confirmation: String,
    expires_at: DateTime<Utc>,
    batch_sha256: String,
    items: Vec<ConfirmationItemData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmationBody {
    data: ConfirmationData,
}

#[utoipa::path(
    post,
    path = "/assistant/confirmations",
    operation_id = "auth_assistant_confirmation_register",
    tag = "auth",
    security(("integration_key" = [])),
    request_body = IssueConfirmationBody,
    responses(
        (status = 201, description = "The confirmation token for this exact batch, valid for 10 minutes, for this member, company, and connection; each item is then sent with `Assistant-Confirmation: <confirmation>; item=<index>; batch=<batch_sha256>`", body = ConfirmationBody,
            headers(
                ("Cache-Control" = String, description = "`no-store`"),
                ("Pragma" = String, description = "`no-cache`")
            )),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not authenticated (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Checked by the API's gate before this route (`forbidden`): an item outside the connection's scope, a read, a closed or purge operation, one refused by the assistant's deny rules, one needing a permission or the owner the member lacks, or a body the gate can't read (not JSON, no `items`, an item without a text `method` and `path`); nothing is registered", body = ErrorBody),
        (status = 404, description = "Not an assistant caller (`not_found`)", body = ErrorBody),
        (status = 422, description = "No item, a body on an operation that takes none, or no tool (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "More than 100 items (`too_many_requests`, refused by the API's gate before any item is looked up); nothing is registered", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): State<Arc<AssistantUseCases>>,
    actor: Actor,
    ApiJson(body): ApiJson<IssueConfirmationBody>,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .issue_confirmation
        .handle(
            &actor,
            IssueConfirmationRequest {
                tool: body.tool,
                items: body
                    .items
                    .into_iter()
                    .map(|item| ItemInput {
                        method: item.method,
                        path: item.path,
                        body: item.body,
                    })
                    .collect(),
            },
        )
        .await?
        .data;
    Ok((
        StatusCode::CREATED,
        NO_STORE,
        Json(ConfirmationBody {
            data: ConfirmationData {
                confirmation: response.token,
                expires_at: response.expires_at,
                batch_sha256: response.batch_sha256,
                items: response
                    .item_sha256
                    .into_iter()
                    .enumerate()
                    .map(|(index, item_sha256)| ConfirmationItemData { index, item_sha256 })
                    .collect(),
            },
        }),
    ))
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::header::CONTENT_TYPE;
    use axum::http::{Method, Request};
    use serde_json::json;
    use sqlx::PgPool;
    use tower::ServiceExt;
    use uuid::Uuid;

    use super::*;
    use crate::application::gateways::fakes::client_metadata::FakeClientMetadataGateway;
    use crate::application::ports::fakes::assistant_companies::FakeAssistantCompanyDirectory;
    use crate::application::usecases::assistant::claim_confirmed_item::ConfirmedItem;
    use crate::application::usecases::fixtures::{REDIRECT_URI, RESOURCE, restricted};
    use crate::infra::AssistantSettings;
    use crate::infra::confirmations::{claim_confirmed_item, finish_confirmed_item};
    use crate::infra::database::testing::migrate;
    use crate::infra::http::assistant_router;

    fn app(pool: &PgPool) -> Router {
        assistant_router(
            pool.clone(),
            AssistantSettings {
                issuer: "https://api.example.com".to_string(),
                app_url: "https://app.example.com".to_string(),
                resource: RESOURCE.to_string(),
                redirect_uris: vec![REDIRECT_URI.to_string()],
                introspection_secret: "an-introspection-secret-of-32-chars!!".to_string(),
                multi_company: false,
            },
            Arc::new(FakeAssistantCompanyDirectory::with(Uuid::now_v7(), vec![])),
            Arc::new(FakeClientMetadataGateway::with(vec![])),
        )
        .unwrap()
    }

    async fn issue(app: &Router, actor: &Actor, body: Value) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/assistant/confirmations")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        request.extensions_mut().insert(actor.clone());
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn partner(name: &str) -> Value {
        json!({ "name": name, "types": ["producer"] })
    }

    #[sqlx::test(migrations = false)]
    async fn a_previewed_batch_runs_each_item_once_and_replays_its_answer(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool);
        let actor = restricted(Uuid::now_v7(), &["partner:create"])
            .with_assistant_connection(Uuid::now_v7());
        let items = json!([
            { "method": "POST", "path": "/partners", "body": partner("Ana") },
            { "method": "POST", "path": "/partners", "body": partner("Bia") },
        ]);

        let (status, issued) = issue(
            &app,
            &actor,
            json!({ "tool": "party_preview_partners", "items": items }),
        )
        .await;

        assert_eq!(status, StatusCode::CREATED);
        let data = &issued["data"];
        let token = data["confirmation"].as_str().unwrap();
        let batch = data["batch_sha256"].as_str().unwrap();
        assert_eq!(data["items"].as_array().unwrap().len(), 2);
        let header = format!("{token}; item=0; batch={batch}");
        let body = partner("Ana").to_string();
        let claim = |body: String| {
            let (pool, actor, header) = (pool.clone(), actor.clone(), header.clone());
            async move {
                claim_confirmed_item(
                    &pool,
                    &actor,
                    Some(&header),
                    "POST",
                    "/partners",
                    body.as_bytes(),
                )
                .await
            }
        };

        let first = claim(body.clone()).await.unwrap();
        let ConfirmedItem::Run(run) = first else {
            panic!("{first:?}")
        };
        assert_eq!(run.index, 0);
        assert!(matches!(
            claim(body.clone()).await,
            Err(UseCaseError::Conflict {
                code: "confirmation_running",
                ..
            })
        ));
        finish_confirmed_item(
            &pool,
            &actor,
            run,
            201,
            br#"{"data":{"id":"a1","name":"Ana"}}"#,
        )
        .await
        .unwrap();
        assert_eq!(
            claim(body).await.unwrap(),
            ConfirmedItem::Replay {
                status: 201,
                response: json!({ "data": { "id": "a1" } })
            }
        );
        assert!(matches!(
            claim(partner("Carla").to_string()).await,
            Err(UseCaseError::Conflict {
                code: "confirmation_changed",
                ..
            })
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn a_screen_caller_or_an_oversized_batch_gets_no_confirmation(pool: PgPool) {
        migrate(&pool).await;
        let app = app(&pool);
        let item = json!({ "method": "POST", "path": "/titles", "body": {} });

        let (status, _) = issue(
            &app,
            &restricted(Uuid::now_v7(), &[]),
            json!({ "tool": "finance_preview_titles", "items": [item] }),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let assistant =
            restricted(Uuid::now_v7(), &["title:create"]).with_assistant_connection(Uuid::now_v7());
        let (status, body) = issue(
            &app,
            &assistant,
            json!({ "tool": "finance_preview_titles", "items": vec![item; 101] }),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            body["error"]["message"],
            "Muitas solicitações do assistente. Tente novamente em instantes."
        );
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.assistant_confirmations")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, 0);
    }
}
