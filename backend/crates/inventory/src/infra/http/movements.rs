use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as InventoryState;
use super::enums;
use crate::application::usecases::movement::get::GetMovementRequest;
use crate::application::usecases::movement::list::ListMovementsRequest;
use crate::application::usecases::movement::register::{
    DestinationRequest, RegisterMovementRequest,
};
use crate::application::usecases::movement::reverse::ReverseMovementRequest;
use crate::enterprise::entities::Movement;
use crate::enterprise::value_objects::AdjustmentDirection;

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    Increase,
    Decrease,
}

impl From<Direction> for AdjustmentDirection {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::Increase => Self::Increase,
            Direction::Decrease => Self::Decrease,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct DestinationBody {
    company_id: Option<Uuid>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RegisterMovementBody {
    kind: MovementKind,
    occurred_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: Option<i64>,
    direction: Option<Direction>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    transfer_purpose: Option<TransferPurpose>,
    destination: Option<DestinationBody>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListMovementsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    kind: Option<MovementKind>,
    used_in_harvest_id: Option<Uuid>,
    #[param(value_type = Option<enums::MovementOrigin>)]
    origin: Option<String>,
    origin_id: Option<Uuid>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    own_stock: Option<bool>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MovementLineData {
    line: i16,
    company_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MovementData {
    id: Uuid,
    company_id: Uuid,
    kind: MovementKind,
    origin: enums::MovementOrigin,
    origin_id: Option<Uuid>,
    transfer_purpose: Option<TransferPurpose>,
    reason: Option<String>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    lines: Vec<MovementLineData>,
    reversed_by: Option<Uuid>,
}

impl From<&Movement> for MovementData {
    fn from(movement: &Movement) -> Self {
        Self {
            id: movement.id(),
            company_id: movement.company_id(),
            kind: movement.kind(),
            origin: movement.origin().into(),
            origin_id: movement.origin().id(),
            transfer_purpose: movement.transfer_purpose(),
            reason: movement.reason().map(str::to_string),
            counterparty_id: movement.counterparty_id(),
            used_in_harvest_id: movement.used_in_harvest_id(),
            occurred_at: movement.occurred_at(),
            created_at: movement.created_at(),
            lines: movement
                .lines()
                .iter()
                .map(|l| MovementLineData {
                    line: l.line,
                    company_id: l.company_id,
                    product_id: l.product_id,
                    owner_id: l.owner_id,
                    harvest_id: l.harvest_id,
                    quantity: l.quantity,
                    cost: l.cost,
                })
                .collect(),
            reversed_by: movement.reversed_by(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MovementResponse {
    data: MovementData,
}

impl MovementResponse {
    fn of(movement: &Movement) -> ApiJson<Self> {
        ApiJson(Self {
            data: movement.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct MovementListResponse {
    data: Vec<MovementData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/movements",
    tag = "inventory",
    request_body = RegisterMovementBody,
    responses(
        (status = 201, description = "Movimento registrado", body = MovementResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão, nesta empresa ou na de destino", body = ErrorBody),
        (status = 404, description = "Produto, safra, parceiro ou empresa não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "Dados inválidos, `insufficient_stock` ou `companies_not_same_owner`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): InventoryState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterMovementBody>,
) -> Result<(StatusCode, ApiJson<MovementResponse>), UseCaseError> {
    let response = usecases
        .register_movement
        .handle(
            &actor,
            RegisterMovementRequest {
                kind: body.kind,
                occurred_at: body.occurred_at,
                reason: body.reason,
                product_id: body.product_id,
                owner_id: body.owner_id,
                harvest_id: body.harvest_id,
                quantity: body.quantity,
                cost: body.cost,
                direction: body.direction.map(AdjustmentDirection::from),
                counterparty_id: body.counterparty_id,
                used_in_harvest_id: body.used_in_harvest_id,
                transfer_purpose: body.transfer_purpose,
                destination: body.destination.map(|d| DestinationRequest {
                    company_id: d.company_id,
                    product_id: d.product_id,
                    owner_id: d.owner_id,
                    harvest_id: d.harvest_id,
                }),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, MovementResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/movements",
    tag = "inventory",
    params(ListMovementsQuery),
    responses(
        (status = 200, description = "Os movimentos com uma linha na empresa ativa", body = MovementListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 422, description = "Paginação ou origem inválida, ou `own_stock` com `owner_id`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): InventoryState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListMovementsQuery>,
) -> Result<ApiJson<MovementListResponse>, UseCaseError> {
    let response = usecases
        .list_movements
        .handle(
            &actor,
            ListMovementsRequest {
                product_id: query.product_id,
                owner_id: query.owner_id,
                harvest_id: query.harvest_id,
                kind: query.kind,
                used_in_harvest_id: query.used_in_harvest_id,
                origin: query.origin,
                origin_id: query.origin_id,
                from: query.from,
                to: query.to,
                own_stock: query.own_stock.unwrap_or(false),
                page: PageRequest::new(query.page, query.per_page)?,
            },
        )
        .await?;
    Ok(ApiJson(MovementListResponse {
        data: response.data.iter().map(MovementData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/movements/{id}",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do movimento")),
    responses(
        (status = 200, description = "O movimento, com suas linhas", body = MovementResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<MovementResponse>, UseCaseError> {
    let response = usecases
        .get_movement
        .handle(&actor, GetMovementRequest { id })
        .await?;
    Ok(MovementResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/movements/{id}/reverse",
    tag = "inventory",
    params(("id" = Uuid, Path, description = "Id do movimento")),
    responses(
        (status = 200, description = "O estorno registrado", body = MovementResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 409, description = "Conflito", body = ErrorBody),
        (status = 422, description = "`movement_not_reversible` ou `insufficient_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn reverse(
    State(usecases): InventoryState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<MovementResponse>, UseCaseError> {
    let response = usecases
        .reverse_movement
        .handle(&actor, ReverseMovementRequest { id })
        .await?;
    Ok(MovementResponse::of(&response.data))
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use serde_json::json;
    use shared_kernel::value_objects::MovementKind;
    use utoipa::IntoParams;

    use super::*;
    use crate::enterprise::entities::movement::tests::{draft, line};

    #[test]
    fn origin_and_reversed_by_are_on_the_wire() {
        let company_id = Uuid::now_v7();
        let entry = Movement::new(
            draft(
                MovementKind::Entry,
                vec![line(company_id, Uuid::now_v7(), 5)],
            ),
            Utc::now(),
        )
        .unwrap();
        let reversal = entry.reversal(Utc::now());
        let reversed = entry.clone().with_reversed_by(Some(reversal.id()));

        let plain = serde_json::to_value(MovementData::from(&entry)).unwrap();
        let marked = serde_json::to_value(MovementData::from(&reversed)).unwrap();
        let undo = serde_json::to_value(MovementData::from(&reversal)).unwrap();

        assert_eq!(plain["origin"], json!("manual"));
        assert_eq!(plain["reversed_by"], json!(null));
        assert_eq!(marked["reversed_by"], json!(reversal.id()));
        assert_eq!(undo["origin"], json!("reversal"));
        assert_eq!(undo["origin_id"], json!(entry.id()));
    }

    #[test]
    fn the_list_documents_own_stock_and_the_origin_enum() {
        let params = serde_json::to_value(ListMovementsQuery::into_params(|| None)).unwrap();
        let schema_of = |name: &str| {
            params
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == json!(name))
                .unwrap()["schema"]
                .to_string()
        };

        assert!(schema_of("own_stock").contains("boolean"));
        assert!(schema_of("origin").contains("MovementOrigin"));
    }
}
