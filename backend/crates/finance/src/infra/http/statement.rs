use std::sync::Arc;

use axum::extract::multipart::{Multipart, MultipartRejection};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use bytes::{Bytes, BytesMut};
use chrono::NaiveDate;
use futures_util::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use shared_kernel::Actor;
use shared_kernel::http::{ApiJson, ApiPath, ErrorBody};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use super::contract_attachment::{Throughput, Upload, bad_request, ended, next_part, too_slow};
use super::reconciliation::{self, StatementReconciliationData};
use super::{period_close, period_month};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::owner_count::OwnerCount;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::planting_directory::PlantingDirectory;
use crate::application::repositories::traits::account_repository::AccountRepository;
use crate::application::repositories::traits::bank_statement_repository::DroppedMatch;
use crate::application::repositories::traits::month_close_repository::MonthCloseRepository;
use crate::application::repositories::traits::period_close_repository::PeriodCloseRepository;
use crate::application::usecases::bank_statement::reconciliation::ReconciliationReader;
use crate::application::usecases::bank_statement::set_balance::{
    SetStatementBalanceRequest, SetStatementBalanceUseCase,
};
use crate::application::usecases::bank_statement::upload::{
    UploadStatementRequest, UploadStatementUseCase,
};
use crate::application::usecases::{Repositories, rule};
use crate::enterprise::statement::ofx::{MAX_FILE_BYTES, Unreadable};
use crate::infra::database::account_repository::PgAccountRepository;
use crate::infra::database::bank_statement_repository::PgBankStatementRepository;
use crate::infra::database::month_close_repository::PgMonthCloseRepository;
use crate::infra::database::period_close_repository::PgPeriodCloseRepository;
use crate::infra::database::repositories;
use crate::infra::database::sharing_repository::PgSharingRepository;
use crate::infra::database::title_repository::PgTitleRepository;

pub const BODY_LIMIT: usize = MAX_FILE_BYTES + 64 * 1024;
const FILE_PART: &str = "file";

pub struct Statements {
    pub(super) reader: Arc<ReconciliationReader>,
    pub(super) closes: Arc<dyn PeriodCloseRepository>,
    pub(super) accounts: Arc<dyn AccountRepository>,
    pub(super) months: Arc<dyn MonthCloseRepository>,
    pub(super) repositories: Repositories,
    pub(super) plantings: Arc<dyn PlantingDirectory>,
}

pub(super) type StatementsState = State<Arc<Statements>>;

pub fn statements_router(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    members: Arc<dyn MemberDirectory>,
    owners: Arc<dyn OwnerCount>,
    plantings: Arc<dyn PlantingDirectory>,
) -> Router {
    let state = Statements {
        reader: Arc::new(ReconciliationReader::new(
            Arc::new(PgBankStatementRepository::new(pool.clone())),
            partners,
            members,
            owners,
            Arc::new(PgSharingRepository::new(pool.clone())),
            Arc::new(PgTitleRepository::new(pool.clone())),
        )),
        closes: Arc::new(PgPeriodCloseRepository::new(pool.clone())),
        accounts: Arc::new(PgAccountRepository::new(pool.clone())),
        repositories: repositories(&pool),
        months: Arc::new(PgMonthCloseRepository::new(pool)),
        plantings,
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
        .route(
            "/accounts/{id}/reconciliations/{month}",
            get(reconciliation::get),
        )
        .route(
            "/accounts/{id}/reconciliations/{month}/lines/{line_id}/transaction",
            post(reconciliation::post_line),
        )
        .route(
            "/accounts/{id}/reconciliations/{month}/matches",
            post(reconciliation::create_match),
        )
        .route(
            "/accounts/{id}/reconciliations/{month}/matches/{match_id}",
            delete(reconciliation::remove_match),
        )
        .route(
            "/accounts/{id}/close-settings",
            patch(period_close::update_settings),
        )
        .route("/accounts/{id}/period-closes", post(period_close::close))
        .route(
            "/accounts/{id}/period-closes/{month}/reopen",
            post(period_close::reopen),
        )
        .route("/period-closes/reopened", get(period_month::reopened))
        .route("/period-closes/changed", get(period_month::changed))
        .route("/period-closes/months", get(period_month::list))
        .route("/period-closes/months/{month}", get(period_month::get))
        .route(
            "/period-closes/months/{month}/close",
            post(period_month::close),
        )
        .route(
            "/period-closes/months/{month}/reopen",
            post(period_month::reopen),
        )
        .with_state(Arc::new(state))
}

pub(super) fn month(text: &str) -> Option<NaiveDate> {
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
    /// The reconciliation after the automatic match; null without `transaction:read` and `account:read`
    #[schema(required = true)]
    data: Option<StatementReconciliationData>,
    replaced: bool,
    #[schema(example = 128)]
    lines_read: usize,
    #[schema(example = 0)]
    auto_matched: usize,
    #[schema(example = 0, minimum = 0)]
    duplicates: usize,
    dropped_matches: Vec<DroppedMatchData>,
}

/// The reconciliation after the typed balance; `data` is null without `transaction:read` and `account:read`
#[derive(Debug, Serialize, ToSchema)]
pub struct StatementBalanceResultBody {
    #[schema(required = true)]
    data: Option<StatementReconciliationData>,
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
        (status = 201, description = "Stored; `data` is the reconciliation after the automatic match, null without `transaction:read` and `account:read`", body = StatementUploadBody),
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
    let usecase = UploadStatementUseCase::new(statements.reader.clone());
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
                data: response
                    .data
                    .reconciliation
                    .as_ref()
                    .map(StatementReconciliationData::of),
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
        (status = 200, description = "The reconciliation after the typed balance (the `GET` body); `data` is null without `transaction:read` and `account:read`", body = StatementBalanceResultBody),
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
    match SetStatementBalanceUseCase::new(statements.reader.clone())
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
        Ok(response) => Json(StatementBalanceResultBody {
            data: response.data.as_ref().map(StatementReconciliationData::of),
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
