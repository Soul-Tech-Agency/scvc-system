use std::sync::Arc;

use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Json, Router};
use bytes::{Bytes, BytesMut};
use chrono::{DateTime, NaiveDate, Utc};
use futures_util::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::contract_attachment::{Throughput, Upload, bad_request, ended, next_part, too_slow};
use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, DroppedMatch,
};
use crate::application::usecases::bank_statement::set_balance::{
    SetStatementBalanceRequest, SetStatementBalanceUseCase,
};
use crate::application::usecases::bank_statement::upload::{
    UploadStatementRequest, UploadStatementUseCase,
};
use crate::application::usecases::rule;
use crate::enterprise::entities::bank_statement::BankStatement;
use crate::enterprise::statement::ofx::{MAX_FILE_BYTES, Unreadable};
use crate::infra::database::bank_statement_repository::PgBankStatementRepository;

pub const BODY_LIMIT: usize = MAX_FILE_BYTES + 64 * 1024;
const FILE_PART: &str = "file";

pub struct Statements {
    repository: Arc<dyn BankStatementRepository>,
}

type StatementsState = State<Arc<Statements>>;

pub fn statements_router(pool: PgPool) -> Router {
    let state = Statements {
        repository: Arc::new(PgBankStatementRepository::new(pool)),
    };
    Router::new()
        .route(
            "/accounts/{id}/statements/{month}",
            post(upload).layer(DefaultBodyLimit::max(BODY_LIMIT)),
        )
        .route(
            "/accounts/{id}/statements/{month}/balance",
            put(set_balance),
        )
        .with_state(Arc::new(state))
}

fn month(text: &str) -> Option<NaiveDate> {
    let (year, month) = text.split_once('-')?;
    if year.len() != 4 || month.len() != 2 {
        return None;
    }
    NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, 1)
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct StatementUploadForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DroppedMatchData {
    match_id: Uuid,
    #[schema(example = "2026-07-12")]
    posted_on: NaiveDate,
    #[schema(example = 120000)]
    total_cents: i64,
    #[schema(example = 1, minimum = 1)]
    line_count: usize,
}

impl DroppedMatchData {
    fn of(dropped: &DroppedMatch) -> Self {
        Self {
            match_id: dropped.match_id,
            posted_on: dropped.posted_on,
            total_cents: dropped.total,
            line_count: dropped.line_count,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementUploadBody {
    #[schema(value_type = Option<Object>, required = true)]
    data: Option<serde_json::Value>,
    replaced: bool,
    #[schema(example = 128)]
    lines_read: usize,
    #[schema(example = 0)]
    auto_matched: usize,
    #[schema(example = 0, minimum = 0)]
    duplicates: usize,
    dropped_matches: Vec<DroppedMatchData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementData {
    id: Uuid,
    account_id: Uuid,
    #[schema(example = "2026-07")]
    month: String,
    uploaded_at: DateTime<Utc>,
    line_count: usize,
    period_start: NaiveDate,
    period_end: NaiveDate,
    #[schema(required = true, example = 39500)]
    balance_cents: Option<i64>,
    #[schema(required = true, example = "file")]
    balance_source: Option<&'static str>,
    retain_until: NaiveDate,
    version: i64,
}

impl StatementData {
    fn of(statement: &BankStatement) -> Self {
        let compared = statement.compared_balance();
        Self {
            id: statement.id(),
            account_id: statement.account_id(),
            month: statement.month().format("%Y-%m").to_string(),
            uploaded_at: statement.uploaded_at(),
            line_count: statement.lines().len(),
            period_start: statement.period_start(),
            period_end: statement.period_end(),
            balance_cents: compared.map(|(amount, _)| amount),
            balance_source: compared.map(|(_, source)| source.as_str()),
            retain_until: statement.retain_until(),
            version: statement.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementBody {
    data: StatementData,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct StatementBalanceBody {
    #[schema(example = 11880000)]
    balance_cents: i64,
}

async fn collected<S>(stream: S) -> Result<Bytes, Upload>
where
    S: Stream<Item = Result<Bytes, Upload>>,
{
    let mut stream = std::pin::pin!(stream);
    let mut throughput = Throughput::new();
    let mut content = BytesMut::new();
    loop {
        let chunk = match tokio::time::timeout_at(throughput.deadline(), stream.next()).await {
            Err(_) if throughput.keeps_up(0) => continue,
            Err(_) => return Err(Upload::TooSlow),
            Ok(None) => return Ok(content.freeze()),
            Ok(Some(chunk)) => chunk?,
        };
        if !throughput.keeps_up(chunk.len()) {
            return Err(Upload::TooSlow);
        }
        if content.len() + chunk.len() > MAX_FILE_BYTES {
            return Err(Upload::TooLarge);
        }
        content.extend_from_slice(&chunk);
    }
}

async fn file_content(multipart: &mut Multipart) -> Result<Bytes, Upload> {
    let field = match next_part(multipart).await? {
        Some(field) if field.name() == Some(FILE_PART) => field,
        _ => return Err(Upload::Malformed),
    };
    let content = collected(field.map(|chunk| chunk.map_err(|error| ended(&error)))).await?;
    match next_part(multipart).await? {
        None => Ok(content),
        Some(_) => Err(Upload::Malformed),
    }
}

fn too_large() -> Response {
    rule("statement_invalid", &Unreadable::TooLarge.message()).into_response()
}

#[utoipa::path(
    post,
    path = "/accounts/{id}/statements/{month}",
    operation_id = "finance_statement_upload",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
    ),
    request_body(
        content = StatementUploadForm,
        content_type = "multipart/form-data",
        description = "One part `file`: the account's Sicredi OFX of the month, up to 2 MB and 5.000 lançamentos"
    ),
    responses(
        (status = 200, description = "Replaced (`replaced` true), or the same file again (`replaced` false, nothing written)", body = StatementUploadBody),
        (status = 201, description = "Stored; `data` is null until the reconciliation is built", body = StatementUploadBody),
        (status = 400, description = "No `file` part, a body cut midway, or a malformed month (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:create`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another upload of the same account and month at the same moment (`conflict`)", body = ErrorBody),
        (status = 422, description = "`statement_invalid` (unreadable, over 2 MB, over 5.000 lançamentos, more than one account, unsupported encoding, no period, no bank or account), `period_not_ended`, `statement_wrong_account` (names the account's bank, branch and number only with `account:read`), `statement_incomplete_period`, `statement_not_expected`, `period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "The body arrived too slowly (`timeout`)", body = ErrorBody),
    )
)]
pub async fn upload(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text)): ApiPath<(Uuid, String)>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    let usecase = UploadStatementUseCase::new(statements.repository.clone());
    let permit = match usecase.authorize(&actor, id, month) {
        Ok(permit) => permit,
        Err(error) => return error.into_response(),
    };
    let Ok(mut multipart) = multipart else {
        return bad_request();
    };
    let content = match file_content(&mut multipart).await {
        Ok(content) => content,
        Err(Upload::TooLarge) => return too_large(),
        Err(Upload::TooSlow) => return too_slow(),
        Err(Upload::Malformed | Upload::Finished) => return bad_request(),
    };
    match usecase
        .handle(&actor, UploadStatementRequest { permit, content })
        .await
    {
        Ok(response) => (
            if response.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            },
            Json(StatementUploadBody {
                data: None,
                replaced: response.data.replaced,
                lines_read: response.data.lines_read,
                auto_matched: response.data.auto_matched,
                duplicates: response.data.duplicates,
                dropped_matches: response
                    .data
                    .dropped_matches
                    .iter()
                    .map(DroppedMatchData::of)
                    .collect(),
            }),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    put,
    path = "/accounts/{id}/statements/{month}/balance",
    operation_id = "finance_statement_balance_set",
    tag = "finance",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The account's id"),
        ("month" = String, Path, description = "The month, `yyyy-MM`", example = "2026-07"),
    ),
    request_body = StatementBalanceBody,
    responses(
        (status = 200, description = "The statement with the typed balance", body = StatementBody),
        (status = 400, description = "A malformed month or body (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `bank_statement:create` and `bank_statement:reconcile`, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such live account in the company, or no statement for the month (`not_found`)", body = ErrorBody),
        (status = 409, description = "The statement changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `balance_cents` (over the cap, or the file already has the balance of the month's last day), `period_closed`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_balance(
    State(statements): StatementsState,
    actor: Actor,
    ApiPath((id, month_text)): ApiPath<(Uuid, String)>,
    ApiJson(body): ApiJson<StatementBalanceBody>,
) -> Response {
    let Some(month) = month(&month_text) else {
        return bad_request();
    };
    match SetStatementBalanceUseCase::new(statements.repository.clone())
        .handle(
            &actor,
            SetStatementBalanceRequest {
                account_id: id,
                month,
                balance_cents: body.balance_cents,
            },
        )
        .await
    {
        Ok(response) => Json(StatementBody {
            data: StatementData::of(&response.data),
        })
        .into_response(),
        Err(error) => error.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_month_path() {
        assert_eq!(month("2026-07"), NaiveDate::from_ymd_opt(2026, 7, 1));
        for text in ["2026-13", "2026-7", "26-07", "2026-07-01", "abcd-ef", ""] {
            assert_eq!(month(text), None, "{text}");
        }
    }

    fn chunks(
        pause: std::time::Duration,
        size: usize,
        count: usize,
    ) -> impl Stream<Item = Result<Bytes, Upload>> {
        futures_util::stream::unfold(0, move |sent| async move {
            if sent == count {
                return None;
            }
            tokio::time::sleep(pause).await;
            Some((Ok(Bytes::from(vec![b'x'; size])), sent + 1))
        })
    }

    #[tokio::test(start_paused = true)]
    async fn reads_a_body_that_keeps_up() {
        let body = collected(chunks(std::time::Duration::from_secs(1), 64 * 1024, 20)).await;
        assert_eq!(body.ok().map(|body| body.len()), Some(20 * 64 * 1024));
    }

    #[tokio::test(start_paused = true)]
    async fn stops_a_body_below_the_minimum_rate() {
        let body = collected(chunks(std::time::Duration::from_secs(10), 16, 100)).await;
        assert!(matches!(body, Err(Upload::TooSlow)));
    }

    #[tokio::test(start_paused = true)]
    async fn stops_a_body_that_never_sends() {
        let body = collected(futures_util::stream::pending()).await;
        assert!(matches!(body, Err(Upload::TooSlow)));
    }

    #[tokio::test(start_paused = true)]
    async fn stops_a_body_above_2_mb() {
        let body = collected(chunks(std::time::Duration::from_millis(1), 1024 * 1024, 3)).await;
        assert!(matches!(body, Err(Upload::TooLarge)));
    }

    #[test]
    fn the_route_accepts_a_full_file_with_its_multipart_overhead() {
        assert_eq!(BODY_LIMIT, 2 * 1024 * 1024 + 64 * 1024);
    }
}
