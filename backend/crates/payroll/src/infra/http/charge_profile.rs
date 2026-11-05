use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use crate::application::usecases::charge_profile::ChargeRatesInput;
use crate::application::usecases::charge_profile::confirm::ConfirmChargeProfileRequest;
use crate::application::usecases::charge_profile::create::CreateChargeProfileRequest;
use crate::application::usecases::charge_profile::list::{
    ChargeProfileView, ListChargeProfilesRequest,
};
use crate::application::usecases::charge_profile::supersede::SupersedeChargeProfileRequest;
use crate::enterprise::entities::charge_profile::ChargeProfile;

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ThirdPartyData {
    #[schema(example = "salario_educacao")]
    entity: String,
    #[schema(example = 250)]
    rate: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChargeRatesBody {
    #[schema(example = "rural_individual")]
    employer_type: String,
    #[schema(example = "rural_individual")]
    tax_regime: String,
    #[schema(example = "604")]
    fpas: String,
    #[schema(example = 0)]
    employer_inss_rate: i32,
    #[schema(example = 0)]
    rat_rate: i32,
    #[schema(example = 10000)]
    fap_factor: i32,
    #[schema(example = 800)]
    fgts_rate: i32,
    #[schema(example = "truncate")]
    fgts_rounding: String,
    #[schema(example = "funrural")]
    inss_substitution: Option<String>,
    third_parties: Vec<ThirdPartyData>,
    notes: Option<String>,
}

impl ChargeRatesBody {
    fn input(self) -> ChargeRatesInput {
        ChargeRatesInput {
            employer_type: self.employer_type,
            tax_regime: self.tax_regime,
            fpas: self.fpas,
            employer_inss_rate: self.employer_inss_rate,
            rat_rate: self.rat_rate,
            fap_factor: self.fap_factor,
            fgts_rate: self.fgts_rate,
            fgts_rounding: self.fgts_rounding,
            inss_substitution: self.inss_substitution,
            third_parties: self
                .third_parties
                .into_iter()
                .map(|third| (third.entity, third.rate))
                .collect(),
            notes: self.notes,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateChargeProfileBody {
    #[schema(example = "2026-11-01")]
    valid_from: NaiveDate,
    #[serde(flatten)]
    rates: ChargeRatesBody,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargeProfileData {
    id: Uuid,
    valid_from: NaiveDate,
    #[schema(required = true)]
    valid_to: Option<NaiveDate>,
    employer_type: String,
    tax_regime: String,
    fpas: String,
    employer_inss_rate: i32,
    rat_rate: i32,
    fap_factor: i32,
    #[schema(example = 0)]
    rat_adjusted: i64,
    fgts_rate: i32,
    fgts_rounding: String,
    #[schema(required = true)]
    inss_substitution: Option<String>,
    third_parties: Vec<ThirdPartyData>,
    #[schema(example = 270)]
    third_parties_total: i32,
    #[schema(required = true)]
    notes: Option<String>,
    confirmed: bool,
    #[schema(required = true)]
    confirmed_at: Option<DateTime<Utc>>,
    superseded: bool,
    created_at: DateTime<Utc>,
}

impl ChargeProfileData {
    pub fn new(profile: &ChargeProfile, valid_to: Option<NaiveDate>) -> Self {
        let rates = profile.rates();
        Self {
            id: profile.id(),
            valid_from: profile.valid_from().first_day(),
            valid_to,
            employer_type: rates.employer_type.as_str().to_string(),
            tax_regime: rates.tax_regime.as_str().to_string(),
            fpas: rates.fpas.clone(),
            employer_inss_rate: rates.employer_inss_rate.value(),
            rat_rate: rates.rat_rate.value(),
            fap_factor: rates.fap_factor.value(),
            rat_adjusted: profile.rat_adjusted_ten_thousandths(),
            fgts_rate: rates.fgts_rate.value(),
            fgts_rounding: rates.fgts_rounding.as_str().to_string(),
            inss_substitution: rates
                .inss_substitution
                .map(|value| value.as_str().to_string()),
            third_parties: rates
                .third_parties
                .iter()
                .map(|third| ThirdPartyData {
                    entity: third.entity.as_str().to_string(),
                    rate: third.rate.value(),
                })
                .collect(),
            third_parties_total: rates.third_parties_total(),
            notes: rates.notes.clone(),
            confirmed: !profile.pending_confirmation(),
            confirmed_at: profile.confirmed().map(|stamp| stamp.at),
            superseded: !profile.is_live(),
            created_at: profile.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargeProfileBody {
    data: ChargeProfileData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargeProfileListBody {
    data: Vec<ChargeProfileData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ChargeProfileQuery {
    #[param(example = "2026-10-01")]
    competence: Option<NaiveDate>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct IdPath {
    id: Uuid,
}

fn body(profile: &ChargeProfile) -> Json<ChargeProfileBody> {
    Json(ChargeProfileBody {
        data: ChargeProfileData::new(profile, None),
    })
}

#[utoipa::path(
    get,
    path = "/payroll/charge-profiles",
    operation_id = "payroll_charge_profile_list",
    tag = "payroll",
    security(("session" = [])),
    params(ChargeProfileQuery),
    responses(
        (status = 200, description = "Every version with its derived `valid_to`, or with `competence` only the one in effect", body = ChargeProfileListBody),
        (status = 400, description = "Malformed query (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `payroll_summary:read` and `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A `competence` that is not the first of a month (`invalid`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ChargeProfileQuery>,
) -> Result<Json<ChargeProfileListBody>, UseCaseError> {
    let response = usecases
        .list_charge_profiles
        .handle(
            &actor,
            ListChargeProfilesRequest {
                competence: query.competence,
            },
        )
        .await?;
    Ok(Json(ChargeProfileListBody {
        data: response
            .data
            .iter()
            .map(|view: &ChargeProfileView| ChargeProfileData::new(&view.profile, view.valid_to))
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/payroll/charge-profiles",
    operation_id = "payroll_charge_profile_create",
    tag = "payroll",
    security(("session" = [])),
    request_body = CreateChargeProfileBody,
    responses(
        (status = 201, description = "A new vigência, pending confirmation with the accountant", body = ChargeProfileBody),
        (status = 403, description = "Missing `payroll:create` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid rates or a `valid_from` not after the latest vigência (`invalid`)", body = ErrorBody),
    )
)]
pub async fn create(
    State(usecases): PayrollState,
    actor: Actor,
    ApiJson(body): ApiJson<CreateChargeProfileBody>,
) -> Result<(StatusCode, Json<ChargeProfileBody>), UseCaseError> {
    let response = usecases
        .create_charge_profile
        .handle(
            &actor,
            CreateChargeProfileRequest {
                valid_from: body.valid_from,
                rates: body.rates.input(),
            },
        )
        .await?;
    Ok((StatusCode::CREATED, self::body(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/payroll/charge-profiles/{id}",
    operation_id = "payroll_charge_profile_supersede",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    request_body = ChargeRatesBody,
    responses(
        (status = 200, description = "The replacement row of the same vigência; the old one stays as history", body = ChargeProfileBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile version in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Confirmed (`profile_confirmed`), superseded (`profile_superseded`) or invalid rates (`invalid`)", body = ErrorBody),
    )
)]
pub async fn supersede(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
    ApiJson(body): ApiJson<ChargeRatesBody>,
) -> Result<Json<ChargeProfileBody>, UseCaseError> {
    let response = usecases
        .supersede_charge_profile
        .handle(
            &actor,
            SupersedeChargeProfileRequest {
                id: path.id,
                rates: body.input(),
            },
        )
        .await?;
    Ok(self::body(&response.data))
}

#[utoipa::path(
    post,
    path = "/payroll/charge-profiles/{id}/confirm",
    operation_id = "payroll_charge_profile_confirm",
    tag = "payroll",
    security(("session" = [])),
    params(IdPath),
    responses(
        (status = 200, description = "Confirmed with the accountant", body = ChargeProfileBody),
        (status = 403, description = "Missing `payroll:update` or `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such profile version in the company (`not_found`)", body = ErrorBody),
        (status = 422, description = "Already confirmed (`profile_confirmed`) or superseded (`profile_superseded`)", body = ErrorBody),
    )
)]
pub async fn confirm(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<IdPath>,
) -> Result<Json<ChargeProfileBody>, UseCaseError> {
    let response = usecases
        .confirm_charge_profile
        .handle(&actor, ConfirmChargeProfileRequest { id: path.id })
        .await?;
    Ok(body(&response.data))
}
