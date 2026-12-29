use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{FiscalState, double_option};
use crate::application::usecases::tax_rule::get::GetTaxRuleRequest;
use crate::application::usecases::tax_rule::list::ListTaxRulesRequest;
use crate::application::usecases::tax_rule::register::RegisterTaxRuleRequest;
use crate::application::usecases::tax_rule::remove::RemoveTaxRuleRequest;
use crate::application::usecases::tax_rule::update::UpdateTaxRuleRequest;
use crate::application::usecases::tax_rule::versions::{
    ListVersionsRequest, RegisterVersionRequest, RemoveVersionRequest, TaxRuleHistoryRequest,
    UpdateVersionRequest, VersionInput, VersionPatch,
};
use crate::enterprise::entities::tax_rule::{TaxRule, TaxRuleVersion};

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
    #[schema(example = "2027-01-01")]
    valid_from: Option<NaiveDate>,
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
    #[schema(required = true)]
    nature: Option<String>,
    #[schema(required = true, example = "5101")]
    cfop: Option<String>,
    #[schema(required = true, value_type = Option<Object>)]
    taxes: Option<serde_json::Value>,
    #[schema(required = true)]
    additional_info: Option<String>,
    #[schema(required = true)]
    current_version: Option<TaxRuleVersionData>,
    #[schema(required = true, example = "2027-01-01")]
    next_change_on: Option<NaiveDate>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleVersionData {
    id: Uuid,
    rule_id: Uuid,
    #[schema(required = true, example = "2027-01-01")]
    valid_from: Option<NaiveDate>,
    nature: String,
    #[schema(example = "5101")]
    cfop: String,
    #[schema(value_type = Object)]
    taxes: serde_json::Value,
    #[schema(value_type = Vec<String>, example = json!(["taxes.icms.cst"]))]
    pending_taxes: Vec<&'static str>,
    #[schema(required = true)]
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
}

impl TaxRuleVersionData {
    fn new(version: &TaxRuleVersion) -> Self {
        Self {
            id: version.id(),
            rule_id: version.rule_id(),
            valid_from: version.valid_from(),
            nature: version.nature().to_string(),
            cfop: version.cfop().as_str().to_string(),
            taxes: version.taxes().clone(),
            pending_taxes: version.pending_taxes(),
            additional_info: version.additional_info().map(str::to_string),
            created_at: version.created_at(),
        }
    }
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
            nature: rule.version().map(|version| version.nature().to_string()),
            cfop: rule
                .version()
                .map(|version| version.cfop().as_str().to_string()),
            taxes: rule.version().map(|version| version.taxes().clone()),
            additional_info: rule
                .version()
                .and_then(|version| version.additional_info().map(str::to_string)),
            current_version: rule.version().map(TaxRuleVersionData::new),
            next_change_on: rule.next_change_on(),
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
        description = "One rule per scope (`operation`, `profile_id`, `destination`, and `ncm`, `null` for every product). `taxes` holds the accountant's values as text, never suggested: `icms` (`cst` 00, 20, 40, 41, 50, 51 or 90; `origin`; `base_mode`, `rate`, `base_reduction`, `deferral` and `exemption_reason` when the CST carries them), `pis` and `cofins` (`cst`, `rate` when taxed), `ibs_cbs` (`cst`, `class_code`, `ibs_state_rate`, `ibs_municipal_rate`, `cbs_rate`; empty for a note without the group) and the optional `benefit_code`; a field missing or not carried by the CST answers 422 `invalid` on it (e.g., `taxes.icms.rate`). The content becomes the rule's first version; `valid_from` (optional, today or later in Brasília) is when it starts, empty for \"desde sempre\""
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
                valid_from: body.valid_from,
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
        description = "Only the fields that change; `ncm: null` makes it a rule for every product and `additional_info: null` clears the text. `name` and the scope change the rule; `nature`, `cfop`, `taxes` and `additional_info` change the version in force today, which must not have been used by a note. The rule keeps its id; notes already issued keep what they carried. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The rule with the changes", body = TaxRuleBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule or profile in the company, or it was removed, or the version in force was removed meanwhile (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another rule has this name (`tax_rule_name_in_use`) or this scope (`tax_rule_scope_in_use`), the version in force today was used by a note (`tax_rule_version_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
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

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterTaxRuleVersionBody {
    #[schema(example = "2027-01-01")]
    valid_from: NaiveDate,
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
pub struct UpdateTaxRuleVersionBody {
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true, value_type = Option<NaiveDate>)]
    valid_from: Option<Option<NaiveDate>>,
    nature: Option<String>,
    cfop: Option<String>,
    #[schema(value_type = Option<Object>)]
    taxes: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    additional_info: Option<Option<String>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleVersionBody {
    data: TaxRuleVersionData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleVersionListBody {
    data: Vec<TaxRuleVersionData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleChangeData {
    #[schema(example = "fiscal.tax_rule.version_register")]
    action: String,
    #[schema(required = true, example = "Maria Souza")]
    actor_name: Option<String>,
    by_assistant: bool,
    #[schema(required = true, value_type = Option<Object>)]
    before: Option<serde_json::Value>,
    #[schema(required = true, value_type = Option<Object>)]
    after: Option<serde_json::Value>,
    at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TaxRuleHistoryBody {
    data: Vec<TaxRuleChangeData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TaxRuleHistoryQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/tax-rules/{id}/versions",
    operation_id = "fiscal_tax_rule_version_list",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id")),
    responses(
        (status = 200, description = "The rule's versions not removed, by `valid_from` (\"desde sempre\" first)", body = TaxRuleVersionListBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn versions(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<TaxRuleVersionListBody>, UseCaseError> {
    let response = usecases
        .list_tax_rule_versions
        .handle(&actor, ListVersionsRequest { rule_id: id })
        .await?;
    Ok(Json(TaxRuleVersionListBody {
        data: response.data.iter().map(TaxRuleVersionData::new).collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/tax-rules/{id}/versions",
    operation_id = "fiscal_tax_rule_version_register",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id")),
    request_body(
        content = RegisterTaxRuleVersionBody,
        description = "\"Nova vigência\": the whole content of a new version, from `valid_from` (required, today or later in Brasília, not the date of another version of the rule). Any other field answers 400"
    ),
    responses(
        (status = 201, description = "The new version", body = TaxRuleVersionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The rule already has a version from this date (`tax_rule_version_date_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register_version(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterTaxRuleVersionBody>,
) -> Result<(StatusCode, Json<TaxRuleVersionBody>), UseCaseError> {
    let response = usecases
        .register_tax_rule_version
        .handle(
            &actor,
            RegisterVersionRequest {
                rule_id: id,
                version: VersionInput {
                    valid_from: Some(body.valid_from),
                    nature: body.nature,
                    cfop: body.cfop,
                    taxes: body.taxes,
                    additional_info: body.additional_info,
                },
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(TaxRuleVersionBody {
            data: TaxRuleVersionData::new(&response.data),
        }),
    ))
}

#[utoipa::path(
    patch,
    path = "/tax-rules/{id}/versions/{version_id}",
    operation_id = "fiscal_tax_rule_version_update",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The rule's id"),
        ("version_id" = Uuid, Path, description = "The version's id"),
    ),
    request_body(
        content = UpdateTaxRuleVersionBody,
        description = "Only the fields that change, of a version no note has used. A dated version keeps a date of today or later and never becomes \"desde sempre\": `valid_from: null` on it answers 422 `invalid` on `valid_from`. Only the rule's first version, copied without a date, stays without one. Any other field answers 400"
    ),
    responses(
        (status = 200, description = "The version with the changes", body = TaxRuleVersionBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule or version in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A note used this version (`tax_rule_version_in_use`), another version has this date (`tax_rule_version_date_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), including `valid_from: null` on a dated version", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update_version(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath((id, version_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdateTaxRuleVersionBody>,
) -> Result<Json<TaxRuleVersionBody>, UseCaseError> {
    let response = usecases
        .update_tax_rule_version
        .handle(
            &actor,
            UpdateVersionRequest {
                rule_id: id,
                version_id,
                patch: VersionPatch {
                    valid_from: body.valid_from,
                    nature: body.nature,
                    cfop: body.cfop,
                    taxes: body.taxes,
                    additional_info: body.additional_info,
                },
            },
        )
        .await?;
    Ok(Json(TaxRuleVersionBody {
        data: TaxRuleVersionData::new(&response.data),
    }))
}

#[utoipa::path(
    delete,
    path = "/tax-rules/{id}/versions/{version_id}",
    operation_id = "fiscal_tax_rule_version_remove",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The rule's id"),
        ("version_id" = Uuid, Path, description = "The version's id"),
    ),
    responses(
        (status = 204, description = "The version was removed"),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule or version in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A note used this version (`tax_rule_version_in_use`), or it was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It is the rule's only version (`tax_rule_last_version`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove_version(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath((id, version_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, UseCaseError> {
    usecases
        .remove_tax_rule_version
        .handle(
            &actor,
            RemoveVersionRequest {
                rule_id: id,
                version_id,
            },
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get,
    path = "/tax-rules/{id}/history",
    operation_id = "fiscal_tax_rule_history",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The rule's id"), TaxRuleHistoryQuery),
    responses(
        (status = 200, description = "The rule's changes and its versions', newest first: the action, who made it (`actor_name`, `null` for an integration key or the system), whether through the assistant, and the rule or version before and after", body = TaxRuleHistoryBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `tax_rule:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such rule in the company, removed ones included (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`; at most 100 per page)", body = ErrorBody),
        (status = 502, description = "The audit could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn history(
    State(usecases): FiscalState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<TaxRuleHistoryQuery>,
) -> Result<Json<TaxRuleHistoryBody>, UseCaseError> {
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = usecases
        .tax_rule_history
        .handle(&actor, TaxRuleHistoryRequest { rule_id: id, page })
        .await?;
    Ok(Json(TaxRuleHistoryBody {
        meta: PageMeta::new(&page, response.data.total),
        data: response
            .data
            .items
            .into_iter()
            .map(|change| TaxRuleChangeData {
                action: change.action,
                actor_name: change.actor_name,
                by_assistant: change.by_assistant,
                before: change.before,
                after: change.after,
                at: change.at,
            })
            .collect(),
    }))
}
