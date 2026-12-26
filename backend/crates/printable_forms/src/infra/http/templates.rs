use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::PrintableFormsState;
use super::dto::{
    CatalogBody, CatalogData, ConvertDefinitionBody, ConvertedDefinitionBody,
    ConvertedDefinitionData, CopyTemplateBody, CreateTemplateBody, DocumentBuilderPreviewBody,
    DocumentBuilderPreviewData, DocumentPreviewBody, LimitsBody, LimitsData, ListTemplatesQuery,
    PublishBody, RenameTemplateBody, SaveDraftBody, TemplateBody, TemplateData, TemplateListBody,
    TemplateSummaryData, VersionData, VersionResponseBody,
};
use crate::application::usecases::template::archive::ArchiveTemplateRequest;
use crate::application::usecases::template::catalog::GetDocumentCatalogRequest;
use crate::application::usecases::template::convert_definition::ConvertDefinitionRequest;
use crate::application::usecases::template::copy::CopyTemplateRequest;
use crate::application::usecases::template::create::CreateTemplateRequest;
use crate::application::usecases::template::delete::DeleteTemplateRequest;
use crate::application::usecases::template::discard_draft::DiscardTemplateDraftRequest;
use crate::application::usecases::template::get::GetTemplateRequest;
use crate::application::usecases::template::limits::GetLimitsRequest;
use crate::application::usecases::template::list::ListTemplatesRequest;
use crate::application::usecases::template::preview::PreviewDocumentRequest;
use crate::application::usecases::template::publish::PublishTemplateRequest;
use crate::application::usecases::template::reactivate::ReactivateTemplateRequest;
use crate::application::usecases::template::rename::RenameTemplateRequest;
use crate::application::usecases::template::save_draft::SaveTemplateDraftRequest;
use crate::application::usecases::template::start_draft::StartTemplateDraftRequest;
use crate::application::usecases::template::version::GetTemplateVersionRequest;

#[utoipa::path(
    get,
    path = "/printable-forms/limits",
    operation_id = "printable_forms_limits",
    tag = "printable_forms",
    security(("session" = [])),
    responses(
        (status = 200, description = "The current template limits", body = LimitsBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "None of manage, issue or read, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn limits(
    State(usecases): PrintableFormsState,
    actor: Actor,
) -> Result<Json<LimitsBody>, UseCaseError> {
    let response = usecases.limits.handle(&actor, GetLimitsRequest).await?;
    Ok(Json(LimitsBody {
        data: LimitsData::new(&response.data, response.designed_format),
    }))
}

#[utoipa::path(
    get,
    path = "/printable-forms/document-catalog",
    operation_id = "printable_forms_document_catalog",
    tag = "printable_forms",
    security(("session" = [])),
    responses(
        (status = 200, description = "The variable catalog of documents", body = CatalogBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "None of manage, issue or read, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn catalog(
    State(usecases): PrintableFormsState,
    actor: Actor,
) -> Result<Json<CatalogBody>, UseCaseError> {
    let response = usecases
        .catalog
        .handle(&actor, GetDocumentCatalogRequest)
        .await?;
    Ok(Json(CatalogBody {
        data: CatalogData::new(&response.data),
    }))
}

#[utoipa::path(
    get,
    path = "/printable-forms/templates",
    operation_id = "printable_forms_template_list",
    tag = "printable_forms",
    security(("session" = [])),
    params(ListTemplatesQuery),
    responses(
        (status = 200, description = "Templates by name; read or issue without manage see only usable ones", body = TemplateListBody),
        (status = 400, description = "A malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "None of manage, issue or read, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A bad page (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListTemplatesQuery>,
) -> Result<Json<TemplateListBody>, UseCaseError> {
    let response = usecases
        .list
        .handle(
            &actor,
            ListTemplatesRequest {
                status: query.status.map(Into::into),
                kind: query.kind.map(Into::into),
                data_source: query.data_source.map(Into::into),
                usable: query.usable.unwrap_or(false),
                search: query.search,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;
    Ok(Json(TemplateListBody {
        data: response.data.iter().map(TemplateSummaryData::new).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates",
    operation_id = "printable_forms_template_create",
    tag = "printable_forms",
    security(("session" = [])),
    request_body = CreateTemplateBody,
    responses(
        (status = 201, description = "The template with its empty draft 1", body = TemplateBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 409, description = "An active template holds the name (`template_name_in_use`, with `conflicting_template_id`)", body = ErrorBody),
        (status = 422, description = "A bad name, or kind form until slice 3 (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn create(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiJson(body): ApiJson<CreateTemplateBody>,
) -> Result<(StatusCode, Json<TemplateBody>), UseCaseError> {
    let response = usecases
        .create
        .handle(
            &actor,
            CreateTemplateRequest {
                name: body.name,
                kind: body.kind.into(),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TemplateBody {
            data: TemplateData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/printable-forms/templates/{id}",
    operation_id = "printable_forms_template_get",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 200, description = "The template; manage also gets the draft; an archived one answers with archived true", body = TemplateBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "None of manage, issue or read, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template, or never published for read or issue (`not_found`)", body = ErrorBody),
        (status = 422, description = "A template of a newer layout (`template_newer_format`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .get
        .handle(&actor, GetTemplateRequest { id })
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    patch,
    path = "/printable-forms/templates/{id}",
    operation_id = "printable_forms_template_rename",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    request_body = RenameTemplateBody,
    responses(
        (status = 200, description = "Renamed", body = TemplateBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 409, description = "An active template holds the name (`template_name_in_use`)", body = ErrorBody),
        (status = 422, description = "A bad name (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn rename(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RenameTemplateBody>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .rename
        .handle(
            &actor,
            RenameTemplateRequest {
                id,
                name: body.name,
            },
        )
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/printable-forms/templates/{id}",
    operation_id = "printable_forms_template_delete",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 422, description = "Published or with issued documents (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn delete(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .delete
        .handle(&actor, DeleteTemplateRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/printable-forms/templates/{id}/draft",
    operation_id = "printable_forms_template_draft_save",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    request_body = SaveDraftBody,
    responses(
        (status = 200, description = "Saved (an incomplete draft is saved)", body = TemplateBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template, no draft, or purchase_contract on a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The draft changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 413, description = "Over 512 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "A shape, limit, character or removal-guard refusal, or an image the company doesn't have (`invalid`, with `details`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Another change of the company's images or of this draft is under way (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn save_draft(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<SaveDraftBody>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .save_draft
        .handle(
            &actor,
            SaveTemplateDraftRequest {
                id,
                definition: body.definition,
                row_version: body.row_version,
            },
        )
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/draft",
    operation_id = "printable_forms_template_draft_start",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 201, description = "A new draft copied from the newest published version", body = TemplateBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 409, description = "A draft exists (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn start_draft(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<(StatusCode, Json<TemplateBody>), UseCaseError> {
    let response = usecases
        .start_draft
        .handle(&actor, StartTemplateDraftRequest { id })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TemplateBody {
            data: TemplateData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    delete,
    path = "/printable-forms/templates/{id}/draft",
    operation_id = "printable_forms_template_draft_discard",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 204, description = "Discarded"),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template or no draft (`not_found`)", body = ErrorBody),
        (status = 409, description = "The draft changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 422, description = "The only draft of a never-published template (`invalid`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn discard_draft(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .discard_draft
        .handle(&actor, DiscardTemplateDraftRequest { id })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/publish",
    operation_id = "printable_forms_template_publish",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    request_body = PublishBody,
    responses(
        (status = 200, description = "Published", body = TemplateBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template, no draft, or purchase_contract on a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "The draft changed meanwhile (`conflict`)", body = ErrorBody),
        (status = 413, description = "Over 512 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "Every incomplete item at once, the 10-page one among them (`invalid`, \"O modelo tem itens incompletos.\"), or an image the company doesn't have (`invalid`)", body = ErrorBody),
        (status = 429, description = "The preview budget, shared with the builder and issue previews (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "The engine is busy (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn publish(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<PublishBody>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .publish
        .handle(
            &actor,
            PublishTemplateRequest {
                id,
                row_version: body.row_version,
            },
        )
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/archive",
    operation_id = "printable_forms_template_archive",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 200, description = "Archived", body = TemplateBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn archive(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .archive
        .handle(&actor, ArchiveTemplateRequest { id })
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/reactivate",
    operation_id = "printable_forms_template_reactivate",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    responses(
        (status = 200, description = "Reactivated", body = TemplateBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 409, description = "An active template took the name (`template_name_in_use`, with `conflicting_template_id`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reactivate(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TemplateBody>, UseCaseError> {
    let response = usecases
        .reactivate
        .handle(&actor, ReactivateTemplateRequest { id })
        .await?;
    Ok(Json(TemplateBody {
        data: TemplateData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/{id}/copy",
    operation_id = "printable_forms_template_copy",
    tag = "printable_forms",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The template")),
    request_body(content = Option<CopyTemplateBody>, description = "Optional; the name defaults to \"{nome} (cópia)\""),
    responses(
        (status = 201, description = "The copy, with its draft 1", body = TemplateBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template (`not_found`)", body = ErrorBody),
        (status = 409, description = "An active template holds the name (`template_name_in_use`)", body = ErrorBody),
        (status = 422, description = "A bad name (`invalid`, with `field`) or a template of a newer layout (`template_newer_format`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "Another change of the company's images or of this draft is under way (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn copy(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<CopyTemplateBody>>,
) -> Result<(StatusCode, Json<TemplateBody>), UseCaseError> {
    let name = body.and_then(|ApiJson(body)| body.name);
    let response = usecases
        .copy
        .handle(&actor, CopyTemplateRequest { id, name })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TemplateBody {
            data: TemplateData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/printable-forms/templates/{id}/versions/{number}",
    operation_id = "printable_forms_template_version_get",
    tag = "printable_forms",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The template"),
        ("number" = i32, Path, description = "A published version's number"),
    ),
    responses(
        (status = 200, description = "A published version's definition", body = VersionResponseBody),
        (status = 400, description = "A malformed path, query, header or body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Neither read nor issue, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Another company's template, or not a published version (`not_found`)", body = ErrorBody),
        (status = 422, description = "A template of a newer layout (`template_newer_format`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn version(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiPath((id, number)): ApiPath<(Uuid, i32)>,
) -> Result<Json<VersionResponseBody>, UseCaseError> {
    let response = usecases
        .version
        .handle(&actor, GetTemplateVersionRequest { id, number })
        .await?;
    Ok(Json(VersionResponseBody {
        data: VersionData::new(&response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/document-preview",
    operation_id = "printable_forms_template_document_preview",
    tag = "printable_forms",
    security(("session" = [])),
    request_body = DocumentPreviewBody,
    responses(
        (status = 200, description = "Up to 10 SVG pages, the page count (null when the budget cut the compile), what publish would refuse (`details`), the columns that break a CNPJ with letters and a company without the logo the header asks for (`warnings`) and the path of the first block that begins on each page", body = DocumentBuilderPreviewBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "purchase_contract on a farm (`not_found`)", body = ErrorBody),
        (status = 413, description = "Over 512 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "A shape, limit or character refusal, an image the company doesn't have, or a preview above 8 MB (`invalid`, with `details`)", body = ErrorBody),
        (status = 429, description = "The preview budget (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 503, description = "The engine is busy (`render_busy`)", body = ErrorBody),
    )
)]
pub async fn document_preview(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiJson(body): ApiJson<DocumentPreviewBody>,
) -> Result<Json<DocumentBuilderPreviewBody>, UseCaseError> {
    let response = usecases
        .preview
        .handle(
            &actor,
            PreviewDocumentRequest {
                definition: body.definition,
            },
        )
        .await?;
    Ok(Json(DocumentBuilderPreviewBody {
        data: DocumentBuilderPreviewData::new(response.data),
    }))
}

#[utoipa::path(
    post,
    path = "/printable-forms/templates/convert-definition",
    operation_id = "printable_forms_template_convert_definition",
    tag = "printable_forms",
    security(("session" = [])),
    request_body = ConvertDefinitionBody,
    responses(
        (status = 200, description = "The definition in `format: 2`; nothing is stored", body = ConvertedDefinitionBody),
        (status = 400, description = "A malformed body (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing manage, an assistant or an integration key (`forbidden`)", body = ErrorBody),
        (status = 404, description = "purchase_contract on a farm (`not_found`)", body = ErrorBody),
        (status = 413, description = "Over 512 KB (`payload_too_large`)", body = ErrorBody),
        (status = 422, description = "What can't be converted: a shape, limit or character refusal (`invalid`, with `details`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn convert_definition(
    State(usecases): PrintableFormsState,
    actor: Actor,
    ApiJson(body): ApiJson<ConvertDefinitionBody>,
) -> Result<Json<ConvertedDefinitionBody>, UseCaseError> {
    let response = usecases
        .convert_definition
        .handle(
            &actor,
            ConvertDefinitionRequest {
                definition: body.definition,
            },
        )
        .await?;
    Ok(Json(ConvertedDefinitionBody {
        data: ConvertedDefinitionData {
            definition: response.definition,
        },
    }))
}
