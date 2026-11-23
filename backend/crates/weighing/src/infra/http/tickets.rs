use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::State as WeighingState;
use super::enums;
use crate::application::usecases::ticket::get::GetTicketRequest;
use crate::application::usecases::ticket::list::ListTicketsRequest;
use crate::application::usecases::ticket::purge::PurgeTicketRequest;
use crate::application::usecases::ticket::register::{
    DiscountInput, ParticipantInput, ProductInput, RegisterTicketRequest,
};
use crate::application::usecases::ticket::remove::RemoveTicketRequest;
use crate::application::usecases::ticket::repost::RepostTicketRequest;
use crate::application::usecases::ticket::revert::RevertTicketRequest;
use crate::application::usecases::ticket::summary::{
    DirectionTotals, ProductTotals, SummarizeTicketsRequest, TicketSummary,
};
use crate::enterprise::entities::Ticket;
use shared_kernel::value_objects::PartnerType;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProductBody {
    external_id: String,
    name: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ParticipantBody {
    #[schema(value_type = PartnerType)]
    partner_type: String,
    external_id: String,
    name: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiscountBody {
    external_id: String,
    name: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "18.0")]
    measured_value: Option<Decimal>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "4.5")]
    discount_percentage: Option<Decimal>,
    weight_kg: i32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegisterTicketBody {
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    #[schema(value_type = enums::TicketDirection)]
    direction: String,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    #[serde(default)]
    tractor_plate: Option<String>,
    #[serde(default)]
    trailer_plates: Option<Vec<String>>,
    #[serde(default)]
    product: Option<ProductBody>,
    #[serde(default)]
    participants: Option<Vec<ParticipantBody>>,
    #[serde(default)]
    discounts: Option<Vec<DiscountBody>>,
    #[serde(default)]
    third_party: Option<bool>,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RepostTicketBody {
    #[serde(default)]
    harvest_id: Option<Uuid>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListTicketsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    scale_id: Option<Uuid>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    scale_code: Option<String>,
    #[param(value_type = Option<enums::TicketDirection>)]
    direction: Option<String>,
    #[param(value_type = Option<Vec<enums::TicketStockStatus>>, style = Form, explode = false)]
    stock_status: Option<String>,
    product_alias_id: Option<Uuid>,
    participant_alias_id: Option<Uuid>,
    product_id: Option<Uuid>,
    partner_id: Option<Uuid>,
    #[param(value_type = Option<PartnerType>)]
    partner_type: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketProductData {
    name: String,
    alias_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketParticipantData {
    partner_type: PartnerType,
    name: String,
    alias_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketDiscountData {
    name: String,
    alias_id: Uuid,
    #[schema(value_type = Option<String>, example = "18.000")]
    measured_value: Option<Decimal>,
    #[schema(value_type = Option<String>, example = "4.500")]
    discount_percentage: Option<Decimal>,
    weight_kg: i32,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketData {
    id: Uuid,
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: enums::TicketDirection,
    tare_weight_kg: i32,
    gross_weight_kg: i32,
    net_weight_kg: i32,
    final_weight_kg: i32,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    product: Option<TicketProductData>,
    participants: Vec<TicketParticipantData>,
    discounts: Vec<TicketDiscountData>,
    stock_status: enums::TicketStockStatus,
    stock_movement_id: Option<Uuid>,
    stock_rejection: Option<String>,
    harvest_id: Option<Uuid>,
    alerted_at: Option<DateTime<Utc>>,
    third_party: bool,
    corrected: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Ticket> for TicketData {
    fn from(ticket: &Ticket) -> Self {
        let stock = ticket.stock();
        Self {
            id: ticket.id(),
            scale_id: ticket.scale_id(),
            external_id: ticket.external_id().to_string(),
            scale_code: ticket.scale_code().to_string(),
            direction: ticket.direction().into(),
            tare_weight_kg: ticket.tare_weight_kg(),
            gross_weight_kg: ticket.gross_weight_kg(),
            net_weight_kg: ticket.net_weight_kg(),
            final_weight_kg: ticket.final_weight_kg(),
            first_weighing_at: ticket.first_weighing_at(),
            second_weighing_at: ticket.second_weighing_at(),
            tractor_plate: ticket.tractor_plate().map(|p| p.as_str().to_string()),
            trailer_plates: ticket
                .trailer_plates()
                .iter()
                .map(|p| p.as_str().to_string())
                .collect(),
            product: ticket.product().map(|p| TicketProductData {
                name: p.name.clone(),
                alias_id: p.alias_id,
            }),
            participants: ticket
                .participants()
                .iter()
                .map(|p| TicketParticipantData {
                    partner_type: p.partner_type,
                    name: p.name.clone(),
                    alias_id: p.alias_id,
                })
                .collect(),
            discounts: ticket
                .discounts()
                .iter()
                .map(|d| TicketDiscountData {
                    name: d.name.clone(),
                    alias_id: d.alias_id,
                    measured_value: d.measured_value,
                    discount_percentage: d.discount_percentage,
                    weight_kg: d.weight_kg,
                })
                .collect(),
            stock_status: stock.status.into(),
            stock_movement_id: stock.movement_id,
            stock_rejection: stock.rejection.clone(),
            harvest_id: stock.harvest_id,
            alerted_at: stock.alerted_at,
            third_party: ticket.third_party(),
            corrected: false,
            created_at: ticket.created_at(),
            deleted_at: ticket.deleted_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketResponse {
    data: TicketData,
}

impl TicketResponse {
    fn of(ticket: &Ticket) -> ApiJson<Self> {
        ApiJson(Self {
            data: ticket.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketListResponse {
    data: Vec<TicketData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/tickets",
    tag = "weighing",
    request_body = RegisterTicketBody,
    responses(
        (status = 201, description = "Ticket importado", body = TicketResponse),
        (status = 200, description = "Reenvio com os mesmos dados: o ticket como está agora", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou campo desconhecido", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Balança não encontrada ou removida", body = ErrorBody),
        (status = 409, description = "`ticket_conflict`: reenviado com outros dados", body = ErrorBody),
        (status = 422, description = "Dados inválidos", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn register(
    State(usecases): WeighingState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterTicketBody>,
) -> Result<(StatusCode, ApiJson<TicketResponse>), UseCaseError> {
    let response = usecases
        .register_ticket
        .handle(
            &actor,
            RegisterTicketRequest {
                scale_id: body.scale_id,
                external_id: body.external_id,
                scale_code: body.scale_code,
                direction: body.direction,
                tare_weight_kg: body.tare_weight_kg,
                gross_weight_kg: body.gross_weight_kg,
                first_weighing_at: body.first_weighing_at,
                second_weighing_at: body.second_weighing_at,
                tractor_plate: body.tractor_plate,
                trailer_plates: body.trailer_plates,
                product: body.product.map(|p| ProductInput {
                    external_id: p.external_id,
                    name: p.name,
                }),
                participants: body.participants.map(|list| {
                    list.into_iter()
                        .map(|p| ParticipantInput {
                            partner_type: p.partner_type,
                            external_id: p.external_id,
                            name: p.name,
                        })
                        .collect()
                }),
                discounts: body.discounts.map(|list| {
                    list.into_iter()
                        .map(|d| DiscountInput {
                            external_id: d.external_id,
                            name: d.name,
                            measured_value: d.measured_value,
                            discount_percentage: d.discount_percentage,
                            weight_kg: d.weight_kg,
                        })
                        .collect()
                }),
                third_party: body.third_party,
            },
        )
        .await?;
    let status = if response.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, TicketResponse::of(&response.data)))
}

#[utoipa::path(
    get,
    path = "/tickets",
    tag = "weighing",
    params(ListTicketsQuery),
    responses(
        (status = 200, description = "Os tickets da empresa ativa, da 2ª pesagem mais recente para a mais antiga", body = TicketListResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 422, description = "Paginação ou filtro inválido", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn list(
    State(usecases): WeighingState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ListTicketsQuery>,
) -> Result<ApiJson<TicketListResponse>, UseCaseError> {
    let response = usecases
        .list_tickets
        .handle(
            &actor,
            ListTicketsRequest {
                scale_id: query.scale_id,
                from: query.from,
                to: query.to,
                scale_code: query.scale_code,
                direction: query.direction,
                stock_status: query.stock_status,
                product_alias_id: query.product_alias_id,
                participant_alias_id: query.participant_alias_id,
                product_id: query.product_id,
                partner_id: query.partner_id,
                partner_type: query.partner_type,
                page: Some(PageRequest::new(query.page, query.per_page)?),
            },
        )
        .await?;
    Ok(ApiJson(TicketListResponse {
        data: response.data.iter().map(TicketData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/tickets/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do ticket")),
    responses(
        (status = 200, description = "O ticket", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn get(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TicketResponse>, UseCaseError> {
    let response = usecases
        .get_ticket
        .handle(&actor, GetTicketRequest { id })
        .await?;
    Ok(TicketResponse::of(&response.data))
}

#[utoipa::path(
    delete,
    path = "/tickets/{id}",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do ticket")),
    responses(
        (status = 200, description = "Ticket removido", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`ticket_in_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn remove(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TicketResponse>, UseCaseError> {
    let response = usecases
        .remove_ticket
        .handle(&actor, RemoveTicketRequest { id })
        .await?;
    Ok(TicketResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/purge",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do ticket")),
    responses(
        (status = 200, description = "Ticket apagado, como estava", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Só o dono", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`ticket_in_stock`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []))
)]
pub(crate) async fn purge(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TicketResponse>, UseCaseError> {
    let response = usecases
        .purge_ticket
        .handle(&actor, PurgeTicketRequest { id })
        .await?;
    Ok(TicketResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/repost",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do ticket")),
    request_body = RepostTicketBody,
    responses(
        (status = 200, description = "Ticket relançado no estoque", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Ticket ou safra não encontrado", body = ErrorBody),
        (status = 422, description = "`ticket_not_repostable`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn repost(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RepostTicketBody>,
) -> Result<ApiJson<TicketResponse>, UseCaseError> {
    let response = usecases
        .repost_ticket
        .handle(
            &actor,
            RepostTicketRequest {
                id,
                harvest_id: body.harvest_id,
            },
        )
        .await?;
    Ok(TicketResponse::of(&response.data))
}

#[utoipa::path(
    post,
    path = "/tickets/{id}/revert",
    tag = "weighing",
    params(("id" = Uuid, Path, description = "Id do ticket")),
    responses(
        (status = 200, description = "Estorno pedido ao estoque", body = TicketResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Não encontrado", body = ErrorBody),
        (status = 422, description = "`ticket_not_posted`", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn revert(
    State(usecases): WeighingState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<ApiJson<TicketResponse>, UseCaseError> {
    let response = usecases
        .revert_ticket
        .handle(&actor, RevertTicketRequest { id })
        .await?;
    Ok(TicketResponse::of(&response.data))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryTotals {
    count: i64,
    net_weight_kg: i64,
}

impl From<DirectionTotals> for TicketSummaryTotals {
    fn from(totals: DirectionTotals) -> Self {
        Self {
            count: totals.count,
            net_weight_kg: totals.net_weight_kg,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryThirdParty {
    count: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryProduct {
    product_id: Option<Uuid>,
    product_name: Option<String>,
    inbound: TicketSummaryTotals,
    outbound: TicketSummaryTotals,
}

impl From<&ProductTotals> for TicketSummaryProduct {
    fn from(row: &ProductTotals) -> Self {
        Self {
            product_id: row.product_id,
            product_name: row.product_name.clone(),
            inbound: row.inbound.into(),
            outbound: row.outbound.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryAttention {
    awaiting_links: i64,
    rejected: i64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryData {
    date: NaiveDate,
    #[schema(value_type = String, format = DateTime)]
    as_of: DateTime<FixedOffset>,
    inbound: TicketSummaryTotals,
    outbound: TicketSummaryTotals,
    third_party: TicketSummaryThirdParty,
    by_product: Vec<TicketSummaryProduct>,
    needs_attention: TicketSummaryAttention,
}

impl From<&TicketSummary> for TicketSummaryData {
    fn from(summary: &TicketSummary) -> Self {
        Self {
            date: summary.date,
            as_of: summary.as_of,
            inbound: summary.inbound.into(),
            outbound: summary.outbound.into(),
            third_party: TicketSummaryThirdParty {
                count: summary.third_party,
            },
            by_product: summary
                .by_product
                .iter()
                .map(TicketSummaryProduct::from)
                .collect(),
            needs_attention: TicketSummaryAttention {
                awaiting_links: summary.awaiting_links,
                rejected: summary.rejected,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TicketSummaryResponse {
    data: TicketSummaryData,
}

#[utoipa::path(
    get,
    path = "/tickets/summary",
    tag = "weighing",
    responses(
        (status = 200, description = "Os totais da balança hoje (data de Brasília), por direção e por produto, e os tickets que precisam de atenção de qualquer dia; pesos líquidos em kg", body = TicketSummaryResponse),
        (status = 400, description = "Requisição inválida ou nenhuma empresa ativa", body = ErrorBody),
        (status = 401, description = "Não autenticado", body = ErrorBody),
        (status = 403, description = "Sem permissão", body = ErrorBody),
        (status = 404, description = "Módulo indisponível para a empresa", body = ErrorBody),
        (status = 500, description = "Erro interno", body = ErrorBody),
    ),
    security(("session" = []), ("integration_key" = []))
)]
pub(crate) async fn summary(
    State(usecases): WeighingState,
    actor: Actor,
) -> Result<impl IntoResponse, UseCaseError> {
    let response = usecases
        .summarize_tickets
        .handle(&actor, SummarizeTicketsRequest { now: Utc::now() })
        .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        ApiJson(TicketSummaryResponse {
            data: TicketSummaryData::from(&response.data),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use utoipa::IntoParams;

    use super::*;
    use crate::enterprise::entities::ticket::tests::{fields, ticket};

    #[test]
    fn the_typed_enums_keep_the_stored_values_on_the_wire() {
        let ticket = ticket(fields(Uuid::now_v7(), Uuid::now_v7()));

        let body = serde_json::to_value(TicketData::from(&ticket)).unwrap();

        assert_eq!(body["direction"], json!("inbound"));
        assert_eq!(body["stock_status"], json!(ticket.stock().status.as_str()));
        let types: Vec<&Value> = body["participants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| &p["partner_type"])
            .collect();
        assert_eq!(types, vec![&json!("producer"), &json!("customer")]);
    }

    #[test]
    fn the_list_filters_are_documented_as_enums() {
        let params = serde_json::to_value(ListTicketsQuery::into_params(|| None)).unwrap();
        let schema_of = |name: &str| {
            params
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["name"] == json!(name))
                .unwrap()["schema"]
                .to_string()
        };

        assert!(schema_of("direction").contains("TicketDirection"));
        assert!(schema_of("stock_status").contains("TicketStockStatus"));
        assert!(schema_of("partner_type").contains("PartnerType"));
    }

    #[test]
    fn the_stock_status_filter_is_a_comma_separated_array() {
        let params = serde_json::to_value(ListTicketsQuery::into_params(|| None)).unwrap();
        let status = params
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == json!("stock_status"))
            .unwrap();

        assert_eq!(status["style"], json!("form"));
        assert_eq!(status["explode"], json!(false));
        assert!(status["schema"].to_string().contains("array"));
    }
}
