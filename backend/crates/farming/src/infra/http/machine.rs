use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FarmingState, present};
use crate::application::usecases::machine::list::ListMachinesRequest;
use crate::application::usecases::machine::register::RegisterMachineRequest;
use crate::application::usecases::machine::update::UpdateMachineRequest;
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::value_objects::machine_kind::MachineKind;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MachineKindData {
    Tractor,
    Harvester,
    Sprayer,
    Planter,
    Truck,
    Other,
}

impl From<MachineKindData> for MachineKind {
    fn from(kind: MachineKindData) -> Self {
        match kind {
            MachineKindData::Tractor => Self::Tractor,
            MachineKindData::Harvester => Self::Harvester,
            MachineKindData::Sprayer => Self::Sprayer,
            MachineKindData::Planter => Self::Planter,
            MachineKindData::Truck => Self::Truck,
            MachineKindData::Other => Self::Other,
        }
    }
}

impl From<MachineKind> for MachineKindData {
    fn from(kind: MachineKind) -> Self {
        match kind {
            MachineKind::Tractor => Self::Tractor,
            MachineKind::Harvester => Self::Harvester,
            MachineKind::Sprayer => Self::Sprayer,
            MachineKind::Planter => Self::Planter,
            MachineKind::Truck => Self::Truck,
            MachineKind::Other => Self::Other,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterMachineBody {
    #[serde(default)]
    #[schema(example = "Trator azul")]
    name: String,
    kind: MachineKindData,
    #[schema(example = "ABC1D23")]
    identification: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMachineBody {
    #[schema(example = "Trator azul")]
    name: Option<String>,
    kind: Option<MachineKindData>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "ABC1D23")]
    identification: Option<Option<String>>,
    active: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MachineData {
    id: Uuid,
    #[schema(example = "Trator azul")]
    name: String,
    kind: MachineKindData,
    /// The plate or the serial number.
    #[schema(required = true, example = "ABC1D23")]
    identification: Option<String>,
    active: bool,
    created_at: DateTime<Utc>,
}

impl From<&Machine> for MachineData {
    fn from(machine: &Machine) -> Self {
        Self {
            id: machine.id(),
            name: machine.name().to_string(),
            kind: machine.kind().into(),
            identification: machine.identification().map(str::to_string),
            active: machine.is_active(),
            created_at: machine.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MachineBody {
    data: MachineData,
}

impl MachineBody {
    fn new(machine: &Machine) -> Self {
        Self {
            data: machine.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MachineListBody {
    data: Vec<MachineData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MachineListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "Trator")]
    search: Option<String>,
    active: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/machines",
    operation_id = "farming_machine_register",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterMachineBody,
    responses(
        (status = 201, description = "The machine, active", body = MachineBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another machine of the company has this name (`machine_name_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FarmingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterMachineBody>,
) -> Result<(StatusCode, Json<MachineBody>), UseCaseError> {
    let response = usecases
        .register_machine
        .handle(
            &actor,
            RegisterMachineRequest {
                name: body.name,
                kind: body.kind.into(),
                identification: body.identification,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(MachineBody::new(&response.data))))
}

#[utoipa::path(
    get,
    path = "/machines",
    operation_id = "farming_machine_list",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(MachineListQuery),
    responses(
        (status = 200, description = "The company's machines, by `name`, then `id`", body = MachineListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company is not a farm (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page or search (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FarmingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<MachineListQuery>,
) -> Result<Json<MachineListBody>, UseCaseError> {
    let response = usecases
        .list_machines
        .handle(
            &actor,
            ListMachinesRequest {
                page: query.page,
                per_page: query.per_page,
                search: query.search,
                active: query.active,
            },
        )
        .await?;
    Ok(Json(MachineListBody {
        data: response.data.iter().map(MachineData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    patch,
    path = "/machines/{id}",
    operation_id = "farming_machine_update",
    tag = "farming",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The machine's id")),
    request_body(
        content = UpdateMachineBody,
        description = "Only the fields that change; `identification` null clears it, `active` false deactivates the machine; any other field answers 400"
    ),
    responses(
        (status = 200, description = "The machine with the changes", body = MachineBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `field:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such machine in the company, or the company is not a farm (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another machine of the company has this name (`machine_name_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FarmingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateMachineBody>,
) -> Result<Json<MachineBody>, UseCaseError> {
    let response = usecases
        .update_machine
        .handle(
            &actor,
            UpdateMachineRequest {
                id,
                name: body.name,
                kind: body.kind.map(Into::into),
                identification: body.identification,
                active: body.active,
            },
        )
        .await?;
    Ok(Json(MachineBody::new(&response.data)))
}
