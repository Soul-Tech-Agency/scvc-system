use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{AddressFields, DocumentKind};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PartyState;
use super::partner::{PartnerAddressData, PartnerAddressInput};
use crate::application::usecases::partner_document::DocumentInput;
use crate::application::usecases::partner_document::list::ListPartnerDocumentsRequest;
use crate::application::usecases::partner_document::register::RegisterPartnerDocumentRequest;
use crate::application::usecases::partner_document::remove::RemovePartnerDocumentRequest;
use crate::application::usecases::partner_document::update::UpdatePartnerDocumentRequest;
use crate::enterprise::entities::partner_document::{FiscalMissingField, PartnerDocument};
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartnerDocumentKindData {
    Cpf,
    Cnpj,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FiscalMissingFieldData {
    Address,
    StateRegistration,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDocumentData {
    id: Uuid,
    partner_id: Uuid,
    #[schema(required = true, example = "Unidade Norte")]
    unit_name: Option<String>,
    #[schema(example = "11222333000181")]
    document: String,
    kind: PartnerDocumentKindData,
    #[schema(required = true, example = "9012345678")]
    state_registration: Option<String>,
    #[schema(required = true)]
    address: Option<PartnerAddressData>,
    /// What the document lacks to issue a note (`address`, `state_registration`); empty when complete.
    fiscal_missing_fields: Vec<FiscalMissingFieldData>,
    #[schema(required = true)]
    removed_at: Option<DateTime<Utc>>,
    version: i64,
}

impl From<&PartnerDocument> for PartnerDocumentData {
    fn from(document: &PartnerDocument) -> Self {
        Self {
            id: document.id(),
            partner_id: document.partner_id(),
            unit_name: document.unit_name().map(str::to_string),
            document: document.document().as_str().to_string(),
            kind: match document.kind() {
                DocumentKind::Cpf => PartnerDocumentKindData::Cpf,
                DocumentKind::Cnpj => PartnerDocumentKindData::Cnpj,
            },
            state_registration: document
                .state_registration()
                .map(StateRegistration::as_str)
                .map(str::to_string),
            address: document.address().map(PartnerAddressData::from),
            fiscal_missing_fields: document
                .fiscal_missing_fields()
                .into_iter()
                .map(|field| match field {
                    FiscalMissingField::Address => FiscalMissingFieldData::Address,
                    FiscalMissingField::StateRegistration => {
                        FiscalMissingFieldData::StateRegistration
                    }
                })
                .collect(),
            removed_at: document.removed_at(),
            version: document.version(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDocumentBody {
    data: PartnerDocumentData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDocumentListBody {
    data: Vec<PartnerDocumentData>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerDocumentInputBody {
    /// Trimmed; blank or `null` means none; 1 to 200 characters, without control or invisible characters.
    #[serde(default)]
    #[schema(max_length = 200, example = "Unidade Norte")]
    unit_name: Option<String>,
    /// CPF (11) or CNPJ (14, alphanumeric allowed), with or without punctuation.
    #[schema(example = "11.222.333/0001-81")]
    document: String,
    /// Digits or `ISENTO`; blank or `null` means none.
    #[serde(default)]
    #[schema(example = "9012345678")]
    state_registration: Option<String>,
    #[serde(default)]
    address: Option<PartnerAddressInput>,
}

impl From<PartnerDocumentInputBody> for DocumentInput {
    fn from(body: PartnerDocumentInputBody) -> Self {
        Self {
            unit_name: body.unit_name,
            document: body.document,
            state_registration: body.state_registration,
            address: body.address.map(AddressFields::from),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePartnerDocumentBody {
    #[serde(default)]
    #[schema(max_length = 200, example = "Unidade Norte")]
    unit_name: Option<String>,
    #[schema(example = "11.222.333/0001-81")]
    document: String,
    #[serde(default)]
    #[schema(example = "9012345678")]
    state_registration: Option<String>,
    #[serde(default)]
    address: Option<PartnerAddressInput>,
    /// The `version` read with the document; another one answers 409 `conflict`.
    version: i64,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartnerDocumentListQuery {
    /// `true` lists the removed documents too.
    include_removed: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/partners/{id}/documents",
    operation_id = "party_partner_document_list",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        PartnerDocumentListQuery,
    ),
    responses(
        (status = 200, description = "The partner's fiscal documents, all equal (none is principal), ordered by unit name (unnamed last) then document; removed ones only with `include_removed=true`", body = PartnerDocumentListBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<PartnerDocumentListQuery>,
) -> Result<Json<PartnerDocumentListBody>, UseCaseError> {
    let response = usecases
        .list_partner_documents
        .handle(
            &actor,
            ListPartnerDocumentsRequest {
                partner_id: id,
                include_removed: query.include_removed.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(PartnerDocumentListBody {
        data: response
            .data
            .iter()
            .map(PartnerDocumentData::from)
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/partners/{id}/documents",
    operation_id = "party_partner_document_register",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    request_body = PartnerDocumentInputBody,
    responses(
        (status = 201, description = "The document; the partner's single document fields follow it", body = PartnerDocumentBody),
        (status = 400, description = "Malformed request or unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Written at the same time by another request (`conflict`)", body = ErrorBody),
        (status = 422, description = "`invalid` on `document`, `state_registration`, `address` or `unit_name`; `partner_documents_not_open` (a second document, not open yet, or of a partner with a CPF); `carrier_single_document` (a second one of a carrier); `document_root_mismatch`; `document_taken`; `state_registration_taken`", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<PartnerDocumentInputBody>,
) -> Result<(StatusCode, Json<PartnerDocumentBody>), UseCaseError> {
    let response = usecases
        .register_partner_document
        .handle(
            &actor,
            RegisterPartnerDocumentRequest {
                partner_id: id,
                input: body.into(),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(PartnerDocumentBody {
            data: PartnerDocumentData::from(&response.data),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/partners/{id}/documents/{document_id}",
    operation_id = "party_partner_document_update",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        ("document_id" = Uuid, Path, description = "The document's id"),
    ),
    request_body(
        content = UpdatePartnerDocumentBody,
        description = "The whole document (as in the register) with the `version` read; omitted `unit_name`, `state_registration` or `address` clear them"
    ),
    responses(
        (status = 200, description = "The document with the changes and its new version", body = PartnerDocumentBody),
        (status = 400, description = "Malformed request or unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner, or the document is not this partner's or is of another company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "As in the register: `invalid`, `document_root_mismatch`, `document_taken`, `state_registration_taken`; `document_in_use`: another number for a CNPJ, one of several, with a note still being sent to it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath((id, document_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdatePartnerDocumentBody>,
) -> Result<Json<PartnerDocumentBody>, UseCaseError> {
    let response = usecases
        .update_partner_document
        .handle(
            &actor,
            UpdatePartnerDocumentRequest {
                partner_id: id,
                id: document_id,
                version: body.version,
                input: DocumentInput {
                    unit_name: body.unit_name,
                    document: body.document,
                    state_registration: body.state_registration,
                    address: body.address.map(AddressFields::from),
                },
            },
        )
        .await?;
    Ok(Json(PartnerDocumentBody {
        data: PartnerDocumentData::from(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/partners/{id}/documents/{document_id}",
    operation_id = "party_partner_document_remove",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        ("document_id" = Uuid, Path, description = "The document's id"),
    ),
    responses(
        (status = 204, description = "Removed (soft); the partner's single document fields follow the documents left"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner, or the document is not this partner's or is of another company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Written at the same time by another request (`conflict`)", body = ErrorBody),
        (status = 422, description = "`document_in_use`: a CNPJ, one of several, with a note still being sent to it", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath((id, document_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_partner_document
        .handle(
            &actor,
            RemovePartnerDocumentRequest {
                partner_id: id,
                id: document_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
