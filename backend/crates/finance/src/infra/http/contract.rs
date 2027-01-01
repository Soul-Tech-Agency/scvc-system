use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::{FinanceState, RateBody, RateData, offset_only, present};
use super::contract_advance::ContractAdvancesData;
use super::contract_attachment::{AttachmentMemberData, ContractAttachmentData};
use super::quality_standard::{QualityItemBody, QualityItemData, item_inputs};
use crate::application::repositories::traits::contract_repository::{
    ContractAdvanceLine, RemovalNote,
};
use crate::application::usecases::Labels;
use crate::application::usecases::brokerage::{
    AppliesTo, BrokerageInput, BrokeragePatch, Leftover,
};
use crate::application::usecases::contract::close::{
    CloseContractRequest, CloseContractUseCase, ShortfallChargeInput,
};
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
use crate::application::usecases::contract::list::{ListContractsRequest, ListContractsUseCase};
use crate::application::usecases::contract::next_number::{
    NextContractNumberRequest, NextContractNumberUseCase,
};
use crate::application::usecases::contract::notices::{ContractNotice, ContractNoticesUseCase};
use crate::application::usecases::contract::register::{
    RegisterContractRequest, RegisterContractUseCase,
};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::contract::reopen::{
    ReopenContractRequest, ReopenContractUseCase,
};
use crate::application::usecases::contract::restore::{
    RestoreContractRequest, RestoreContractUseCase,
};
use crate::application::usecases::contract::tolerate::{
    SetTolerancePercentRequest, SetTolerancePercentUseCase, TolerateContractRequest,
    TolerateContractUseCase,
};
use crate::application::usecases::contract::update::{
    UpdateContractRequest, UpdateContractUseCase,
};
use crate::enterprise::value_objects::contract_kind::ContractKind;

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractToleranceData {
    at: DateTime<Utc>,
    by: AttachmentMemberData,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractToleranceBody {
    tolerated: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractTolerancePercentBody {
    #[schema(example = "0.50")]
    percent: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractReopenBody {
    /// Why it is opened again, 10 to 5,000 characters.
    reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoveContractBody {
    /// Why it is removed, trimmed, 10 to 10,000 characters
    #[schema(required = true, value_type = String, example = "Digitado duas vezes")]
    reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RestoreContractBody {
    #[schema(example = 1)]
    version: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BrokerageBody {
    broker_id: Option<Uuid>,
    rate: Option<RateBody>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>, example = "2026-06-30")]
    due_on: Option<Option<NaiveDate>>,
    /// A percentage on the net value (less the taxes withheld); purchase contracts only
    on_net: Option<bool>,
    /// On a change of broker or rate with nothing paid: `new_loads` replaces (earlier commissions
    /// stay as they are), `unpaid` corrects everything unpaid. The assistant and integration keys
    /// must say which; ignored when there is nothing to choose.
    applies_to: Option<AppliesToBody>,
    /// When the broker or rate is replaced and his earned commissions have no payment date: that date. Refused without it (`brokerage_previous_due_on`)
    #[schema(value_type = Option<NaiveDate>, example = "2026-06-30")]
    previous_due_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppliesToBody {
    NewLoads,
    Unpaid,
}

impl BrokerageBody {
    fn input(self) -> BrokerageInput {
        BrokerageInput {
            broker_id: self.broker_id,
            rate: self.rate.map(RateBody::input),
            due_on: self.due_on,
            on_net: self.on_net,
            applies_to: self.applies_to.map(|applies_to| match applies_to {
                AppliesToBody::NewLoads => AppliesTo::NewLoads,
                AppliesToBody::Unpaid => AppliesTo::Unpaid,
            }),
            previous_due_on: self.previous_due_on,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterContractBody {
    #[schema(example = "purchase")]
    kind: String,
    #[schema(example = "004/2026")]
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    /// Grams; either this or `agreed_value`
    #[schema(example = 30_000_000)]
    quantity: Option<i64>,
    /// Cents: a contract by value
    #[schema(example = 10_000_000)]
    agreed_value: Option<i64>,
    /// `fixed`, `to_be_fixed` (not a sale by value) or `board_price` (only a sale by value: the
    /// lousa at each load)
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(example = 6_000)]
    price_per_sack: Option<i64>,
    /// Cents per sack over the lousa: only a purchase `to_be_fixed` or a sale at `board_price`
    #[schema(example = 100)]
    premium: Option<i64>,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(example = 30)]
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    #[schema(example = "2026-02-01")]
    delivery_from: NaiveDate,
    #[schema(example = "2026-04-30")]
    delivery_until: NaiveDate,
    notes: Option<String>,
    brokerage: Option<BrokerageBody>,
    quality_items: Option<Vec<QualityItemBody>>,
    barter: Option<BarterBody>,
    additional_buyer_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BarterBody {
    input_purchase_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractChargeBody {
    #[schema(example = 450_000)]
    amount: i64,
    #[schema(example = "2027-01-15")]
    due_on: NaiveDate,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseContractBody {
    charge: Option<ContractChargeBody>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractShortfallData {
    #[schema(example = "partner")]
    owed_by: String,
    #[schema(example = 18_000_000)]
    quantity: i64,
    #[schema(required = true, example = 11_000)]
    contract_price: Option<i64>,
    #[schema(required = true, example = 12_500)]
    board_price: Option<i64>,
    #[schema(required = true, example = 450_000)]
    suggested_amount: Option<i64>,
    #[schema(example = 450_000)]
    amount: i64,
    #[schema(required = true)]
    title_id: Option<Uuid>,
}

impl ContractShortfallData {
    fn of(view: &ContractView) -> Option<Self> {
        let charged = view.contract.shortfall()?;
        Some(Self {
            owed_by: charged.owed_by.as_str().to_string(),
            quantity: charged.quantity,
            contract_price: charged.contract_price,
            board_price: charged.board_price,
            suggested_amount: charged.suggested_amount,
            amount: charged.amount,
            title_id: view.shortfall_title_id,
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BarterPurchaseData {
    id: Uuid,
    #[schema(example = "2025-09-10")]
    purchased_on: NaiveDate,
    #[schema(required = true, example = "1234")]
    invoice_number: Option<String>,
    #[schema(example = 12_000_000)]
    total: i64,
    #[schema(example = 4_800_000)]
    payable_open_amount: i64,
    /// What was left of its bill when the purchase was undone after a payment: nobody owes it, and
    /// `payable_open_amount` is 0. Absent on any other purchase
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 1_800_000)]
    no_longer_owed_amount: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BarterData {
    input_purchases: Vec<BarterPurchaseData>,
    #[schema(example = 12_000_000)]
    value: i64,
    #[schema(example = 60_000_000)]
    quantity: i64,
    #[schema(example = 7_200_000)]
    offset_value: i64,
    #[schema(example = 4_800_000)]
    remaining_value: i64,
    #[schema(example = 24_000_000)]
    remaining_quantity: i64,
}

impl BarterData {
    fn of(view: &ContractView) -> Option<Self> {
        let barter = view.barter.as_ref()?;
        Some(Self {
            input_purchases: barter
                .purchases
                .iter()
                .map(|item| BarterPurchaseData {
                    id: item.purchase.id(),
                    purchased_on: item.purchase.purchased_on(),
                    invoice_number: item.purchase.invoice_number().map(str::to_string),
                    total: item.purchase.total(),
                    payable_open_amount: item.payable_open_amount,
                    no_longer_owed_amount: item.no_longer_owed_amount,
                })
                .collect(),
            value: barter.value,
            quantity: barter.quantity,
            offset_value: barter.offset_value,
            remaining_value: barter.remaining_value,
            remaining_quantity: barter.remaining_quantity,
        })
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BrokerLeftoverBody {
    /// What stays with the broker who leaves, in cents: from what was paid to what he earned
    keeps: i64,
    /// Of the rest, what the new broker receives, in cents; without it, the rest is given up
    passes: Option<i64>,
    reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateContractBody {
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, example = "CT-7781")]
    number: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    notes: Option<Option<String>>,
    delivery_from: Option<NaiveDate>,
    delivery_until: Option<NaiveDate>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i32>)]
    payment_term_days: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<NaiveDate>)]
    payment_due_on: Option<Option<NaiveDate>>,
    /// Grams; on a contract by value, it takes the value's place
    quantity: Option<i64>,
    /// Cents; on a contract by quantity, it takes the quantity's place
    agreed_value: Option<i64>,
    pricing: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    price_per_sack: Option<Option<i64>>,
    /// `null` goes with a `pricing` that takes none, as `fixed`
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    premium: Option<Option<i64>>,
    payment_modality: Option<String>,
    harvest_id: Option<Uuid>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<BrokerageBody>)]
    brokerage: Option<Option<BrokerageBody>>,
    /// Only when a broker already paid leaves or changes; required for a fixed amount paid in part;
    /// never by the assistant
    brokerage_leftover: Option<BrokerLeftoverBody>,
    quality_items: Option<Vec<QualityItemBody>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<BarterBody>)]
    barter: Option<Option<BarterBody>>,
    additional_buyer_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractBrokerageData {
    id: Uuid,
    broker_id: Uuid,
    #[schema(required = true, example = "Valdemar")]
    broker_name: Option<String>,
    rate: RateData,
    /// A percentage taken on the net value instead of the gross
    on_net: bool,
    #[schema(required = true, example = "2026-06-30")]
    due_on: Option<NaiveDate>,
    #[schema(required = true, example = 9_575)]
    commissions_total: Option<i64>,
    #[schema(required = true)]
    title_id: Option<Uuid>,
    #[schema(required = true, example = "open")]
    title_status: Option<String>,
    #[schema(required = true, example = 9_575)]
    title_amount: Option<i64>,
    #[schema(required = true)]
    title_has_settlements: Option<bool>,
    /// The payable is closed with no money, only by an encontro de contas
    #[schema(required = false)]
    title_offset_only: bool,
    /// What an encontro de contas settled of the payable
    #[schema(required = false)]
    title_encontro_amount: i64,
}

impl ContractBrokerageData {
    fn of(view: &ContractView, labels: &Labels) -> Option<Self> {
        let brokerage = view.brokerage.as_ref()?;
        let owed = view.owed.as_ref();
        let payable = owed.and_then(|owed| owed.payable.as_ref());
        Some(Self {
            id: brokerage.id(),
            broker_id: brokerage.broker_id(),
            broker_name: labels.partner(brokerage.broker_id()).map(str::to_string),
            rate: RateData::of(brokerage.rate()),
            on_net: brokerage.on_net(),
            due_on: brokerage.due_on(),
            commissions_total: owed.map(|owed| owed.commissions_total),
            title_id: payable.map(|title| title.id()),
            title_status: payable.map(|title| {
                crate::enterprise::entities::title::title_status(
                    title,
                    owed.map_or(0, |owed| owed.payable_not_charged),
                    owed.map_or(0, |owed| owed.payable_reversed),
                )
                .to_string()
            }),
            title_amount: payable.map(|title| title.amount()),
            title_encontro_amount: owed.map_or(0, |owed| owed.payable_encontro),
            title_offset_only: payable.is_some_and(|title| {
                offset_only(
                    title,
                    owed.map_or(0, |owed| owed.payable_not_charged),
                    owed.map_or(0, |owed| owed.payable_reversed),
                    owed.map_or(0, |owed| owed.payable_encontro),
                )
            }),
            title_has_settlements: owed.map(|owed| {
                owed.payable
                    .as_ref()
                    .is_some_and(|title| title.has_settlements())
            }),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractBuyerData {
    partner_id: Uuid,
    #[schema(required = true, example = "Frangos Horizonte Filial 02")]
    name: Option<String>,
    #[schema(required = true, example = "11222333000181")]
    document: Option<String>,
    principal: bool,
}

fn sort_key(name: Option<&str>) -> String {
    name.unwrap_or_default()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

impl ContractBuyerData {
    fn all(view: &ContractView, labels: &Labels) -> Option<Vec<Self>> {
        let contract = &view.contract;
        if contract.kind() != ContractKind::Sale {
            return None;
        }
        let mut additional: Vec<Self> = contract
            .additional_buyer_ids()
            .iter()
            .map(|id| Self::of(*id, false, labels))
            .collect();
        additional.sort_by_cached_key(|buyer| {
            (
                buyer.name.is_none(),
                sort_key(buyer.name.as_deref()),
                buyer.partner_id,
            )
        });
        Some(
            std::iter::once(Self::of(contract.partner_id(), true, labels))
                .chain(additional)
                .collect(),
        )
    }

    fn of(partner_id: Uuid, principal: bool, labels: &Labels) -> Self {
        Self {
            partner_id,
            name: labels.partner(partner_id).map(str::to_string),
            document: labels.document(partner_id).map(str::to_string),
            principal,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractData {
    id: Uuid,
    /// Absent while the difference is not tolerated.
    #[serde(skip_serializing_if = "Option::is_none")]
    tolerated: Option<ContractToleranceData>,
    /// The percentage of the contract that may be missing without a warning; absent when none.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "0.50")]
    tolerance_percent: Option<String>,
    /// Only when something is missing and it fits in `tolerance_percent`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    within_tolerance: bool,
    #[schema(example = "purchase")]
    kind: String,
    #[schema(required = true, example = "004/2026")]
    number: Option<String>,
    partner_id: Uuid,
    #[schema(required = true, example = "João da Silva")]
    partner_name: Option<String>,
    product_id: Uuid,
    #[schema(required = true, example = "Soja")]
    product_name: Option<String>,
    harvest_id: Uuid,
    #[schema(required = true, example = "Soja 2025/26")]
    harvest_name: Option<String>,
    #[schema(required = true)]
    quantity: Option<i64>,
    #[schema(required = true, example = 10_000_000)]
    agreed_value: Option<i64>,
    #[schema(example = "fixed")]
    pricing: String,
    #[schema(required = true)]
    price_per_sack: Option<i64>,
    #[schema(required = true)]
    premium: Option<i64>,
    #[schema(example = "term")]
    payment_modality: String,
    #[schema(required = true)]
    payment_term_days: Option<i32>,
    #[schema(required = true)]
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    #[schema(required = true)]
    notes: Option<String>,
    #[schema(example = "open")]
    status: String,
    #[schema(required = true)]
    closed_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    shortfall: Option<ContractShortfallData>,
    delivered: i64,
    #[schema(required = true)]
    missing: Option<i64>,
    #[schema(required = true, example = 3_600_000)]
    delivered_value: Option<i64>,
    #[schema(required = true, example = 6_400_000)]
    missing_value: Option<i64>,
    complete: bool,
    over_delivered: bool,
    fixed: i64,
    covered: i64,
    #[schema(required = true)]
    uncovered: Option<i64>,
    #[schema(required = true)]
    effective_price: Option<i64>,
    #[schema(required = true)]
    unpriced_delivered: Option<i64>,
    #[schema(required = true)]
    average_linked_price: Option<i64>,
    #[schema(required = true)]
    margin_per_sack: Option<i64>,
    #[schema(required = true)]
    margin_total: Option<i64>,
    margin_partial: bool,
    #[schema(required = true)]
    brokerage: Option<ContractBrokerageData>,
    #[schema(required = true, example = 10)]
    commission_per_sack: Option<i64>,
    #[schema(required = true, example = 490)]
    margin_after_commission_per_sack: Option<i64>,
    #[schema(required = true, example = 245_000)]
    margin_after_commission_total: Option<i64>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
    quality_items: Vec<QualityItemData>,
    #[schema(required = true)]
    barter: Option<BarterData>,
    signed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachments: Option<Vec<ContractAttachmentData>>,
    #[schema(example = 2)]
    additional_buyers_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    buyers: Option<Vec<ContractBuyerData>>,
    /// Advanced and neither deducted nor returned; absent at zero and without `title:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = 2_000_000)]
    advance_balance: Option<i64>,
    /// Only in one contract, not in the list; absent without `title:read`
    #[serde(skip_serializing_if = "Option::is_none")]
    advances: Option<ContractAdvancesData>,
    /// Who removed it, `Integração` for an integration key; absent while it isn't removed, and when
    /// that user is gone
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "Maria")]
    removed_by_name: Option<String>,
    /// Why it was removed; absent while it isn't removed, and in one removed before the reason was
    /// asked
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "Digitado duas vezes")]
    removal_reason: Option<String>,
    /// What `restore` takes; absent while it isn't removed
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = i64, example = 1)]
    version: Option<i64>,
}

fn remover_name(removal: &RemovalNote, labels: &Labels) -> Option<String> {
    if removal.by_integration() {
        return Some("Integração".to_string());
    }
    labels.member(removal.by?).map(str::to_string)
}

impl ContractData {
    pub fn new(view: &ContractView, labels: &Labels) -> Self {
        Self {
            attachments: Some(ContractAttachmentData::all(view, labels)),
            buyers: ContractBuyerData::all(view, labels),
            advances: ContractAdvancesData::of(view, labels),
            ..Self::listed(view, labels)
        }
    }

    fn listed(view: &ContractView, labels: &Labels) -> Self {
        let contract = &view.contract;
        let figures = &view.figures;
        Self {
            id: contract.id(),
            kind: contract.kind().as_str().to_string(),
            number: contract.number().map(|number| number.as_str().to_string()),
            partner_id: contract.partner_id(),
            partner_name: labels.partner(contract.partner_id()).map(str::to_string),
            product_id: contract.product_id(),
            product_name: labels
                .product(contract.product_id())
                .map(|product| product.name.clone()),
            harvest_id: contract.harvest_id(),
            harvest_name: labels.harvest(contract.harvest_id()).map(str::to_string),
            quantity: contract.quantity(),
            agreed_value: contract.agreed_value(),
            pricing: contract.pricing().as_str().to_string(),
            price_per_sack: contract.pricing().price_per_sack(),
            premium: contract.premium(),
            payment_modality: contract.payment().modality().as_str().to_string(),
            payment_term_days: contract.payment().term_days(),
            payment_due_on: contract.payment().due_on(),
            delivery_from: contract.delivery_from(),
            delivery_until: contract.delivery_until(),
            notes: contract.notes().map(str::to_string),
            status: if contract.closed_at().is_some() {
                "closed".to_string()
            } else {
                "open".to_string()
            },
            closed_at: contract.closed_at(),
            shortfall: ContractShortfallData::of(view),
            tolerance_percent: view
                .tolerance_percent
                .map(|value| format!("{}.{:02}", value / 100, value % 100)),
            within_tolerance: view.within_tolerance,
            tolerated: view.tolerated.map(|stamp| ContractToleranceData {
                at: stamp.at,
                by: AttachmentMemberData::new(stamp.by, &|id| {
                    labels.member(id).map(str::to_string)
                }),
            }),
            delivered: figures.delivered,
            missing: figures.missing,
            delivered_value: figures.delivered_value,
            missing_value: figures.missing_value,
            complete: figures.complete,
            over_delivered: figures.over_delivered,
            fixed: figures.fixed,
            covered: figures.covered,
            uncovered: figures.uncovered,
            effective_price: figures.effective_price,
            unpriced_delivered: figures.unpriced_delivered,
            average_linked_price: figures.average_linked_price,
            margin_per_sack: figures.margin_per_sack,
            margin_total: figures.margin_total,
            margin_partial: figures.margin_partial,
            brokerage: ContractBrokerageData::of(view, labels),
            commission_per_sack: figures.commission_per_sack,
            margin_after_commission_per_sack: figures.margin_after_commission_per_sack,
            margin_after_commission_total: figures.margin_after_commission_total,
            created_at: contract.created_at(),
            deleted_at: contract.deleted_at(),
            quality_items: QualityItemData::list(&view.quality_items),
            barter: BarterData::of(view),
            signed: view.signed(),
            attachments: None,
            additional_buyers_count: contract.additional_buyer_ids().len(),
            buyers: None,
            advance_balance: view
                .advances
                .as_deref()
                .map(|lines| lines.iter().map(ContractAdvanceLine::balance).sum())
                .filter(|balance| *balance > 0),
            advances: None,
            removed_by_name: view
                .removal
                .as_ref()
                .and_then(|removal| remover_name(removal, labels)),
            removal_reason: view
                .removal
                .as_ref()
                .and_then(|removal| removal.reason.clone()),
            version: contract.is_removed().then(|| contract.version()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractBody {
    data: ContractData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractListBody {
    data: Vec<ContractData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[param(example = "sale")]
    kind: Option<String>,
    partner_id: Option<Uuid>,
    product_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    #[param(example = "on_fixation")]
    payment_modality: Option<String>,
    #[param(example = "open")]
    status: Option<String>,
    #[param(example = "004/2026")]
    number: Option<String>,
    broker_id: Option<Uuid>,
    #[param(example = "false")]
    signed: Option<String>,
    #[param(example = "false")]
    complete: Option<String>,
    #[param(example = "true")]
    advance_balance: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContractNextNumberQuery {
    #[param(example = "sale")]
    kind: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNumberData {
    #[schema(example = "005/2026")]
    number: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNumberBody {
    data: ContractNumberData,
}

const FIGURES: &str = "With its `quality_items` (a sale contract's classification standard) and its figures: `delivered` (the purchases or sales not canceled allocated to it), `missing` (what a close leaves undelivered), `fixed`, `covered`, `uncovered`, `effective_price` (the fixed price, or the average price of a purchase contract's purchases, of a sale contract's fixations, or of the sales of a sale contract at the lousa; null while nothing is priced), `unpriced_delivered` (a sale contract a fixar: delivered grams waiting for a fixation; a contract by value: delivered grams without a price), `average_linked_price`, and the gross margin (`margin_per_sack`, `margin_total`, null with nothing priced on a side; `margin_partial` while a side isn't priced for all of the linked quantity); its current `brokerage` (`null` without a broker): the broker, his `rate` (`kind` `per_sack` or `fixed` with `value` in cents, or `percentage` with `value` a decimal string), and his `due_on` (`null` while none is agreed), read with `contract:read`, and what the company owes him, `commissions_total` (its earned and reverted commissions) and its payable (`title_id`, `title_status`, `title_amount`, `title_has_settlements`), all `null` for a caller without `commission:read`; `commission_per_sack` (`null` without a broker), and the margin after both sides' commissions (`margin_after_commission_per_sack`, `margin_after_commission_total`, `null` when the margin is); `additional_buyers_count` and, on a sale contract only, `buyers` (the principal first, `principal: true`; `document` is `null` without `partner:read` or when not valid, and `name` and `document` for a partner removed since). A contract **by value** has an `agreed_value` in cents instead of a `quantity`: `delivered_value` is the gross value of its priced loads and `missing_value` is `max(agreed_value - delivered_value, 0)`, the three `null` in a contract by quantity; `quantity`, `missing`, and `uncovered` are `null`, `complete` and `over_delivered` compare the values, and a `fixed` commission has no `commission_per_sack`. `pricing` `board_price` is only of a sale contract by value: each sale takes the lousa in effect at its moment plus `premium`. A removed contract is answered too, with `deleted_at`, `removed_by_name`, and `removal_reason`: look at `deleted_at`, because its `status` still says `open` or `closed`";

#[utoipa::path(
    post,
    path = "/contracts",
    operation_id = "finance_contract_register",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    request_body(
        content = RegisterContractBody,
        description = "Without `number`, the contract gets the next number of its kind and year (`NNN/AAAA`, the year of the registration in Brasília time) when it is saved, so it may be a later one than `finance_contract_next_number` answered; with `number`, it keeps the typed one, trimmed. A sale contract takes the `quality_items` typed for it, and has none without them; they come in the shape of `finance_quality_standard_update`'s `items`. A purchase contract takes no `quality_items`. `brokerage` sets the broker (any partner of the company), his commission (`rate`: `per_sack` or `fixed` in cents, or `percentage` as a decimal string with up to 2 places), and the payment date agreed with him (`due_on`, optional); the company pays every commission. `additional_buyer_ids` (only a `fixed` sale contract without a barter part): up to 9 other partners of the company, besides the principal `partner_id`, whose sales may be allocated to the contract; no repeated id and never the principal"
    ),
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per contract, sent again with every retry of the same request. For 7 days, the same key and body answer the contract the first request saved, and save nothing")),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the contract the first request saved, as it is now, or as it was registered for a caller without `contract:read`; nothing is saved", body = ContractBody),
        (status = 201, description = "The contract, open, with its `number` and its `brokerage`; a `fixed` commission is earned at once and, with a `due_on`, becomes the broker's payable (`Comissão de corretagem: contrato de {compra|venda} de {produto} ({safra})`, in the category `Comissão de corretagem`)", body = ContractBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The partner, an additional buyer, the broker, the product, or the harvest doesn't exist in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another contract of the same kind, not removed, has the typed number, compared trimmed and without case (`contract_number_in_use`), or the next number was taken at the same time too often (`conflict`)", body = ErrorBody),
        (status = 422, description = "A product outside `Grain` (`product_not_grain`), a harvest of another crop (`harvest_crop_mismatch`), or invalid data (`invalid`, with `field`): no harvest, `quantity` and `agreed_value` both or neither (`agreed_value`), a `pricing` the contract doesn't take (`pricing`), a `premium` where there is none (`premium`), `on_fixation` with `fixed`, a `term` without exactly one of `payment_term_days` and `payment_due_on`, a `number` empty, past 30 characters, or with a control character, or `quality_items` on a purchase contract (\"Só contratos de venda têm padrão de classificação.\") or with an invalid item (as in `finance_quality_standard_update`), a broker without `broker_id` (`broker_id`), or a commission missing, of 0 or less, or a percentage above 100 or with more than 2 decimal places (`rate`), or `additional_buyer_ids` on a purchase contract, on a contract a fixar, past 9, with the principal, or with a repeated id; a barter part with additional buyers (`barter_several_buyers`); the `Idempotency-Key` already saved a contract with another body, or one changed since or with a barter part for a caller without `contract:read` (`idempotency_key_reused`), or that contract was removed since (`idempotency_record_removed`); a commission or the broker's bill in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(finance): FinanceState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterContractBody>,
) -> Result<(StatusCode, Json<ContractBody>), UseCaseError> {
    let response =
        RegisterContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                RegisterContractRequest {
                    retry,
                    kind: body.kind,
                    number: body.number,
                    partner_id: body.partner_id,
                    product_id: body.product_id,
                    harvest_id: body.harvest_id,
                    quantity: body.quantity,
                    agreed_value: body.agreed_value,
                    pricing: body.pricing,
                    price_per_sack: body.price_per_sack,
                    premium: body.premium,
                    payment_modality: body.payment_modality,
                    payment_term_days: body.payment_term_days,
                    payment_due_on: body.payment_due_on,
                    delivery_from: body.delivery_from,
                    delivery_until: body.delivery_until,
                    notes: body.notes,
                    brokerage: body.brokerage.map(BrokerageBody::input),
                    quality_items: body.quality_items.map(item_inputs),
                    barter_purchase_ids: body.barter.map(|barter| barter.input_purchase_ids),
                    additional_buyer_ids: body.additional_buyer_ids,
                },
            )
            .await?;
    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((
        status,
        Json(ContractBody {
            data: ContractData::new(&response.data, &response.labels),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/contracts",
    operation_id = "finance_contract_list",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractListQuery),
    responses(
        (status = 200, description = "The company's contracts not removed, latest first (`created_at`, then `id`); `status` is `open`, `closed`, or `removed`, which answers only the removed ones, the latest removal first, with `deleted_at`, `removed_by_name`, and `removal_reason`; `number` finds the contract with that whole number, compared trimmed and without case; `broker_id` keeps the contracts whose current brokerage has that broker; `partner_id` finds a contract by its principal or by any additional buyer; `complete` (`true` or `false`) keeps the contracts whose `delivered` reaches their `quantity` (\"Contrato completo\") or not, before the page is cut; `advance_balance` (`true` or `false`) keeps the contracts with something left of what was advanced on them or not, only with `title:read`. Each one comes with its figures (`complete` when `delivered` reaches `quantity`, `over_delivered` when it passes it, both derived, never stored), its brokerage, and its `additional_buyers_count`, without `buyers` (see `finance_contract_get`)", body = ContractListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read`, or `title:read` with `advance_balance` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid page, kind, modality, status, `signed`, `complete`, or `advance_balance` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ContractListQuery>,
) -> Result<Json<ContractListBody>, UseCaseError> {
    let response = ListContractsUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ListContractsRequest {
                page: query.page,
                per_page: query.per_page,
                kind: query.kind,
                partner_id: query.partner_id,
                product_id: query.product_id,
                harvest_id: query.harvest_id,
                payment_modality: query.payment_modality,
                status: query.status,
                number: query.number,
                broker_id: query.broker_id,
                signed: query.signed,
                complete: query.complete,
                advance_balance: query.advance_balance,
            },
        )
        .await?;
    Ok(Json(ContractListBody {
        data: response
            .data
            .iter()
            .map(|view| ContractData::listed(view, &response.labels))
            .collect(),
        meta: response.meta,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNoticeData {
    contract_id: Uuid,
    /// `over`, `outside_period`, or `removed`.
    kind: String,
    contract_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partner_name: Option<String>,
    /// Grams above the contract or outside its period; absent for a removal.
    #[serde(skip_serializing_if = "Option::is_none")]
    quantity: Option<i64>,
    /// The last load, or the removal.
    #[serde(skip_serializing_if = "Option::is_none")]
    on: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed_by_name: Option<String>,
    /// Only of a removal; absent in one from before the reason was asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    removal_reason: Option<String>,
}

impl ContractNoticeData {
    fn new(notice: ContractNotice, labels: &Labels) -> Self {
        let removal = notice.removal.as_ref();
        Self {
            removed_by_name: removal.and_then(|removal| remover_name(removal, labels)),
            removal_reason: removal.and_then(|removal| removal.reason.clone()),
            contract_id: notice.contract_id,
            kind: notice.kind.as_str().to_string(),
            contract_kind: notice.contract_kind.as_str().to_string(),
            number: notice.number,
            partner_name: labels.partner(notice.partner_id).map(str::to_string),
            quantity: notice.quantity,
            on: notice.on,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNoticeListBody {
    data: Vec<ContractNoticeData>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractNoticeBody {
    kind: String,
    /// Grams on the notice the person saw; required for `over` and `outside_period`.
    quantity: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNoticeSeenBody {
    data: ContractNoticeSeenData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ContractNoticeSeenData {
    seen: bool,
}

#[utoipa::path(
    get,
    path = "/contracts/notices",
    operation_id = "finance_contract_notice_list",
    tag = "finance",
    security(("session" = [])),
    responses(
        (status = 200, description = "Loads above an open contract or outside its delivery period, and contracts removed in the last 30 days, not marked as seen", body = ContractNoticeListBody),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn notices(
    State(finance): FinanceState,
    actor: Actor,
) -> Result<Json<ContractNoticeListBody>, UseCaseError> {
    let response = ContractNoticesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .list(&actor)
        .await?;
    let labels = response.labels;
    Ok(Json(ContractNoticeListBody {
        data: response
            .data
            .into_iter()
            .map(|notice| ContractNoticeData::new(notice, &labels))
            .collect(),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/notice-seen",
    operation_id = "finance_contract_notice_seen",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body = ContractNoticeBody,
    responses(
        (status = 200, description = "The notice leaves the bell until its quantity changes", body = ContractNoticeSeenBody),
        (status = 400, description = "Malformed id or body (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "Not answered today: a notice that is gone answers 200", body = ErrorBody),
        (status = 422, description = "A `kind` other than `over`, `outside_period`, or `removed` (`invalid`, `kind`), or no `quantity` above 0 for the first two (`invalid`, `quantity`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn notice_seen(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ContractNoticeBody>,
) -> Result<Json<ContractNoticeSeenBody>, UseCaseError> {
    ContractNoticesUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .seen(&actor, id, &body.kind, body.quantity)
        .await?;
    Ok(Json(ContractNoticeSeenBody {
        data: ContractNoticeSeenData { seen: true },
    }))
}

#[utoipa::path(
    get,
    path = "/contracts/next-number",
    operation_id = "finance_contract_next_number",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ContractNextNumberQuery),
    responses(
        (status = 200, description = "The number a new contract of that kind would get now: the highest `NNN/AAAA` of the kind and the current year in Brasília time among the company's contracts, removed ones included, plus 1 (`001/AAAA` when there is none). The number saved may be a later one if another contract takes it first", body = ContractNumberBody),
        (status = 400, description = "Malformed query or no `kind` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:create` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A kind other than `purchase` or `sale` (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn next_number(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ContractNextNumberQuery>,
) -> Result<Json<ContractNumberBody>, UseCaseError> {
    let response = NextContractNumberUseCase::new(finance.repositories.clone())
        .handle(&actor, NextContractNumberRequest { kind: query.kind })
        .await?;
    Ok(Json(ContractNumberBody {
        data: ContractNumberData {
            number: response.data.as_str().to_string(),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/contracts/{id}",
    operation_id = "finance_contract_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    responses(
        (status = 200, description = FIGURES, body = ContractBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = GetContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, GetContractRequest { id })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    patch,
    path = "/contracts/{id}",
    operation_id = "finance_contract_update",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body(
        content = UpdateContractBody,
        description = "Only the fields that change; `null` clears `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, or `premium`. The number changes any time, also on a closed contract, trimmed, and never back to `null` once the contract has one (`null` on a contract without a number changes nothing); a typed `NNN/AAAA` moves the sequence of its kind and year. The notes, the delivery period, and the payment term change any time (for purchases and sales from then on); the quantity, never below what is delivered, fixed, or linked; the `agreed_value`, while the contract is open, never below what is delivered; the pricing, the premium, the modality, the harvest, and a quantity in place of a value or the other way around, only before any purchase, sale, or fixation (the harvest and a value in place of a quantity also only without links). A sale contract's `quality_items` replace its whole classification standard while it is open, whatever was delivered (an empty list removes it; the company's standard doesn't change), in the shape of `finance_quality_standard_update`'s `items`; a purchase contract takes none. `brokerage` changes the broker, his commission, or his date at any time, also on a closed contract (only the fields that change; `due_on: null` clears the date), and `brokerage: null` removes the broker. Before any payment of the broker's payable, the change applies to the whole brokerage (a new rate values its commissions again, a new broker takes them and the payable, a date generates or moves the payable, and removing the broker removes the brokerage, its commissions, and its payable); after a payment, what was earned stays, and a new brokerage with the new terms takes the deliveries dated from that day on, except a `fixed` amount of the same broker, which changes in place, never below what was paid. `additional_buyer_ids` replaces the contract's additional buyers (`[]` removes them all) at any time, also on a closed contract, with the rules of `finance_contract_register`; a buyer that a sale of the contract not canceled names stays"
    ),
    responses(
        (status = 200, description = "The contract with the changes", body = ContractBody),
        (status = 400, description = "Malformed request or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract, harvest, broker, or added buyer in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another contract of the same kind, not removed, has the number, compared trimmed and without case (`contract_number_in_use`), or it was changed, or got an allocation, at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The terms after an allocation or fixation (`contract_in_use`), removing the broker or switching his commission to or from `fixed` when that would delete a commission kept in the history of an old sale (`contract_in_use`), the harvest, or a value in place of the quantity, while linked (`contract_linked`), a quantity or a value below what is used (`contract_quantity_below_used`), a harvest of another crop (`harvest_crop_mismatch`), other `quality_items` or another value on a closed contract (`contract_closed`), a `fixed` commission below what its payable already paid (`commission_below_paid`, with \"Estorne o Não cobrado antes.\" when only a live Não cobrado puts it below), the date of a `fixed` commission whose payable has a payment (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it), or invalid data (`invalid`, with `field`): `quantity` with `agreed_value` (`agreed_value`), a `premium` left on a `fixed` price (`premium`), a `number` empty, `null` once the contract has one, past 30 characters, or with a control character, `quality_items` on a purchase contract or with an invalid item, a new broker without `broker_id` or `rate`, or a commission of 0 or less, or a percentage above 100 or with more than 2 decimal places (`rate`), `additional_buyer_ids` as in `finance_contract_register`, or `pricing` `to_be_fixed` on a contract with additional buyers; a barter part with additional buyers (`barter_several_buyers`); removing a buyer that a sale of the contract not canceled names (`contract_buyer_in_use`); a commission or the broker's bill, old or new, in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdateContractBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = UpdateContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .with_broker_leftover(body.brokerage_leftover.map(|leftover| {
            (
                Leftover {
                    keeps: leftover.keeps,
                    passes: leftover.passes,
                },
                leftover.reason,
            )
        }))
        .handle(
            &actor,
            UpdateContractRequest {
                id,
                number: body.number,
                notes: body.notes,
                delivery_from: body.delivery_from,
                delivery_until: body.delivery_until,
                payment_term_days: body.payment_term_days,
                payment_due_on: body.payment_due_on,
                quantity: body.quantity,
                agreed_value: body.agreed_value,
                pricing: body.pricing,
                price_per_sack: body.price_per_sack,
                premium: body.premium,
                payment_modality: body.payment_modality,
                harvest_id: body.harvest_id,
                brokerage: body.brokerage.map(|brokerage| match brokerage {
                    Some(brokerage) => BrokeragePatch::Set(brokerage.input()),
                    None => BrokeragePatch::Remove,
                }),
                quality_items: body.quality_items.map(item_inputs),
                barter_purchase_ids: body
                    .barter
                    .map(|barter| barter.map_or_else(Vec::new, |barter| barter.input_purchase_ids)),
                additional_buyer_ids: body.additional_buyer_ids,
            },
        )
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/tolerance",
    operation_id = "finance_contract_tolerance",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body = ContractToleranceBody,
    responses(
        (status = 200, description = "The contract with `tolerated` set, or absent once taken back: it stops the warning of what is missing and changes no quantity, value, or account. Asking for what it already is changes nothing", body = ContractBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update`, or a caller that is no user (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "Nothing is missing (`contract_nothing_missing`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn tolerance(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ContractToleranceBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response =
        TolerateContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                TolerateContractRequest {
                    id,
                    tolerated: body.tolerated,
                },
            )
            .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/tolerance-percent",
    operation_id = "finance_contract_tolerance_percent",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body = ContractTolerancePercentBody,
    responses(
        (status = 200, description = "The contract with its `tolerance_percent`: a shortage within it gives no warning (`within_tolerance`). No quantity, value, or account changes", body = ContractBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 422, description = "A percentage of 0 or less, above 100, or with more than 2 decimals (`invalid`, `percent`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn tolerance_percent(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ContractTolerancePercentBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response =
        SetTolerancePercentUseCase::new(finance.repositories.clone(), finance.ports.clone())
            .handle(
                &actor,
                SetTolerancePercentRequest {
                    id,
                    percent: body.percent,
                },
            )
            .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/reopen",
    operation_id = "finance_contract_reopen",
    tag = "finance",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body = ContractReopenBody,
    responses(
        (status = 200, description = "The contract, open again: `shortfall` is gone and the unpaid account of the difference stays as reversed (`contract_reopened`). Reopening an open contract changes nothing", body = ContractBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Not the owner, an integration key, or the assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reason out of 10 to 5,000 characters (`invalid`, `reason`), or the account of the difference has a payment or a write-off (`contract_shortfall_paid`); the account of the difference is due in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn reopen(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<ContractReopenBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = ReopenContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ReopenContractRequest {
                id,
                reason: body.reason,
            },
        )
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/close",
    operation_id = "finance_contract_close",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body(content = Option<CloseContractBody>, description = "Optional: no body, `{}`, or `charge: null` closes without charging. `charge`, on a purchase contract closed with less delivered than agreed, creates one account receivable from the producer with the closing: `amount` in cents, above 0, and `due_on`, today or later, both always typed (the server never fills an amount)"),
    responses(
        (status = 200, description = "The contract, closed: it takes no new allocations, fixations, or links, and keeps its links as history. `shortfall` says what was charged (`null` when nothing was): who owes, the missing grams (by value, what the value left buys at the fixed price), the contract's price, the lousa of the closing, the suggested amount (missing sacas × (lousa − price); `null` when not above 0 or without one of the two), the amount, and the account (`title_id`, `null` without `title:read` or once the account is removed). Closing a closed contract changes nothing and charges nothing", body = ContractBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:update`, or `title:create` with a `charge`; the assistant with a `charge` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "With a `charge`, and the contract stays open: nothing is missing, or it is by value at the lousa of the day (`invalid`, `charge`), an amount of 0 or less (`invalid`, `charge.amount`), a due date before today (`invalid`, `charge.due_on`), or a sale contract, not charged here yet (`contract_shortfall_unavailable`); a `charge` due in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn close(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<CloseContractBody>>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let charge = body
        .and_then(|ApiJson(body)| body.charge)
        .map(|charge| ShortfallChargeInput {
            amount: charge.amount,
            due_on: charge.due_on,
        });
    let response = CloseContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, CloseContractRequest { id, charge })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    delete,
    path = "/contracts/{id}",
    operation_id = "finance_contract_remove",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The contract's id")),
    request_body(content = RemoveContractBody, description = "Why it is removed, kept with the contract and in the history"),
    responses(
        (status = 200, description = "The contract, removed, with its links, its brokerages, their commissions, and their payables deleted; its signed copies are kept with it", body = ContractBody),
        (status = 400, description = "Malformed id or body, or an unknown field (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it was removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "It was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "A reason out of 10 to 10,000 characters (`invalid`, `reason`), or it has purchases, sales, or fixations, or a live charge of its difference (`contract_in_use`), or a commission kept in the history of an old sale (`contract_has_commission_history`), or a broker's payable of it has a payment (`title_has_settlements`, with \"Estorne o Não cobrado antes.\" when a live Não cobrado blocks it); a commission or the broker's bill in a closed month (`period_closed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    body: Option<ApiJson<RemoveContractBody>>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let reason = body.and_then(|ApiJson(body)| body.reason);
    let response = RemoveContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(&actor, RemoveContractRequest { id, reason })
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[utoipa::path(
    post,
    path = "/contracts/{id}/restore",
    operation_id = "finance_contract_restore",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(("id" = Uuid, Path, description = "The removed contract's id")),
    request_body = RestoreContractBody,
    responses(
        (status = 200, description = "The contract, back in the list, open or closed as it was, with its signed copies and without its links, its barter, and its broker", body = ContractBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `contract:delete`, or an assistant (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such contract in the company, or it isn't removed (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another contract of the same kind has this number (`contract_number_in_use`), or the contract changed since `version` (`conflict`)", body = ErrorBody),
        (status = 422, description = "Its partner or one of its additional buyers was removed from the register (`contract_partner_removed`): the contract is typed again", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn restore(
    State(finance): FinanceState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RestoreContractBody>,
) -> Result<Json<ContractBody>, UseCaseError> {
    let response = RestoreContractUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            RestoreContractRequest {
                id,
                version: body.version,
            },
        )
        .await?;
    Ok(Json(ContractBody {
        data: ContractData::new(&response.data, &response.labels),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removal_by_a_key_names_the_integration_and_an_old_one_nobody() {
        let by_key = RemovalNote {
            by: None,
            reason: Some("Digitado duas vezes".to_string()),
        };

        assert_eq!(
            remover_name(&by_key, &Labels::default()).as_deref(),
            Some("Integração")
        );
        assert_eq!(
            remover_name(&RemovalNote::default(), &Labels::default()),
            None
        );
    }

    #[test]
    fn buyers_sort_by_name_without_case_or_accents() {
        let mut names = vec!["zeta", "Ágape", "beta", "Çaçapava", "alfa"];
        names.sort_by_cached_key(|name| sort_key(Some(name)));

        assert_eq!(names, ["Ágape", "alfa", "beta", "Çaçapava", "zeta"]);
    }
}
