use axum::Json;
use axum::extract::State;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, TitleSummaryData};
use crate::application::usecases::Labels;
use crate::application::usecases::withdrawal::cancel::{
    CancelWithdrawalRequest, CancelWithdrawalUseCase,
};
use crate::application::usecases::withdrawal::get::{GetWithdrawalRequest, GetWithdrawalUseCase};
use crate::application::usecases::withdrawal::list::{
    ListWithdrawalsRequest, ListWithdrawalsUseCase,
};
use crate::application::usecases::withdrawal::partner_contract_link::{
    LinkPartnerContractRequest, LinkPartnerContractUseCase, UnlinkPartnerContractRequest,
    UnlinkPartnerContractUseCase,
};
use crate::application::usecases::withdrawal::update::{
    UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
};
use crate::enterprise::entities::partner_contract::LABEL;
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;

/// Why a withdrawal was created without the fee: `shareholder`, a sócio's (ADR 0039)
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FeeExemptionData {
    Shareholder,
}

impl From<FeeExemption> for FeeExemptionData {
    fn from(exemption: FeeExemption) -> Self {
        match exemption {
            FeeExemption::Shareholder => Self::Shareholder,
        }
    }
}

impl From<FeeExemptionData> for FeeExemption {
    fn from(exemption: FeeExemptionData) -> Self {
        match exemption {
            FeeExemptionData::Shareholder => Self::Shareholder,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateWithdrawalBody {
    #[schema(example = 350)]
    fee_per_sack: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalChargeData {
    fee_per_sack: i64,
    value: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalPartnerContractData {
    id: Uuid,
    #[schema(example = "004/2026")]
    number: String,
    #[schema(example = "Contrato de sócio")]
    label: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalWaiverData {
    id: Uuid,
    #[schema(example = "005/2026")]
    number: String,
}

/// One service contract's share of the withdrawal's waiver (ADR 0034 D15.4), by `position`
#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalWaiverAllocationData {
    id: Uuid,
    service_contract_id: Uuid,
    /// The contract's number; `null` when the contract is no longer found
    #[schema(required = true, example = "005/2026")]
    number: Option<String>,
    /// Grams waived by this contract
    quantity: i64,
    position: i16,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkPartnerContractBody {
    partner_contract_id: Uuid,
    /// The link the client saw: the partner contract the withdrawal is on now, or `null` when it
    /// is not linked. A different stored link answers 409.
    #[schema(required = true)]
    #[serde(deserialize_with = "required_nullable")]
    current_partner_contract_id: Option<Uuid>,
}

/// With `deserialize_with`, serde refuses a missing field instead of reading it as `null`.
pub(super) fn required_nullable<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Uuid>, D::Error> {
    Option::<Uuid>::deserialize(deserializer)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UnlinkPartnerContractQuery {
    /// The link being removed; a different stored link answers 409.
    partner_contract_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalData {
    id: Uuid,
    movement_id: Uuid,
    #[schema(required = true)]
    ticket_id: Option<Uuid>,
    #[schema(required = true, example = "000123")]
    ticket_scale_code: Option<String>,
    producer_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    producer_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    #[schema(required = true)]
    harvest_id: Option<Uuid>,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    quantity: i64,
    withdrawn_on: NaiveDate,
    #[schema(example = "priced")]
    status: String,
    #[schema(required = true)]
    charge: Option<WithdrawalChargeData>,
    #[serde(flatten)]
    title: TitleSummaryData,
    /// The partner contract the load is linked to; `null` when it is not linked, and for a caller
    /// without `partner_contract:read`, `partner_contract:update` or `withdrawal:update`
    #[schema(required = true)]
    partner_contract: Option<WithdrawalPartnerContractData>,
    /// Whether the load can be linked: its producer is the seller of an open partner contract of
    /// its product and it was not reverted (from the finance tables only, so an old reversal may
    /// still show it: the link dialog answers `reversed`). `null` for a caller who cannot link
    /// (`partner_contract:update` or `withdrawal:update`), for an assistant connection, and where
    /// the answer does not carry it
    #[schema(required = true)]
    partner_contract_linkable: Option<bool>,
    /// The service contract whose withdrawal fee waiver priced this withdrawal at 0 (ADR 0034
    /// D13.6), a removed contract included; `null` when it was not waived, and for a caller
    /// without `service_contract:read`
    #[schema(required = true)]
    waived_by_service_contract: Option<WithdrawalWaiverData>,
    /// Grams waived by the client's service contracts (ADR 0034 D15.1); 0 when not waived
    waived_quantity: i64,
    /// Grams that pay the withdrawal fee: `quantity − uncovered_quantity − waived_quantity`
    charged_quantity: i64,
    /// Grams the producer did not have: grain he has to buy, which pays no fee. 0 when it was all
    /// his or was not recorded
    uncovered_quantity: i64,
    /// The service contracts that waived it, by `position` (FIFO with spill-over); `[]` when not
    /// waived, and `null` for a caller without `service_contract:read`
    #[schema(required = true)]
    waiver_allocations: Option<Vec<WithdrawalWaiverAllocationData>>,
    /// `shareholder` when it was created fee-free as a sócio's (ADR 0039); `null` otherwise. It
    /// never changes: with a `charge.fee_per_sack` above 0 the fee was set by hand afterwards
    #[schema(required = true)]
    fee_exemption: Option<FeeExemptionData>,
    created_at: DateTime<Utc>,
}

fn can_link(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_none()
        && ["partner_contract:update", "withdrawal:update"]
            .iter()
            .any(|permission| actor.has(permission))
}

fn sees_the_link(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_none()
        && [
            "partner_contract:read",
            "partner_contract:update",
            "withdrawal:update",
        ]
        .iter()
        .any(|permission| actor.has(permission))
}

impl WithdrawalData {
    fn new(withdrawal: &Withdrawal, labels: &Labels, actor: &Actor) -> Self {
        Self {
            id: withdrawal.id(),
            movement_id: withdrawal.movement_id(),
            ticket_id: withdrawal.ticket_id(),
            ticket_scale_code: withdrawal
                .ticket_id()
                .and_then(|id| labels.ticket(id))
                .map(str::to_string),
            producer_id: withdrawal.producer_id(),
            producer_name: labels.partner(withdrawal.producer_id()).map(str::to_string),
            product_id: withdrawal.product_id(),
            product_name: labels
                .product(withdrawal.product_id())
                .map(|product| product.name.clone()),
            harvest_id: withdrawal.harvest_id(),
            harvest_name: withdrawal
                .harvest_id()
                .and_then(|id| labels.harvest(id))
                .map(str::to_string),
            quantity: withdrawal.quantity(),
            withdrawn_on: withdrawal.withdrawn_on(),
            status: withdrawal.status().as_str().to_string(),
            charge: withdrawal.charge().map(|charge| WithdrawalChargeData {
                fee_per_sack: charge.fee_per_sack(),
                value: charge.value(),
            }),
            title: TitleSummaryData::from_labels(labels, withdrawal.id()),
            partner_contract: withdrawal
                .partner_contract_id()
                .filter(|_| sees_the_link(actor))
                .and_then(|id| {
                    labels
                        .partner_contract_number(id)
                        .map(|number| WithdrawalPartnerContractData {
                            id,
                            number: number.to_string(),
                            label: LABEL,
                        })
                }),
            partner_contract_linkable: Some(can_link(actor))
                .filter(|allowed| *allowed)
                .and_then(|_| {
                    labels.has_open_partner_contract(
                        withdrawal.producer_id(),
                        withdrawal.product_id(),
                    )
                })
                .map(|open| open && withdrawal.status() != CommercialStatus::Reverted),
            waived_by_service_contract: withdrawal
                .waived_by_service_contract_id()
                .filter(|_| actor.has("service_contract:read"))
                .and_then(|id| {
                    labels
                        .service_contract_number(id)
                        .map(|number| WithdrawalWaiverData {
                            id,
                            number: number.to_string(),
                        })
                }),
            waived_quantity: withdrawal.waived_quantity(),
            charged_quantity: withdrawal.charged_quantity(),
            uncovered_quantity: withdrawal.uncovered_quantity(),
            waiver_allocations: actor.has("service_contract:read").then(|| {
                let mut shares: Vec<WithdrawalWaiverAllocationData> = withdrawal
                    .waiver()
                    .active()
                    .iter()
                    .map(|share| WithdrawalWaiverAllocationData {
                        id: share.id(),
                        service_contract_id: share.target_id(),
                        number: labels
                            .service_contract_number(share.target_id())
                            .map(str::to_string),
                        quantity: share.quantity(),
                        position: share.position(),
                    })
                    .collect();
                shares.sort_by_key(|share| share.position);
                shares
            }),
            fee_exemption: withdrawal.fee_exemption().map(FeeExemptionData::from),
            created_at: withdrawal.created_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalBody {
    data: WithdrawalData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithdrawalListBody {
    data: Vec<WithdrawalData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct WithdrawalListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    producer_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "pending")]
    status: Option<String>,
    #[param(example = "2026-03-01")]
    from: Option<NaiveDate>,
    #[param(example = "2026-03-31")]
    to: Option<NaiveDate>,
    ticket_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    /// Only the loads linked to this partner contract; for the owner or `partner_contract:read`
    partner_contract_id: Option<Uuid>,
    /// Only the withdrawals created fee-free as a sócio's; any other value answers 400
    fee_exemption: Option<FeeExemptionData>,
    /// "Sócios com taxa": `true`: only the withdrawals neither canceled nor reverted, with a fee above 0, whose producer is a sócio in Settings now
    shareholder_with_fee: Option<bool>,
}

#[utoipa::path(
    get,
    path = "/withdrawals",
    operation_id = "finance_withdrawal_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(WithdrawalListQuery),
    responses(
        (status = 200, description = "The company's withdrawals (a producer taking his own grain out), latest first (`withdrawn_on`, `created_at`, then `id`); `from` and `to` are dates on `withdrawn_on`", body = WithdrawalListBody),
        (status = 400, description = "Malformed query, including a `fee_exemption` other than `shareholder` or a `shareholder_with_fee` other than `true`/`false` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read`, or `partner_contract_id` without `partner_contract:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, status, or period (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<WithdrawalListQuery>,
) -> Result<Json<WithdrawalListBody>, UseCaseError> {
    let response = ListWithdrawalsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListWithdrawalsRequest {
                page: query.page,
                per_page: query.per_page,
                producer_id: query.producer_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                status: query.status,
                from: query.from,
                to: query.to,
                ticket_id: query.ticket_id,
                movement_id: query.movement_id,
                partner_contract_id: query.partner_contract_id,
                fee_exemption: query.fee_exemption.map(FeeExemption::from),
                shareholder_with_fee: query.shareholder_with_fee.unwrap_or(false),
            },
        )
        .await?;
    Ok(Json(WithdrawalListBody {
        data: response
            .data
            .iter()
            .map(|withdrawal| WithdrawalData::new(withdrawal, &response.labels, &actor))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/withdrawals/{id}",
    operation_id = "finance_withdrawal_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    responses(
        (status = 200, description = "The withdrawal, with its fee and its receivable", body = WithdrawalBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response = GetWithdrawalUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetWithdrawalRequest { id })
        .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels, &actor),
    }))
}

#[utoipa::path(
    patch,
    path = "/withdrawals/{id}",
    operation_id = "finance_withdrawal_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    request_body(
        content = UpdateWithdrawalBody,
        description = "The drying and cleaning fee per saca; the withdrawal is valued and its receivable created, updated, or removed (at 0), only while it has no settlement"
    ),
    responses(
        (status = 200, description = "The withdrawal", body = WithdrawalBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It, or its receivable, changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its receivable has settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), it was canceled or undone (`withdrawal_undone`), or invalid data (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateWithdrawalBody>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response =
        UpdateWithdrawalUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UpdateWithdrawalRequest {
                    id,
                    fee_per_sack: body.fee_per_sack,
                },
            )
            .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels, &actor),
    }))
}

#[utoipa::path(
    post,
    path = "/withdrawals/{id}/cancel",
    operation_id = "finance_withdrawal_cancel",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    responses(
        (status = 200, description = "The withdrawal, canceled, with its receivable removed; the names are null", body = WithdrawalBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "It changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its receivable has settlements (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or it was already canceled or undone (`withdrawal_undone`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn cancel(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response = CancelWithdrawalUseCase::new(finance.repositories.clone())
        .handle(&actor, CancelWithdrawalRequest { id })
        .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &Labels::default(), &actor),
    }))
}

#[utoipa::path(
    put,
    path = "/withdrawals/{id}/partner-contract",
    operation_id = "finance_withdrawal_partner_contract_link",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id")),
    request_body(
        content = LinkPartnerContractBody,
        description = "The partner contract to link and the link the client saw (`current_partner_contract_id`, `null` when not linked)"
    ),
    responses(
        (status = 200, description = "The withdrawal, linked (or replaced). Asking for the link already in place changes nothing and audits nothing", body = WithdrawalBody),
        (status = 400, description = "Malformed request, a missing or unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update` and `withdrawal:update`, or not a member (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal or partner contract in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The stored link is not `current_partner_contract_id`, or the withdrawal or a contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Another seller (`partner_contract_seller_mismatch`), another product (`partner_contract_product_mismatch`), the contract being linked to or left is closed (`partner_contract_closed`), or the load was reversed (`withdrawal_reversed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn link_partner_contract(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<LinkPartnerContractBody>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response =
        LinkPartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                LinkPartnerContractRequest {
                    withdrawal_id: id,
                    partner_contract_id: body.partner_contract_id,
                    current_partner_contract_id: body.current_partner_contract_id,
                },
            )
            .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels, &actor),
    }))
}

#[utoipa::path(
    delete,
    path = "/withdrawals/{id}/partner-contract",
    operation_id = "finance_withdrawal_partner_contract_unlink",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The withdrawal's id"), UnlinkPartnerContractQuery),
    responses(
        (status = 200, description = "The withdrawal, unlinked. Unlinking a withdrawal that is not linked changes nothing and audits nothing", body = WithdrawalBody),
        (status = 400, description = "Malformed query or a missing `partner_contract_id` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner_contract:update` and `withdrawal:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such withdrawal in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The stored link is not `partner_contract_id`, or the withdrawal or the contract changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The contract is closed (`partner_contract_closed`): reopen it first", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn unlink_partner_contract(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(query): ApiQuery<UnlinkPartnerContractQuery>,
) -> Result<Json<WithdrawalBody>, UseCaseError> {
    let response =
        UnlinkPartnerContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                UnlinkPartnerContractRequest {
                    withdrawal_id: id,
                    partner_contract_id: query.partner_contract_id,
                },
            )
            .await?;
    Ok(Json(WithdrawalBody {
        data: WithdrawalData::new(&response.data, &response.labels, &actor),
    }))
}

#[cfg(test)]
mod waiver_tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::load_labels;
    use crate::application::usecases::service_contract::fixtures::registered;
    use crate::application::usecases::withdrawal::label_ids;
    use crate::enterprise::entities::withdrawal::WaiverBalance;

    async fn seen_by(kit: &Kit, actor: &Actor) -> Option<String> {
        let contract = registered(kit).await;
        let mut withdrawal = kit.withdrawal(300, "2026-11-10T15:00:00Z");
        withdrawal
            .waive(&[WaiverBalance {
                service_contract_id: contract.id(),
                remaining: i64::MAX,
            }])
            .unwrap();
        let labels = load_labels(
            &kit.repositories,
            &kit.ports,
            kit.company_id,
            label_ids(std::iter::once(&withdrawal)),
        )
        .await
        .unwrap();
        WithdrawalData::new(&withdrawal, &labels, actor)
            .waived_by_service_contract
            .map(|waiver| waiver.number)
    }

    #[tokio::test]
    async fn a_caller_with_service_contract_read_sees_the_waiving_contract_others_do_not() {
        let kit = Kit::new();

        assert!(
            seen_by(
                &kit,
                &kit.member(&["withdrawal:read", "service_contract:read"])
            )
            .await
            .is_some()
        );
        assert_eq!(seen_by(&kit, &kit.member(&["withdrawal:read"])).await, None);
    }

    #[tokio::test]
    async fn an_assistant_follows_only_the_members_service_contract_read() {
        let kit = Kit::new();
        let connection = Uuid::now_v7();

        assert!(
            seen_by(
                &kit,
                &kit.member(&["withdrawal:read", "service_contract:read"])
                    .with_assistant_connection(connection)
            )
            .await
            .is_some()
        );
        assert_eq!(
            seen_by(
                &kit,
                &kit.member(&["withdrawal:read"])
                    .with_assistant_connection(connection)
            )
            .await,
            None
        );
    }

    #[tokio::test]
    async fn a_removed_waiving_contract_is_still_named() {
        let kit = Kit::new();
        let contract = registered(&kit).await;
        let mut withdrawal = kit.withdrawal(300, "2026-11-10T15:00:00Z");
        withdrawal
            .waive(&[WaiverBalance {
                service_contract_id: contract.id(),
                remaining: i64::MAX,
            }])
            .unwrap();
        kit.store.seed(|state| state.service_contracts[0].remove());
        let labels = load_labels(
            &kit.repositories,
            &kit.ports,
            kit.company_id,
            label_ids(std::iter::once(&withdrawal)),
        )
        .await
        .unwrap();

        let waiver = WithdrawalData::new(&withdrawal, &labels, &kit.owner())
            .waived_by_service_contract
            .unwrap();

        assert_eq!(waiver.id, contract.id());
        assert_eq!(waiver.number, contract.number().as_str());
    }

    #[tokio::test]
    async fn the_waived_and_charged_quantities_and_the_allocations_spill_over_by_position() {
        let kit = Kit::new();
        let first = registered(&kit).await;
        let second = registered(&kit).await;
        let mut withdrawal = kit.withdrawal(300, "2026-11-10T15:00:00Z");
        withdrawal
            .waive(&[
                WaiverBalance {
                    service_contract_id: first.id(),
                    remaining: 6_000_000,
                },
                WaiverBalance {
                    service_contract_id: second.id(),
                    remaining: 3_000_000,
                },
            ])
            .unwrap();
        let labels = load_labels(
            &kit.repositories,
            &kit.ports,
            kit.company_id,
            label_ids(std::iter::once(&withdrawal)),
        )
        .await
        .unwrap();

        let seen = WithdrawalData::new(
            &withdrawal,
            &labels,
            &kit.member(&["withdrawal:read", "service_contract:read"]),
        );
        let hidden = WithdrawalData::new(&withdrawal, &labels, &kit.member(&["withdrawal:read"]));

        assert_eq!(seen.waived_quantity, 9_000_000);
        assert_eq!(seen.charged_quantity, 18_000_000 - 9_000_000);
        let shares = seen.waiver_allocations.unwrap();
        assert_eq!(
            shares
                .iter()
                .map(|share| (share.service_contract_id, share.quantity, share.position))
                .collect::<Vec<_>>(),
            [(first.id(), 6_000_000, 1), (second.id(), 3_000_000, 2)]
        );
        assert_eq!(shares[1].number.as_deref(), Some(second.number().as_str()));
        assert_eq!(hidden.waiver_allocations.map(|shares| shares.len()), None);
        assert_eq!(hidden.waived_quantity, 9_000_000);
        assert_eq!(hidden.uncovered_quantity, 0);
    }

    #[tokio::test]
    async fn the_grain_to_buy_is_answered_apart_from_the_charged_one() {
        let kit = Kit::new();
        let mut withdrawal = kit.withdrawal(500, "2026-11-10T15:00:00Z");
        withdrawal.cover(Some(24_000_000));
        withdrawal.charge_fee(200).unwrap();

        let answer = serde_json::to_value(WithdrawalData::new(
            &withdrawal,
            &Labels::default(),
            &kit.member(&["withdrawal:read"]),
        ))
        .unwrap();

        assert_eq!(answer["quantity"], 30_000_000);
        assert_eq!(answer["charged_quantity"], 24_000_000);
        assert_eq!(answer["uncovered_quantity"], 6_000_000);
        assert_eq!(answer["charge"]["value"], 80_000);
    }
}
