use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, present};
use crate::application::usecases::input_purchase::INPUT_RECEIPT_ACTIVE;
use crate::application::usecases::settings::Shareholder;
use crate::application::usecases::settings::default_due::{
    DefaultDueRequest, DefaultDueUseCase, DefaultTerm,
};
use crate::application::usecases::settings::get::{GetSettingsRequest, GetSettingsUseCase};
use crate::application::usecases::settings::update::{
    UpdateSettingsRequest, UpdateSettingsUseCase,
};
use crate::enterprise::entities::settings::Settings;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateSettingsBody {
    #[schema(example = 1_000)]
    withdrawal_markup_per_sack: Option<i64>,
    #[schema(example = 350)]
    drying_cleaning_fee_per_sack: Option<i64>,
    shareholder_ids: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>, example = 2)]
    buyer_payment_business_days: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>, example = 3)]
    producer_payment_business_days: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>, example = 5)]
    shortfall_charge_term_business_days: Option<Option<i32>>,
    #[serde(default)]
    #[schema(example = true)]
    shareholder_withdrawals_fee_free: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ShareholderData {
    partner_id: Uuid,
    #[schema(required = true, example = "Magno Antonio Moreira Lemos")]
    partner_name: Option<String>,
}

impl From<&Shareholder> for ShareholderData {
    fn from(shareholder: &Shareholder) -> Self {
        Self {
            partner_id: shareholder.partner_id,
            partner_name: shareholder.partner_name.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsData {
    #[schema(example = 1_000)]
    withdrawal_markup_per_sack: i64,
    #[schema(required = true, example = 350)]
    drying_cleaning_fee_per_sack: Option<i64>,
    shareholders: Vec<ShareholderData>,
    #[schema(required = true, example = 2)]
    buyer_payment_business_days: Option<i32>,
    #[schema(required = true, example = 3)]
    producer_payment_business_days: Option<i32>,
    #[schema(required = true, example = 5)]
    shortfall_charge_term_business_days: Option<i32>,
    #[schema(example = false)]
    shareholder_withdrawals_fee_free: bool,
    /// An input purchase may be registered before its goods come (`awaits_delivery`)
    #[schema(required = false, example = false)]
    input_receipts_active: bool,
}

impl SettingsData {
    fn new(settings: &Settings, shareholders: &[Shareholder]) -> Self {
        Self {
            withdrawal_markup_per_sack: settings.withdrawal_markup_per_sack(),
            drying_cleaning_fee_per_sack: settings.drying_cleaning_fee_per_sack(),
            shareholders: shareholders.iter().map(ShareholderData::from).collect(),
            buyer_payment_business_days: settings.buyer_payment_business_days(),
            producer_payment_business_days: settings.producer_payment_business_days(),
            shortfall_charge_term_business_days: settings.shortfall_charge_term_business_days(),
            shareholder_withdrawals_fee_free: settings.shareholder_withdrawals_fee_free(),
            input_receipts_active: INPUT_RECEIPT_ACTIVE,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsBody {
    data: SettingsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsUpdateMeta {
    /// The withdrawals this change left with no fee because their month is closed: after the
    /// reopen, `PATCH /withdrawals/{id}` prices each one
    #[schema(example = 0)]
    withdrawals_in_closed_months: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsUpdateBody {
    data: SettingsData,
    meta: SettingsUpdateMeta,
}

#[utoipa::path(
    get,
    path = "/finance/settings",
    operation_id = "finance_settings_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    responses(
        (status = 200, description = "The company's finance settings, or the defaults while nothing was set (a markup of R$ 10,00, no drying and cleaning fee, no sócios, no payment terms, no shortfall charge term, and `shareholder_withdrawals_fee_free` off); the sócios ordered by name, `partner_name` `null` when `party` no longer finds him; `partner_name` comes only for the owner or a caller with `partner:read` or `receiving_capacity:read`, otherwise every sócio has `partner_name` `null` and they are ordered by id", body = SettingsBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<SettingsBody>, UseCaseError> {
    let response = GetSettingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetSettingsRequest)
        .await?;
    Ok(Json(SettingsBody {
        data: SettingsData::new(&response.data, &response.shareholders),
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DefaultDueQuery {
    /// The day the term counts from: the operation's or, for a price agreed later, the day of the price
    #[param(example = "2026-03-10")]
    on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DefaultTermData {
    #[schema(example = 5)]
    business_days: i32,
    #[schema(example = "2026-03-17")]
    due_on: NaiveDate,
}

impl From<DefaultTerm> for DefaultTermData {
    fn from(term: DefaultTerm) -> Self {
        Self {
            business_days: term.business_days,
            due_on: term.due_on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DefaultDueData {
    /// `null`: no term for buyers, the receivable is due on the day of the sale
    #[schema(required = true)]
    sale: Option<DefaultTermData>,
    /// `null`: no term for producers, the payable is due on the day of the purchase
    #[schema(required = true)]
    purchase: Option<DefaultTermData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DefaultDueBody {
    data: DefaultDueData,
}

#[utoipa::path(
    get,
    path = "/finance/default-due",
    operation_id = "finance_default_due_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(DefaultDueQuery),
    responses(
        (status = 200, description = "When the bill of a sale or a purchase of that day without a contract is due, by the settings' `buyer_payment_business_days` and `producer_payment_business_days`; the date a write without `due_on` gets", body = DefaultDueBody),
        (status = 400, description = "No `on`, or not a date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not a member of the company (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn default_due(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<DefaultDueQuery>,
) -> Result<Json<DefaultDueBody>, UseCaseError> {
    let due = DefaultDueUseCase::new(finance.repositories.clone())
        .handle(&actor, DefaultDueRequest { on: query.on })
        .await?
        .data;
    Ok(Json(DefaultDueBody {
        data: DefaultDueData {
            sale: due.sale.map(DefaultTermData::from),
            purchase: due.purchase.map(DefaultTermData::from),
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/finance/settings",
    operation_id = "finance_settings_update",
    tag = "finance",
    security(("session" = [])),
    request_body(
        content = UpdateSettingsBody,
        description = "Only the values that change; setting the drying and cleaning fee values the withdrawals waiting for one, but the ones of a closed month, and creates their receivables; `shareholder_ids` is sent whole (`[]` empties it); `null` clears a payment term or the shortfall charge term (`shortfall_charge_term_business_days`, \"Prazo da cobrança de isenção\", business days added to the approval date to propose a waiver shortfall charge's due date; it moves no approved charge); `shareholder_withdrawals_fee_free` (\"Retiradas de sócios sem taxa\") is kept only for older clients and decides nothing: a sócio's new withdrawal never has a fee by default; `null` or absent leaves it unchanged"
    ),
    responses(
        (status = 200, description = "The settings with the changes, and in `meta` how many withdrawals stayed with no fee because their month is closed", body = SettingsUpdateBody),
        (status = 400, description = "Malformed request, an unknown field, or a `shareholder_withdrawals_fee_free` that isn't a boolean (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only the owner (`forbidden`)", body = ErrorBody),
        (status = 404, description = "A sócio that isn't a partner of the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "A waiting withdrawal changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A negative value, or a payment term or the shortfall charge term below 0 or above 365 (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiJson(body): ApiJson<UpdateSettingsBody>,
) -> Result<Json<SettingsUpdateBody>, UseCaseError> {
    let response = UpdateSettingsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            UpdateSettingsRequest {
                withdrawal_markup_per_sack: body.withdrawal_markup_per_sack,
                drying_cleaning_fee_per_sack: body.drying_cleaning_fee_per_sack,
                shareholder_ids: body.shareholder_ids,
                buyer_payment_business_days: body.buyer_payment_business_days,
                producer_payment_business_days: body.producer_payment_business_days,
                shortfall_charge_term_business_days: body.shortfall_charge_term_business_days,
                shareholder_withdrawals_fee_free: body.shareholder_withdrawals_fee_free,
            },
        )
        .await?;
    Ok(Json(SettingsUpdateBody {
        data: SettingsData::new(&response.data, &response.shareholders),
        meta: SettingsUpdateMeta {
            withdrawals_in_closed_months: response.withdrawals_in_closed_months,
        },
    }))
}
