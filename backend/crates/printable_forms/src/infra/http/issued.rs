use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::text::normalize_for_search;
use shared_kernel::{Actor, PageMeta, PathMessage, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PrintableFormsState;
use super::dto::{DataSourceData, KindData};
use crate::application::repositories::issued_form_repository::IssuedForm;
use crate::application::usecases::issue::contracts::{PickContractRequest, PickedContract};
use crate::application::usecases::issue::create::IssueDocumentRequest;
use crate::application::usecases::issue::get::GetIssuedFormRequest;
use crate::application::usecases::issue::list::ListIssuedFormsRequest;
use crate::application::usecases::issue::pdf::GetIssuedPdfRequest;
use crate::application::usecases::issue::preview::{DocumentIssuePreview, PreviewIssueRequest};
use crate::enterprise::format::document_number;

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = DocumentIssuePreviewBody)]
#[serde(deny_unknown_fields)]
pub struct IssuePreviewBody {
    pub template_version: i32,
    pub record_id: Option<Uuid>,
    #[schema(value_type = Object)]
    #[serde(default)]
    pub free_values: Value,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct IssueBody {
    pub request_id: Uuid,
    pub template_id: Uuid,
    pub template_version: i32,
    pub record_id: Option<Uuid>,
    #[schema(value_type = Object)]
    #[serde(default)]
    pub free_values: Value,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractQuery {
    #[param(max_length = 200)]
    pub search: Option<String>,
    pub page: Option<u32>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IssuedQuery {
    pub template_id: Option<Uuid>,
    pub number: Option<i64>,
    pub kind: Option<KindData>,
    #[param(max_length = 200)]
    pub search: Option<String>,
    /// The first issue date, in Brasília time (America/Sao_Paulo), inclusive
    pub from: Option<NaiveDate>,
    /// The last issue date, in Brasília time (America/Sao_Paulo), inclusive; at most one year after `from`
    pub to: Option<NaiveDate>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuePreviewData {
    template_version: i32,
    pages: Vec<String>,
    #[schema(required = true)]
    page_count: Option<usize>,
    too_long: bool,
    #[schema(required = true)]
    record_label: Option<String>,
    missing: Vec<String>,
    invalid: Vec<PathMessage>,
    page_starts: Vec<Option<String>>,
}

impl From<DocumentIssuePreview> for IssuePreviewData {
    fn from(preview: DocumentIssuePreview) -> Self {
        Self {
            template_version: preview.template_version,
            pages: preview.pages,
            page_count: preview.page_count,
            too_long: preview.too_long,
            record_label: preview.record_label,
            missing: preview.missing,
            invalid: preview.invalid,
            page_starts: preview.page_starts,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuePreviewResponseBody {
    data: IssuePreviewData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractPickData {
    id: Uuid,
    #[schema(required = true)]
    number: Option<String>,
    #[schema(required = true)]
    partner_name: Option<String>,
    #[schema(required = true)]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_name: Option<String>,
    quantity_grams: i64,
    #[schema(example = "1.000,00 sc")]
    quantity_text: String,
    closed: bool,
    created_at: DateTime<Utc>,
}

impl From<PickedContract> for ContractPickData {
    fn from(picked: PickedContract) -> Self {
        let pick = picked.pick;
        Self {
            id: pick.id,
            number: pick.number,
            partner_name: pick.partner_name,
            product_name: pick.product_name,
            harvest_name: pick.harvest_name,
            quantity_grams: pick.quantity_grams,
            quantity_text: picked.quantity_text,
            closed: pick.closed,
            created_at: pick.created_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ContractPickListBody)]
pub struct ContractListBody {
    data: Vec<ContractPickData>,
    meta: PageMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuedFormRowData {
    id: Uuid,
    template_id: Uuid,
    template_version: i32,
    template_name: String,
    kind: KindData,
    #[schema(required = true)]
    data_source: Option<DataSourceData>,
    #[schema(required = true)]
    record_id: Option<Uuid>,
    #[schema(required = true)]
    record_label: Option<String>,
    number: i64,
    #[schema(example = "Nº 0001")]
    number_text: String,
    page_count: i32,
    issued_by: Uuid,
    /// The issuer's name while a member of the company; null otherwise
    #[schema(required = true)]
    issued_by_name: Option<String>,
    issued_at: DateTime<Utc>,
}

impl IssuedFormRowData {
    fn new(form: &IssuedForm, issued_by_name: Option<String>) -> Self {
        Self {
            id: form.id,
            template_id: form.template_id,
            template_version: form.template_version,
            template_name: form.template_name.clone(),
            kind: form.kind.into(),
            data_source: form.data_source.map(Into::into),
            record_id: form.record_id,
            record_label: form.field_values["record"]["label"]
                .as_str()
                .map(str::to_string),
            number: form.number,
            number_text: document_number(Some(form.number)),
            page_count: form.page_count,
            issued_by: form.issued_by,
            issued_by_name,
            issued_at: form.issued_at,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuedFormData {
    #[serde(flatten)]
    row: IssuedFormRowData,
    /// The stored PDF's size in bytes
    file_size: i64,
    #[schema(value_type = Object)]
    document_values: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuedFormBody {
    data: IssuedFormData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssuedFormListBody {
    data: Vec<IssuedFormRowData>,
    meta: PageMeta,
}

fn issued_body(form: &IssuedForm, issued_by_name: Option<String>) -> IssuedFormBody {
    IssuedFormBody {
        data: IssuedFormData {
            row: IssuedFormRowData::new(form, issued_by_name),
            file_size: form.file_size,
            document_values: form.field_values.clone(),
        },
    }
}

fn ascii_file_name(form: &IssuedForm) -> String {
    let slug = normalize_for_search(&form.template_name)
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || *character == ' ')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "documento".to_string()
    } else {
        slug
    };
    format!("{slug}-{:04}.pdf", form.number)
}

fn utf8_file_name(form: &IssuedForm) -> String {
    let name: String = form
        .template_name
        .chars()
        .map(|character| {
            if character.is_control() || matches!(character, '"' | '\\' | '/' | ';' | ':') {
                '-'
            } else {
                character
            }
        })
        .collect();
    format!("{}-{:04}.pdf", name.trim(), form.number)
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub fn content_disposition(form: &IssuedForm) -> String {
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii_file_name(form),
        utf8_file_name(form)
    )
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/issue-preview",
    operation_id = "printable_forms_template_issue_preview",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    request_body = IssuePreviewBody,
    responses(
        (status = 200, description = "Up to 10 pages with the real values, the blanks listed in missing and the empty required fields in invalid", body = IssuePreviewResponseBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form:issue`, or the record permission (`forbidden`, \"Você não tem permissão para ver contratos.\" / \"... parceiros.\")", body = ErrorBody),
        (status = 404, description = "Another company's template or record, or a contract of the other kind (`not_found`)", body = ErrorBody),
        (status = 409, description = "A newer version was published (`template_version_changed`)", body = ErrorBody),
        (status = 413, description = "Over 256 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "`invalid` (\"Corrija os campos marcados.\", an image of the template or the company's logo whose file is gone, or a preview above 8 MB), `record_unavailable`, `template_archived` or `template_newer_format`", body = ErrorBody),
        (status = 429, description = "The preview budget (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "The engine is busy (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn issue_preview(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<IssuePreviewBody>,
) -> Result<Json<IssuePreviewResponseBody>, UseCaseError> {
    let response = usecases
        .issue_preview
        .handle(
            &actor,
            PreviewIssueRequest {
                template_id: id,
                template_version: body.template_version,
                record_id: body.record_id,
                free_values: body.free_values,
            },
        )
        .await?;
    Ok(Json(IssuePreviewResponseBody {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/printable-forms/templates/{id}/contracts",
    operation_id = "printable_forms_template_contract_list",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template"), ContractQuery),
    responses(
        (status = 200, description = "The company's contracts of the template's kind, not removed, newest first, 20 per page", body = ContractListBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form:issue`, or the record permission (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template, or one without a contract source (`not_found`)", body = ErrorBody),
        (status = 422, description = "An archived template (`template_archived`) or one of a newer layout (`template_newer_format`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn contracts(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<ContractQuery>,
) -> Result<Json<ContractListBody>, UseCaseError> {
    let response = usecases
        .contracts
        .handle(
            &actor,
            PickContractRequest {
                template_id: id,
                search: query.search,
                page: query.page,
            },
        )
        .await?;
    Ok(Json(ContractListBody {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/issued",
    operation_id = "printable_forms_issued_form_issue",
    tag = "printable_forms",
    security(("session" = [])),
    request_body = IssueBody,
    responses(
        (status = 201, description = "Issued, numbered and stored", body = IssuedFormBody),
        (status = 200, description = "The same request_id was already issued: that document", body = IssuedFormBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `printable_form:issue`, or the record permission (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template or record (`not_found`)", body = ErrorBody),
        (status = 409, description = "A newer version was published (`template_version_changed`)", body = ErrorBody),
        (status = 413, description = "Over 256 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "`invalid` (the free values, or an image of the template or the company's logo whose file is gone), `record_unavailable`, `template_archived`, `template_newer_format` or `document_too_long` (with `page_count` when counted)", body = ErrorBody),
        (status = 429, description = "Over 60 documents of the company in 10 minutes (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "The engine or the storage is busy (`render_busy`); nothing stored, no number taken", body = ErrorBody),
    )
)]
pub async fn issue(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiJson(body): ApiJson<IssueBody>,
) -> Result<(StatusCode, Json<IssuedFormBody>), UseCaseError> {
    let response = usecases
        .issue
        .handle(
            &actor,
            IssueDocumentRequest {
                request_id: body.request_id,
                template_id: body.template_id,
                template_version: body.template_version,
                record_id: body.record_id,
                free_values: body.free_values,
            },
        )
        .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(issued_body(&response.data, response.issued_by_name)),
    ))
}

#[utoipa::path(
    get,
    path = "/printable-forms/issued",
    operation_id = "printable_forms_issued_form_list",
    tag = "printable_forms",
    security(("session" = [])),
    params(IssuedQuery),
    responses(
        (status = 200, description = "Issued documents, newest first: all of them with read; with issue but without read, only those the member issued", body = IssuedFormListBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither `printable_form:read` nor `printable_form:issue`, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A bad page; a date outside 2000-01-01 to 2100-12-31 (`invalid` on `from` or `to`); or a period that ends before it starts or is longer than a year (`invalid` on `to`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<IssuedQuery>,
) -> Result<Json<IssuedFormListBody>, UseCaseError> {
    let response = usecases
        .issued_list
        .handle(
            &actor,
            ListIssuedFormsRequest {
                template_id: query.template_id,
                number: query.number,
                kind: query.kind.map(Into::into),
                search: query.search,
                from: query.from,
                to: query.to,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(IssuedFormListBody {
        data: response
            .data
            .iter()
            .map(|form| {
                IssuedFormRowData::new(form, response.issuer_names.get(&form.issued_by).cloned())
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/printable-forms/issued/{id}",
    operation_id = "printable_forms_issued_form_get",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The issued document")),
    responses(
        (status = 200, description = "The issued document with the values as printed", body = IssuedFormBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither `printable_form:read` nor `printable_form:issue`, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's document, or another member's for a member with issue but without read (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<IssuedFormBody>, UseCaseError> {
    let response = usecases
        .issued_get
        .handle(&actor, GetIssuedFormRequest { id })
        .await?;
    Ok(Json(issued_body(&response.data, response.issued_by_name)))
}

#[utoipa::path(
    get,
    path = "/printable-forms/issued/{id}/pdf",
    operation_id = "printable_forms_issued_form_pdf",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The issued document")),
    responses(
        (status = 200, description = "The stored PDF, byte-identical to the one issued", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither `printable_form:read` nor `printable_form:issue`, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's document, or another member's for a member with issue but without read (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn pdf(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, UseCaseError> {
    let response = usecases
        .issued_pdf
        .handle(&actor, GetIssuedPdfRequest { id })
        .await?;
    let disposition = content_disposition(&response.data);
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_SECURITY_POLICY, "sandbox".to_string()),
        ],
        response.pdf,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::value_objects::template_kind::TemplateKind;

    fn form(name: &str, number: i64) -> IssuedForm {
        IssuedForm {
            id: Uuid::nil(),
            company_id: Uuid::nil(),
            template_id: Uuid::nil(),
            template_version: 1,
            kind: TemplateKind::Document,
            data_source: None,
            record_id: None,
            number,
            template_name: name.to_string(),
            field_values: json!({}),
            search_text: String::new(),
            file_id: Uuid::nil(),
            file_sha256: Vec::new(),
            file_size: 1,
            page_count: 1,
            logo_sha256: None,
            request_id: Uuid::nil(),
            issued_by: Uuid::nil(),
            issued_at: Utc::now(),
        }
    }

    #[test]
    fn the_file_name_is_ascii_with_a_utf8_twin() {
        assert_eq!(
            content_disposition(&form("Ficha de Compra — Grãos", 7)),
            "attachment; filename=\"ficha-de-compra-graos-0007.pdf\"; filename*=UTF-8''Ficha%20de%20Compra%20%E2%80%94%20Gr%C3%A3os-0007.pdf"
        );
        assert_eq!(
            content_disposition(&form("合同 \"x\"", 12)),
            "attachment; filename=\"x-0012.pdf\"; filename*=UTF-8''%E5%90%88%E5%90%8C%20-x--0012.pdf"
        );
        assert!(
            content_disposition(&form("合同", 1))
                .starts_with("attachment; filename=\"documento-0001.pdf\"")
        );
    }
}
