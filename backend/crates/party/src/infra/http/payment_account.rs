use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, Caller, CallerKind, PageMeta, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::PartyState;
use super::common::{PageQuery, present};
use crate::application::usecases::payment_account::get::GetPaymentAccountRequest;
use crate::application::usecases::payment_account::list::ListPaymentAccountsRequest;
use crate::application::usecases::payment_account::register::RegisterPaymentAccountRequest;
use crate::application::usecases::payment_account::remove::RemovePaymentAccountRequest;
use crate::application::usecases::payment_account::update::UpdatePaymentAccountRequest;
use crate::application::usecases::payment_account::{BankAccountInput, HolderInput, PixInput};
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;
use crate::enterprise::value_objects::payment_account::bank_account::BankAccountKind;
use crate::enterprise::value_objects::payment_account::method::PaymentMethod;
use crate::enterprise::value_objects::payment_account::pix_key::PixKeyType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartnerPaymentMethod {
    Pix,
    BankAccount,
    Boleto,
    Check,
    Cash,
}

impl From<PartnerPaymentMethod> for PaymentMethod {
    fn from(method: PartnerPaymentMethod) -> Self {
        match method {
            PartnerPaymentMethod::Pix => PaymentMethod::Pix,
            PartnerPaymentMethod::BankAccount => PaymentMethod::BankAccount,
            PartnerPaymentMethod::Boleto => PaymentMethod::Boleto,
            PartnerPaymentMethod::Check => PaymentMethod::Check,
            PartnerPaymentMethod::Cash => PaymentMethod::Cash,
        }
    }
}

impl From<PaymentMethod> for PartnerPaymentMethod {
    fn from(method: PaymentMethod) -> Self {
        match method {
            PaymentMethod::Pix => PartnerPaymentMethod::Pix,
            PaymentMethod::BankAccount => PartnerPaymentMethod::BankAccount,
            PaymentMethod::Boleto => PartnerPaymentMethod::Boleto,
            PaymentMethod::Check => PartnerPaymentMethod::Check,
            PaymentMethod::Cash => PartnerPaymentMethod::Cash,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartnerPixKeyType {
    Document,
    Phone,
    Email,
    Random,
}

impl From<PartnerPixKeyType> for PixKeyType {
    fn from(key_type: PartnerPixKeyType) -> Self {
        match key_type {
            PartnerPixKeyType::Document => PixKeyType::Document,
            PartnerPixKeyType::Phone => PixKeyType::Phone,
            PartnerPixKeyType::Email => PixKeyType::Email,
            PartnerPixKeyType::Random => PixKeyType::Random,
        }
    }
}

impl From<PixKeyType> for PartnerPixKeyType {
    fn from(key_type: PixKeyType) -> Self {
        match key_type {
            PixKeyType::Document => PartnerPixKeyType::Document,
            PixKeyType::Phone => PartnerPixKeyType::Phone,
            PixKeyType::Email => PartnerPixKeyType::Email,
            PixKeyType::Random => PartnerPixKeyType::Random,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartnerBankAccountKind {
    Checking,
    Savings,
}

impl From<PartnerBankAccountKind> for BankAccountKind {
    fn from(kind: PartnerBankAccountKind) -> Self {
        match kind {
            PartnerBankAccountKind::Checking => BankAccountKind::Checking,
            PartnerBankAccountKind::Savings => BankAccountKind::Savings,
        }
    }
}

impl From<BankAccountKind> for PartnerBankAccountKind {
    fn from(kind: BankAccountKind) -> Self {
        match kind {
            BankAccountKind::Checking => PartnerBankAccountKind::Checking,
            BankAccountKind::Savings => PartnerBankAccountKind::Savings,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerPixInput {
    key_type: Option<PartnerPixKeyType>,
    #[schema(example = "529.982.247-25")]
    key: Option<String>,
}

impl From<PartnerPixInput> for PixInput {
    fn from(input: PartnerPixInput) -> Self {
        Self {
            key_type: input.key_type.map(PixKeyType::from),
            key: input.key,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerBankAccountInput {
    #[schema(example = "001")]
    bank_code: Option<String>,
    #[schema(example = "1234-5")]
    branch: Option<String>,
    #[schema(example = "12345-6")]
    number: Option<String>,
    kind: Option<PartnerBankAccountKind>,
}

impl From<PartnerBankAccountInput> for BankAccountInput {
    fn from(input: PartnerBankAccountInput) -> Self {
        Self {
            bank_code: input.bank_code,
            branch: input.branch,
            number: input.number,
            kind: input.kind.map(BankAccountKind::from),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PaymentAccountHolderInput {
    #[schema(example = "Maria da Silva")]
    name: Option<String>,
    #[schema(example = "111.444.777-35")]
    document: Option<String>,
}

impl From<PaymentAccountHolderInput> for HolderInput {
    fn from(input: PaymentAccountHolderInput) -> Self {
        Self {
            name: input.name,
            document: input.document,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPaymentAccountBody {
    method: PartnerPaymentMethod,
    #[serde(default)]
    pix: Option<PartnerPixInput>,
    #[serde(default)]
    bank_account: Option<PartnerBankAccountInput>,
    #[serde(default)]
    holder: Option<PaymentAccountHolderInput>,
    #[serde(default)]
    #[schema(example = "o boleto chega por e-mail")]
    notes: Option<String>,
    #[serde(default)]
    primary: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePaymentAccountBody {
    method: Option<PartnerPaymentMethod>,
    pix: Option<PartnerPixInput>,
    bank_account: Option<PartnerBankAccountInput>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<PaymentAccountHolderInput>)]
    holder: Option<Option<PaymentAccountHolderInput>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    primary: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerPixData {
    key_type: PartnerPixKeyType,
    #[schema(example = "52998224725")]
    key: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerBankAccountData {
    #[schema(example = "001")]
    bank_code: String,
    #[schema(example = "1234-5")]
    branch: String,
    #[schema(example = "12345-6")]
    number: String,
    kind: PartnerBankAccountKind,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountHolderData {
    name: String,
    #[schema(example = "11144477735")]
    document: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountData {
    id: Uuid,
    partner_id: Uuid,
    method: PartnerPaymentMethod,
    #[schema(required = true)]
    pix: Option<PartnerPixData>,
    #[schema(required = true)]
    bank_account: Option<PartnerBankAccountData>,
    #[schema(required = true)]
    holder: Option<PaymentAccountHolderData>,
    #[schema(required = true)]
    notes: Option<String>,
    primary: bool,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&PartnerPaymentAccount> for PaymentAccountData {
    fn from(account: &PartnerPaymentAccount) -> Self {
        Self {
            id: account.id(),
            partner_id: account.partner_id(),
            method: account.method().into(),
            pix: account.details().pix_key().map(|key| PartnerPixData {
                key_type: key.key_type().into(),
                key: key.as_str().to_string(),
            }),
            bank_account: account
                .details()
                .bank_account()
                .map(|bank| PartnerBankAccountData {
                    bank_code: bank.bank_code().to_string(),
                    branch: bank.branch().to_string(),
                    number: bank.number().to_string(),
                    kind: bank.kind().into(),
                }),
            holder: account.holder().map(|holder| PaymentAccountHolderData {
                name: holder.name().to_string(),
                document: holder.document().as_str().to_string(),
            }),
            notes: account.notes().map(str::to_string),
            primary: account.is_primary(),
            created_at: account.created_at(),
            deleted_at: account.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountBody {
    data: PaymentAccountData,
}

impl From<&PartnerPaymentAccount> for PaymentAccountBody {
    fn from(account: &PartnerPaymentAccount) -> Self {
        Self {
            data: PaymentAccountData::from(account),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountListBody {
    data: Vec<PaymentAccountData>,
    meta: PageMeta,
}

#[utoipa::path(
    post,
    path = "/partners/{id}/payment-accounts",
    operation_id = "party_partner_payment_account_register",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    request_body(
        content = RegisterPaymentAccountBody,
        description = "The method's fields come in the object named after it (`pix` or `bank_account`), absent for `boleto`, `check`, and `cash`. The partner's first account is his primary; `primary: true` makes this one the primary instead"
    ),
    responses(
        (status = 201, description = "The account", body = PaymentAccountBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_payment_account:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, or he was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "The partner already has this PIX key, this bank account, or an account of this method (`payment_account_exists`), or his accounts were changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `method`, `pix_key_type`, `pix_key`, `bank_code`, `branch`, `number`, `account_kind`, `holder`, `notes`, or `primary`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RegisterPaymentAccountBody>,
) -> Result<(StatusCode, Json<PaymentAccountBody>), UseCaseError> {
    let response = usecases
        .register_payment_account
        .handle(
            &actor,
            RegisterPaymentAccountRequest {
                partner_id: id,
                method: body.method.into(),
                pix: body.pix.map(PixInput::from),
                bank_account: body.bank_account.map(BankAccountInput::from),
                holder: body.holder.map(HolderInput::from),
                notes: body.notes,
                primary: body.primary,
            },
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(PaymentAccountBody::from(&response.data)),
    ))
}

#[utoipa::path(
    get,
    path = "/partners/{id}/payment-accounts",
    operation_id = "party_partner_payment_account_list",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        PageQuery,
    ),
    responses(
        (status = 200, description = "The partner's accounts not removed, the primary first, then by creation", body = PaymentAccountListBody),
        (status = 400, description = "Malformed id or query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_payment_account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, or he was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<PageQuery>,
) -> Result<Json<PaymentAccountListBody>, UseCaseError> {
    let response = usecases
        .list_payment_accounts
        .handle(
            &actor,
            ListPaymentAccountsRequest {
                partner_id: id,
                page: query.page,
                per_page: query.per_page,
            },
        )
        .await?;

    Ok(Json(PaymentAccountListBody {
        data: response.data.iter().map(PaymentAccountData::from).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/partners/{id}/payment-accounts/{account_id}",
    operation_id = "party_partner_payment_account_get",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        ("account_id" = Uuid, Path, description = "The account's id"),
    ),
    responses(
        (status = 200, description = "The account", body = PaymentAccountBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_payment_account:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, he was removed, or no such account of his (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath((id, account_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<PaymentAccountBody>, UseCaseError> {
    let response = usecases
        .get_payment_account
        .handle(
            &actor,
            GetPaymentAccountRequest {
                partner_id: id,
                id: account_id,
            },
        )
        .await?;
    Ok(Json(PaymentAccountBody::from(&response.data)))
}

#[utoipa::path(
    patch,
    path = "/partners/{id}/payment-accounts/{account_id}",
    operation_id = "party_partner_payment_account_update",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        ("account_id" = Uuid, Path, description = "The account's id"),
    ),
    request_body(
        content = UpdatePaymentAccountBody,
        description = "Only the fields that change, and only the object of the account's own method; `method`, or another method's object, is `invalid` on `method`. `null` in `holder` or `notes` clears it; `primary: true` makes it the primary"
    ),
    responses(
        (status = 200, description = "The account with the changes", body = PaymentAccountBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_payment_account:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, he was removed, or no such account of his (`not_found`)", body = ErrorBody),
        (status = 409, description = "The partner already has this PIX key or this bank account (`payment_account_exists`), or his accounts were changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`: `method`, `pix_key_type`, `pix_key`, `bank_code`, `branch`, `number`, `account_kind`, `holder`, `notes`, or `primary`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath((id, account_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdatePaymentAccountBody>,
) -> Result<Json<PaymentAccountBody>, UseCaseError> {
    let response = usecases
        .update_payment_account
        .handle(
            &actor,
            UpdatePaymentAccountRequest {
                partner_id: id,
                id: account_id,
                method: body.method.map(PaymentMethod::from),
                pix: body.pix.map(PixInput::from),
                bank_account: body.bank_account.map(BankAccountInput::from),
                holder: body.holder.map(|holder| holder.map(HolderInput::from)),
                notes: body.notes,
                primary: body.primary,
            },
        )
        .await?;
    Ok(Json(PaymentAccountBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/partners/{id}/payment-accounts/{account_id}",
    operation_id = "party_partner_payment_account_remove",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
        ("account_id" = Uuid, Path, description = "The account's id"),
    ),
    responses(
        (status = 200, description = "The account, removed", body = PaymentAccountBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_payment_account:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company, he was removed, or no such account of his (`not_found`)", body = ErrorBody),
        (status = 409, description = "His accounts were changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "It is the primary and the partner has other accounts (`primary_payment_account`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath((id, account_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<PaymentAccountBody>, UseCaseError> {
    let response = usecases
        .remove_payment_account
        .handle(
            &actor,
            RemovePaymentAccountRequest {
                partner_id: id,
                id: account_id,
            },
        )
        .await?;
    Ok(Json(PaymentAccountBody::from(&response.data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(json: serde_json::Value) -> UpdatePaymentAccountBody {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn absent_holder_and_notes_keep_them_and_null_clears_them() {
        let kept = patch(serde_json::json!({ "primary": true }));
        let cleared = patch(serde_json::json!({ "holder": null, "notes": null }));

        assert!(kept.holder.is_none());
        assert!(kept.notes.is_none());
        assert!(matches!(cleared.holder, Some(None)));
        assert!(matches!(cleared.notes, Some(None)));
    }

    #[test]
    fn a_patch_reads_the_method_so_the_usecase_can_refuse_it() {
        let body = patch(serde_json::json!({ "method": "bank_account" }));

        assert_eq!(body.method, Some(PartnerPaymentMethod::BankAccount));
    }

    #[test]
    fn a_patch_with_an_unknown_field_is_malformed() {
        assert!(
            serde_json::from_value::<UpdatePaymentAccountBody>(serde_json::json!({ "kind": "x" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<UpdatePaymentAccountBody>(
                serde_json::json!({ "pix": { "type": "email" } })
            )
            .is_err()
        );
    }

    #[test]
    fn a_register_body_takes_the_methods_object_and_leaves_its_fields_optional() {
        let body: RegisterPaymentAccountBody = serde_json::from_value(serde_json::json!({
            "method": "bank_account",
            "bank_account": { "bank_code": "001", "branch": "1234" }
        }))
        .unwrap();

        let input = BankAccountInput::from(body.bank_account.unwrap());
        assert_eq!(input.bank_code.as_deref(), Some("001"));
        assert_eq!(input.number, None);
        assert_eq!(input.kind, None);
    }

    #[test]
    fn the_enums_are_written_in_snake_case() {
        assert_eq!(
            serde_json::to_value(PartnerPaymentMethod::BankAccount).unwrap(),
            "bank_account"
        );
        assert_eq!(
            serde_json::to_value(PartnerPixKeyType::Random).unwrap(),
            "random"
        );
        assert_eq!(
            serde_json::to_value(PartnerBankAccountKind::Savings).unwrap(),
            "savings"
        );
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountChangeData {
    account_id: Uuid,
    partner_id: Uuid,
    /// Null when the partner was purged
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
    /// Removed or purged
    partner_removed: bool,
    method: PartnerPaymentMethod,
    /// Registered by this author in the period; false when he only changed it
    added: bool,
    /// Null for an integration key and for who left the company
    #[schema(required = true)]
    changed_by_name: Option<String>,
    /// Changed by an integration key
    by_integration: bool,
    /// Changed by who is asking
    by_you: bool,
    changed_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountChangeListBody {
    /// Newest first
    data: Vec<PaymentAccountChangeData>,
    /// How many there are in the period, shown here or not
    #[schema(example = 23)]
    total: i64,
}

#[utoipa::path(
    get,
    path = "/payment-account-changes",
    operation_id = "party_payment_account_change_list",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The partners' payment accounts added or changed in the last 30 days, by anyone, one item for each account and author with the newest change, at most the 20 newest, and how many there are, without the key or the account. Not paged", body = PaymentAccountChangeListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner, signed in (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The audit could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn changes(
    State(usecases): PartyState,
    actor: Actor,
) -> Result<Json<PaymentAccountChangeListBody>, UseCaseError> {
    let response = usecases.list_payment_account_changes.handle(&actor).await?;
    Ok(Json(PaymentAccountChangeListBody {
        data: response
            .data
            .into_iter()
            .map(|named| PaymentAccountChangeData {
                account_id: named.change.account_id,
                partner_id: named.change.partner_id,
                partner_removed: named.partner.as_ref().is_none_or(|partner| partner.removed),
                partner_name: named.partner.map(|partner| partner.name),
                method: named.change.method.into(),
                added: named.change.added,
                changed_by_name: named.changed_by_name,
                by_integration: matches!(named.change.changed_by, CallerKind::Integration(_)),
                by_you: named.by_you,
                changed_at: named.change.changed_at,
            })
            .collect(),
        total: response.total,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountChangeCountData {
    company_id: Uuid,
    /// The `total` of `GET /payment-account-changes` in this company, never 0
    #[schema(example = 2)]
    total: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentAccountChangeCountBody {
    data: Vec<PaymentAccountChangeCountData>,
}

#[utoipa::path(
    get,
    path = "/payment-account-changes/companies",
    operation_id = "party_payment_account_change_count",
    tag = "party",
    security(("session" = [])),
    responses(
        (status = 200, description = "The companies the user owns that have payment accounts added or changed in the last 30 days, and how many in each. Takes no active company. Not paged", body = PaymentAccountChangeCountBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user, signed in (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The audit could not be read (`gateway_error`)", body = ErrorBody),
    )
)]
pub async fn count_changes(
    State(usecases): PartyState,
    caller: Caller,
) -> Result<Json<PaymentAccountChangeCountBody>, UseCaseError> {
    let response = usecases
        .count_payment_account_changes
        .handle(&caller)
        .await?;
    Ok(Json(PaymentAccountChangeCountBody {
        data: response
            .data
            .into_iter()
            .map(|company| PaymentAccountChangeCountData {
                company_id: company.company_id,
                total: company.total,
            })
            .collect(),
    }))
}
