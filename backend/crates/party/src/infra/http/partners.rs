use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{Address, AddressFields, PartnerType};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{State as PartyState, double_option};
use crate::application::usecases::partner::get::GetPartnerRequest;
use crate::application::usecases::partner::list::ListPartnersRequest;
use crate::application::usecases::partner::purge::PurgePartnerRequest;
use crate::application::usecases::partner::register::RegisterPartnerRequest;
use crate::application::usecases::partner::remove::RemovePartnerRequest;
use crate::application::usecases::partner::update::UpdatePartnerRequest;
use crate::enterprise::entities::Partner;

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct AddressData {
    street: String,
    number: String,
    complement: Option<String>,
    district: String,
    city: String,
    city_code: String,
    state: String,
    zip: String,
}

impl From<AddressData> for AddressFields {
    fn from(data: AddressData) -> Self {
        Self {
            street: data.street,
            number: data.number,
            complement: data.complement,
            district: data.district,
            city: data.city,
            city_code: data.city_code,
            state: data.state,
            zip: data.zip,
        }
    }
}

impl From<&Address> for AddressData {
    fn from(address: &Address) -> Self {
        Self {
            street: address.street().to_string(),
            number: address.number().to_string(),
            complement: address.complement().map(str::to_string),
            district: address.district().to_string(),
            city: address.city().to_string(),
            city_code: address.city_code().to_string(),
            state: address.state().to_string(),
            zip: address.zip().to_string(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterPartnerBody {
    name: String,
    phone: String,
    document: String,
    types: Vec<PartnerType>,
    state_registration: Option<String>,
    address: Option<AddressData>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct UpdatePartnerBody {
    name: Option<String>,
    phone: Option<String>,
    document: Option<String>,
    types: Option<Vec<PartnerType>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, nullable)]
    state_registration: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<AddressData>, nullable)]
    address: Option<Option<AddressData>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListPartnersQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[serde(rename = "type")]
    #[param(rename = "type")]
    partner_type: Option<PartnerType>,
    search: Option<String>,
    ids: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PartnerData {
    id: Uuid,
    name: String,
    phone: String,
    document: String,
    types: Vec<PartnerType>,
    state_registration: Option<String>,
    address: Option<AddressData>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Partner> for PartnerData {
    fn from(partner: &Partner) -> Self {
        Self {
            id: partner.id(),
            name: partner.name().to_string(),
            phone: partner.phone().as_str().to_string(),
            document: partner.document().as_str().to_string(),
            types: partner.types().to_vec(),
            state_registration: partner.state_registration().map(str::to_string),
            address: partner.address().map(AddressData::from),
            created_at: partner.created_at(),
            deleted_at: partner.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PartnerResponse {
    data: PartnerData,
}

impl PartnerResponse {
    fn of(partner: &Partner) -> ApiJson<Self> {
        ApiJson(Self {
            data: partner.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PartnerListResponse {
    data: Vec<PartnerData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/partners",
    tag = "party",
    request_body = RegisterPartnerBody,
    responses(
        (status = 201, description = "Parceiro cadastrado", body = PartnerResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `document_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): PartyState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterPartnerBody>,
) -> Result<(StatusCode, ApiJson<PartnerResponse>), UseCaseError> {
    let response = usecases
        .register_partner
        .handle(
            &actor,
            RegisterPartnerRequest {
                name: body.name,
                phone: body.phone,
                document: body.document,
                types: body.types,
                state_registration: body.state_registration,
                address: body.address.map(AddressFields::from),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, PartnerResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/partners",
    tag = "party",
    params(ListPartnersQuery),
    responses(
        (status = 200, description = "Os parceiros da empresa ativa", body = PartnerListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação inválida", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListPartnersQuery>,
) -> Result<ApiJson<PartnerListResponse>, UseCaseError> {
    let response = usecases
        .list_partners
        .handle(
            &actor,
            ListPartnersRequest {
                partner_type: query.partner_type,
                search: query.search,
                ids: query.ids,
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(PartnerListResponse {
        data: response.data.iter().map(PartnerData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/partners/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do parceiro")),
    responses(
        (status = 200, description = "O parceiro", body = PartnerResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<PartnerResponse>, UseCaseError> {
    let response = usecases
        .get_partner
        .handle(&actor, GetPartnerRequest { id })
        .await?;
    Ok(PartnerResponse::of(&response.data))
}

#[utoipa::path(
    patch,
    path = "/partners/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do parceiro")),
    request_body = UpdatePartnerBody,
    responses(
        (status = 200, description = "Parceiro alterado", body = PartnerResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, ou `document_in_use`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePartnerBody>,
) -> Result<ApiJson<PartnerResponse>, UseCaseError> {
    let response = usecases
        .update_partner
        .handle(
            &actor,
            UpdatePartnerRequest {
                id,
                name: body.name,
                phone: body.phone,
                document: body.document,
                types: body.types,
                state_registration: body.state_registration,
                address: body.address.map(|address| address.map(AddressFields::from)),
            },
        )
        .await?;
    Ok(PartnerResponse::of(&response.data))
}

#[utoipa::path(
    delete,
    path = "/partners/{id}",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do parceiro")),
    responses(
        (status = 200, description = "Parceiro removido", body = PartnerResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<PartnerResponse>, UseCaseError> {
    let response = usecases
        .remove_partner
        .handle(&actor, RemovePartnerRequest { id })
        .await?;
    Ok(PartnerResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/partners/{id}/purge",
    tag = "party",
    params(("id" = Uuid, Path, description = "Id do parceiro")),
    responses(
        (status = 200, description = "Parceiro apagado; o parceiro como era antes", body = PartnerResponse),
        (status = 400, description = "Nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Somente o dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`partner_has_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn purge(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<PartnerResponse>, UseCaseError> {
    let response = usecases
        .purge_partner
        .handle(&actor, PurgePartnerRequest { id })
        .await?;
    Ok(PartnerResponse::of(&response.data))
}
