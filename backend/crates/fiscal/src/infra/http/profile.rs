use axum::Json;
use axum::extract::State;
use axum::extract::multipart::{Field, Multipart, MultipartRejection};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::value_objects::{Address, AddressFields, Document};
use shared_kernel::{Actor, UseCaseError};
use utoipa::ToSchema;
use zeroize::Zeroizing;

use super::{FiscalState, bad_request, double_option};
use crate::application::repositories::traits::fiscal_profile_repository::CounterLocks;
use crate::application::usecases::profile::get::GetProfileRequest;
use crate::application::usecases::profile::set_certificate::{
    MAX_PFX_BYTES, SetCertificateRequest,
};
use crate::application::usecases::profile::set_environment::SetEnvironmentRequest;
use crate::application::usecases::profile::update::UpdateProfileRequest;
use crate::enterprise::entities::fiscal_profile::FiscalProfile;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddressBody {
    #[schema(example = "Rodovia PR 317")]
    street: String,
    #[schema(example = "km 12")]
    number: String,
    complement: Option<String>,
    #[schema(example = "Zona Rural")]
    district: String,
    #[schema(example = "Toledo")]
    city: String,
    #[schema(example = "4127700")]
    city_code: String,
    #[schema(example = "PR")]
    state: String,
    #[schema(example = "85900000")]
    zip: String,
}

impl From<AddressBody> for AddressFields {
    fn from(body: AddressBody) -> Self {
        AddressFields {
            street: body.street,
            number: body.number,
            complement: body.complement,
            district: body.district,
            city: body.city,
            city_code: body.city_code,
            state: body.state,
            zip: body.zip,
        }
    }
}

impl From<&Address> for AddressBody {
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

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProfileBody {
    #[schema(example = "Cerealista Boa Safra Ltda")]
    legal_name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(nullable = true)]
    trade_name: Option<Option<String>>,
    #[schema(example = "9012345678")]
    state_registration: Option<String>,
    #[schema(example = "normal")]
    tax_regime: Option<String>,
    address: Option<AddressBody>,
    #[schema(example = 1, minimum = 0, maximum = 889)]
    series: Option<i32>,
    #[schema(example = 1234, minimum = 0, maximum = 999_999_998)]
    last_homologation_number: Option<i64>,
    #[schema(example = 1234, minimum = 0, maximum = 999_999_998)]
    last_production_number: Option<i64>,
    #[schema(example = "15")]
    payment_means: Option<String>,
}

#[derive(Debug, ToSchema)]
#[allow(dead_code)]
pub struct CertificateForm {
    #[schema(value_type = String, format = Binary)]
    file: Vec<u8>,
    #[schema(format = Password)]
    password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetEnvironmentBody {
    #[schema(example = "production")]
    environment: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CertificateData {
    #[schema(example = "CEREALISTA BOA SAFRA LTDA")]
    owner: String,
    expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProfileData {
    company_id: uuid::Uuid,
    #[schema(example = "11222333000181")]
    document: String,
    #[schema(example = "cnpj")]
    document_kind: String,
    legal_name: String,
    #[schema(required = true)]
    trade_name: Option<String>,
    state_registration: String,
    #[schema(example = "normal")]
    tax_regime: String,
    address: AddressBody,
    #[schema(example = "homologation")]
    environment: String,
    #[schema(required = true, example = 1)]
    series: Option<i32>,
    #[schema(required = true, example = 1235)]
    next_number: Option<i64>,
    #[schema(required = true, example = 1235)]
    next_production_number: Option<i64>,
    #[schema(required = true, example = "15")]
    payment_means: Option<String>,
    next_number_locked: bool,
    next_production_number_locked: bool,
    #[schema(required = true)]
    certificate: Option<CertificateData>,
    updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProfileBody {
    data: ProfileData,
}

fn body(profile: &FiscalProfile, document: &Document, locks: CounterLocks) -> ProfileBody {
    ProfileBody {
        data: ProfileData {
            company_id: profile.company_id(),
            document: document.as_str().to_string(),
            document_kind: match document.kind() {
                shared_kernel::value_objects::DocumentKind::Cnpj => "cnpj",
                shared_kernel::value_objects::DocumentKind::Cpf => "cpf",
            }
            .to_string(),
            legal_name: profile.legal_name().to_string(),
            trade_name: profile.trade_name().map(str::to_string),
            state_registration: profile.state_registration().to_string(),
            tax_regime: profile.tax_regime().as_str().to_string(),
            address: AddressBody::from(profile.address()),
            environment: profile.environment().as_str().to_string(),
            series: profile.series(),
            next_number: profile.next_number(),
            next_production_number: profile.next_production_number(),
            payment_means: profile
                .payment_means()
                .map(|means| means.as_str().to_string()),
            next_number_locked: locks.homologation,
            next_production_number_locked: locks.production,
            certificate: profile.certificate().map(|certificate| CertificateData {
                owner: certificate.owner().to_string(),
                expires_at: certificate.expires_at(),
            }),
            updated_at: profile.updated_at(),
        },
    }
}

#[utoipa::path(
    get,
    path = "/fiscal-profile",
    operation_id = "fiscal_profile_get",
    tag = "fiscal",
    security(("session" = [])),
    responses(
        (status = 200, description = "The company as issuer of notes, with its document (CNPJ or CPF) from party and only the owner and expiry of its A1 certificate; `next_number_locked` / `next_production_number_locked` say whether that environment's counter is controlled by the system (a note of that environment was issued)", body = ProfileBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `fiscal_profile:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The profile was not set up yet (`not_found`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): FiscalState,
    actor: Actor,
) -> Result<Json<ProfileBody>, UseCaseError> {
    let response = usecases
        .get_profile
        .handle(&actor, GetProfileRequest)
        .await?;
    Ok(Json(body(
        &response.data,
        &response.document,
        response.locks,
    )))
}

#[utoipa::path(
    patch,
    path = "/fiscal-profile",
    operation_id = "fiscal_profile_update",
    tag = "fiscal",
    security(("session" = [])),
    request_body(
        content = UpdateProfileBody,
        description = "Only the fields that change; the first save creates the profile (in homologation) and needs every field but `trade_name`, `series`, `last_homologation_number`, `last_production_number`, and `payment_means`, which start empty. `payment_means` is the NF-e code of the installments' payment means: 01 dinheiro, 02 cheque, 15 boleto, 16 depósito, 17 PIX dinâmico, 18 transferência, 20 PIX estático, or 90 sem pagamento. `series` is 0 to 889. Each last number is the number of the last note issued in this series in that environment (0 to 999,999,998; 0 when none was issued); the profile stores it plus 1 as that environment's `next_number` / `next_production_number`. A `series` different from the stored one empties both counters, locked or not, and a last number sent with it sets its environment's counter. `trade_name: null` clears it. The environment and the certificate have their own routes, and any other field answers 400"
    ),
    responses(
        (status = 200, description = "The profile with the changes", body = ProfileBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner changes it (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company was not found in party (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `series` outside 0 to 889, `payment_means` outside its codes, a last number outside 0 to 999,999,998, below a note of that environment and series, or right before a voided number), or an environment's counter changed, without a series change, after that environment's first issued note on the current series (`next_number_locked`), or the address's state changed while a voiding waits for SEFAZ's answer (`voiding_pending`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body_in): ApiJson<UpdateProfileBody>,
) -> Result<Json<ProfileBody>, UseCaseError> {
    let response = usecases
        .update_profile
        .handle(
            &actor,
            UpdateProfileRequest {
                legal_name: body_in.legal_name,
                trade_name: body_in.trade_name,
                state_registration: body_in.state_registration,
                tax_regime: body_in.tax_regime,
                address: body_in.address.map(AddressFields::from),
                series: body_in.series,
                last_homologation_number: body_in.last_homologation_number,
                last_production_number: body_in.last_production_number,
                payment_means: body_in.payment_means,
            },
        )
        .await?;
    Ok(Json(body(
        &response.data,
        &response.document,
        response.locks,
    )))
}

#[allow(clippy::result_large_err)]
async fn capped(mut field: Field<'_>, limit: usize) -> Result<Zeroizing<Vec<u8>>, Response> {
    let mut bytes = Zeroizing::new(Vec::with_capacity(limit + 1));
    while let Some(chunk) = field.chunk().await.map_err(|_| bad_request())? {
        let room = limit + 1 - bytes.len();
        bytes.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if bytes.len() > limit {
            break;
        }
    }
    Ok(bytes)
}

#[allow(clippy::result_large_err)]
async fn certificate_form(mut multipart: Multipart) -> Result<SetCertificateRequest, Response> {
    let mut file = Zeroizing::new(Vec::new());
    let mut password = Zeroizing::new(String::new());
    while let Some(field) = multipart.next_field().await.map_err(|_| bad_request())? {
        match field.name() {
            Some("file") => {
                file = capped(field, MAX_PFX_BYTES).await?;
                if file.len() > MAX_PFX_BYTES {
                    break;
                }
            }
            Some("password") => {
                password = Zeroizing::new(field.text().await.map_err(|_| bad_request())?);
            }
            _ => return Err(bad_request()),
        }
    }
    Ok(SetCertificateRequest {
        file: std::mem::take(&mut *file),
        password: std::mem::take(&mut *password),
    })
}

#[utoipa::path(
    post,
    path = "/fiscal-profile/certificate",
    operation_id = "fiscal_profile_set_certificate",
    tag = "fiscal",
    security(("session" = [])),
    request_body(
        content = CertificateForm,
        content_type = "multipart/form-data",
        description = "The A1 certificate: `file` (the .pfx, up to 64 KB) and its `password`. Both are kept encrypted and never returned, logged, or audited"
    ),
    responses(
        (status = 200, description = "The profile with the new certificate's owner and expiry; its expiry warnings start over", body = ProfileBody),
        (status = 400, description = "Not a multipart form, an unknown part, a body over 128 KB (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner sends it (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The profile was not set up yet (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The file is missing or too big, the password is missing or over 256 characters, the file does not open with the password, is expired, or is not of the company's CNPJ root or CPF; asks for more key derivation than allowed (an iteration count over 1,000,000, counts over 3,000,000 in all, or a MAC digest of the wrong length or algorithm), or has a structure that can't be read; took too long to open; or the system was busy and the upload never got its turn to open, which doesn't blame the file (`invalid`, with `field` `file` or `password`)", body = ErrorBody),
        (status = 429, description = "More than 5 certificates sent by this user in 10 minutes (`too_many_requests`)", body = ErrorBody),
        (status = 502, description = "party could not be read, or the certificate key failed (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_certificate(
    State(usecases): FiscalState,
    actor: Actor,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    if let Err(error) = actor.require_owner() {
        return error.into_response();
    }
    let Ok(multipart) = multipart else {
        return bad_request();
    };
    let request = match certificate_form(multipart).await {
        Ok(request) => request,
        Err(response) => return response,
    };
    match usecases.set_certificate.handle(&actor, request).await {
        Ok(response) => {
            Json(body(&response.data, &response.document, response.locks)).into_response()
        }
        Err(error) => error.into_response(),
    }
}

#[utoipa::path(
    post,
    path = "/fiscal-profile/environment",
    operation_id = "fiscal_profile_set_environment",
    tag = "fiscal",
    security(("session" = [])),
    request_body = SetEnvironmentBody,
    responses(
        (status = 200, description = "The profile in the environment asked", body = ProfileBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner changes it (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The profile was not set up yet (`not_found`)", body = ErrorBody),
        (status = 409, description = "Changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "An unknown environment (`invalid`); a move to production while issuing there is closed (`production_issuing_closed`); or, for a profile already in production that asks for it again, no valid certificate (`fiscal_profile_incomplete`), checked first, or no production counter (`production_number_missing`)", body = ErrorBody),
        (status = 502, description = "party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn set_environment(
    State(usecases): FiscalState,
    actor: Actor,
    ApiJson(body_in): ApiJson<SetEnvironmentBody>,
) -> Result<Json<ProfileBody>, UseCaseError> {
    let response = usecases
        .set_environment
        .handle(
            &actor,
            SetEnvironmentRequest {
                environment: body_in.environment,
            },
        )
        .await?;
    Ok(Json(body(
        &response.data,
        &response.document,
        response.locks,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_body_refuses_the_environment_and_tells_a_null_from_an_absent_trade_name() {
        assert!(
            serde_json::from_value::<UpdateProfileBody>(
                serde_json::json!({ "environment": "production" })
            )
            .is_err()
        );
        let cleared: UpdateProfileBody =
            serde_json::from_value(serde_json::json!({ "trade_name": null })).unwrap();
        let absent: UpdateProfileBody = serde_json::from_value(serde_json::json!({})).unwrap();

        assert_eq!(cleared.trade_name, Some(None));
        assert_eq!(absent.trade_name, None);
    }
}
