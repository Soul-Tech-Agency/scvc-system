use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FiscalState, double_option};
use crate::application::usecases::tax_rule::get::GetTaxRuleRequest;
use crate::application::usecases::tax_rule::list::ListTaxRulesRequest;
use crate::application::usecases::tax_rule::register::RegisterTaxRuleRequest;
use crate::application::usecases::tax_rule::remove::RemoveTaxRuleRequest;
use crate::application::usecases::tax_rule::update::UpdateTaxRuleRequest;
use crate::enterprise::entities::tax_rule::TaxRule;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterTaxRuleBody {
    #[schema(example = "Venda a produtor rural dentro do estado")]
    name: String,
    #[schema(example = "sale")]
    operation: String,
    profile_id: Uuid,
    #[schema(example = "in_state")]
    destination: String,
    #[schema(example = "10059010")]
    ncm: Option<String>,
    #[schema(example = "Venda de produção do estabelecimento")]
    nature: String,
    #[schema(example = "5101")]
    cfop: String,
    #[schema(value_type = Object)]
    taxes: serde_json::Value,
    additional_info: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateTaxRuleBody {
    name: Option<String>,
    operation: Option<String>,
    profile_id: Option<Uuid>,
    destination: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    ncm: Option<Option<String>>,
    nature: Option<String>,
    cfop: Option<String>,
    #[schema(value_type = Option<Object>)]
    taxes: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    additional_info: Option<Option<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleData {
    id: Uuid,
    name: String,
    #[schema(example = "sale")]
    operation: String,
    profile_id: Uuid,
    #[schema(required = true, example = "Produtor rural")]
    profile_name: Option<String>,
    #[schema(example = "in_state")]
    destination: String,
    #[schema(required = true, example = "10059010")]
    ncm: Option<String>,
    nature: String,
    #[schema(example = "5101")]
    cfop: String,
    #[schema(value_type = Object)]
    taxes: serde_json::Value,
    #[schema(required = true)]
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl TaxRuleData {
    fn new(rule: &TaxRule, names: &HashMap<Uuid, String>) -> Self {
        Self {
            id: rule.id(),
            name: rule.name().to_string(),
            operation: rule.scope().operation.as_str().to_string(),
            profile_id: rule.scope().profile_id,
            profile_name: names.get(&rule.scope().profile_id).cloned(),
            destination: rule.scope().destination.as_str().to_string(),
            ncm: rule
                .scope()
                .ncm
                .as_ref()
                .map(|ncm| ncm.as_str().to_string()),
            nature: rule.nature().to_string(),
            cfop: rule.cfop().as_str().to_string(),
            taxes: rule.taxes().clone(),
            additional_info: rule.additional_info().map(str::to_string),
            created_at: rule.created_at(),
            deleted_at: rule.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleBody {
    data: TaxRuleData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleListBody {
    data: Vec<TaxRuleData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TaxRuleListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "sale")]
    operation: Option<String>,
    profile_id: Option<Uuid>,
    #[param(example = "in_state")]
    destination: Option<String>,
    #[param(example = "10059010")]
    ncm: Option<String>,
}

#[utoipa::path(
    post,
    path = "/tax-rules",
    operation_id = "fiscal_tax_rule_register",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterTaxRuleBody,
        description = "One rule per scope (`operation`, `profile_id`, `destination`, and `ncm`, `null` for every product). `taxes` is the accountant's data, kept as given (a JSON object): its fields are still being defined with the accountant"
    ),
    responses(
        (status = 201, description = "The rule", body = TaxRuleBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another rule has this name (`tax_rule_name_in_use`) or this scope (`tax_rule_scope_in_use`), or one was registered at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body): ApiJson<RegisterTaxRuleBody>,
) -> Result<(StatusCode, Json<TaxRuleBody>), UseCaseError> {
    let response = usecases
        .register_tax_rule
        .handle(
            &actor,
            RegisterTaxRuleRequest {
                name: body.name,
                operation: body.operation,
                profile_id: body.profile_id,
                destination: body.destination,
                ncm: body.ncm,
                nature: body.nature,
                cfop: body.cfop,
                taxes: body.taxes,
                additional_info: body.additional_info,
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TaxRuleBody {
            data: TaxRuleData::new(&response.data, &response.profile_names),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/tax-rules",
    operation_id = "fiscal_tax_rule_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(TaxRuleListQuery),
    responses(
        (status = 200, description = "The company's rules not removed, newest first (`created_at`, then `id`), with each profile's name", body = TaxRuleListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page or filter (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<TaxRuleListQuery>,
) -> Result<Json<TaxRuleListBody>, UseCaseError> {
    let response = usecases
        .list_tax_rules
        .handle(
            &actor,
            ListTaxRulesRequest {
                page: query.page,
                per_page: query.per_page,
                operation: query.operation,
                profile_id: query.profile_id,
                destination: query.destination,
                ncm: query.ncm,
            },
        )
        .await?;
    Ok(Json(TaxRuleListBody {
        data: response
            .data
            .iter()
            .map(|rule| TaxRuleData::new(rule, &response.profile_names))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/tax-rules/{id}",
    operation_id = "fiscal_tax_rule_get",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id")),
    responses(
        (status = 200, description = "The rule", body = TaxRuleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaxRuleBody>, UseCaseError> {
    let response = usecases
        .get_tax_rule
        .handle(&actor, GetTaxRuleRequest { id })
        .await?;
    Ok(Json(TaxRuleBody {
        data: TaxRuleData::new(&response.data, &response.profile_names),
    }))
}

#[utoipa::path(
    patch,
    path = "/tax-rules/{id}",
    operation_id = "fiscal_tax_rule_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id")),
    request_body(
        content = UpdateTaxRuleBody,
        description = "Only the fields that change; `ncm: null` makes it a rule for every product and `additional_info: null` clears the text. The rule keeps its id; notes already issued keep what they carried. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The rule with the changes", body = TaxRuleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule or profile in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another rule has this name (`tax_rule_name_in_use`) or this scope (`tax_rule_scope_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateTaxRuleBody>,
) -> Result<Json<TaxRuleBody>, UseCaseError> {
    let response = usecases
        .update_tax_rule
        .handle(
            &actor,
            UpdateTaxRuleRequest {
                id,
                name: body.name,
                operation: body.operation,
                profile_id: body.profile_id,
                destination: body.destination,
                ncm: body.ncm,
                nature: body.nature,
                cfop: body.cfop,
                taxes: body.taxes,
                additional_info: body.additional_info,
            },
        )
        .await?;
    Ok(Json(TaxRuleBody {
        data: TaxRuleData::new(&response.data, &response.profile_names),
    }))
}

#[utoipa::path(
    delete,
    path = "/tax-rules/{id}",
    operation_id = "fiscal_tax_rule_remove",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id")),
    responses(
        (status = 200, description = "The rule, removed; its scope is free for a new rule", body = TaxRuleBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaxRuleBody>, UseCaseError> {
    let response = usecases
        .remove_tax_rule
        .handle(&actor, RemoveTaxRuleRequest { id })
        .await?;
    Ok(Json(TaxRuleBody {
        data: TaxRuleData::new(&response.data, &HashMap::new()),
    }))
}
