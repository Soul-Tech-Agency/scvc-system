use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use super::chart_data::{
    DashboardCatalogChartData, DashboardChartCardData, DashboardChartCardInput,
};
use crate::application::catalog::CatalogUnit;
use crate::application::evaluation::card_value::{
    CardState, CardValue, Failure, Shown, Unavailable,
};
use crate::application::layout_state::formula_state;
use crate::application::ports::finance_figures::CategoryKind;
use crate::application::ports::harvest_calendar::Harvest;
use crate::application::usecases::dashboard::StoredLayout;
use crate::application::usecases::dashboard::catalog::DashboardCatalog;
use crate::application::usecases::dashboard::values::DashboardValues;
use crate::enterprise::entities::card::{Card, NUMBER, Slot};
use crate::enterprise::entities::unsupported_card::UnsupportedCard;
use crate::enterprise::value_objects::unit::Unit;

const UNSUPPORTED: &str = "unsupported";

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardCardKindData {
    Number,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardFormatData {
    Auto,
    Number,
    Percent,
    Integer,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardOperatorData {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardStockOwnerData {
    Company,
    ThirdParties,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardSeasonData {
    First,
    Second,
    Third,
    None,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardQuantityUnitData {
    Kg,
    Sc,
    T,
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardMetricParamsData {
    #[schema(nullable = false)]
    account_id: Option<Uuid>,
    #[schema(nullable = false)]
    due_until: Option<NaiveDate>,
    /// The company's own stock or third parties'; `inventory.stock` always names it.
    #[schema(nullable = false)]
    owner: Option<DashboardStockOwnerData>,
    #[schema(nullable = false)]
    product_id: Option<Uuid>,
    /// `current` (per crop and type of the product; the default) or a harvest id. Grain
    /// products only.
    #[schema(nullable = false, example = "current")]
    harvest: Option<String>,
    /// The type of the current harvest; `none` is the untyped one. A current-harvest leaf in
    /// a formula always names it.
    #[schema(nullable = false)]
    season: Option<DashboardSeasonData>,
    /// Grain products only; `sc` by default.
    #[schema(nullable = false)]
    unit: Option<DashboardQuantityUnitData>,
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardMetricFormulaData {
    #[schema(example = "finance.account_balance")]
    metric: String,
    #[schema(nullable = false)]
    params: Option<DashboardMetricParamsData>,
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardConstantFormulaData {
    #[schema(pattern = r"^-?[0-9]{1,13}(\.[0-9]{1,6})?$", example = "0.10")]
    r#const: String,
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardOperationFormulaData {
    op: DashboardOperatorData,
    /// 2 to 8 for `add` and `mul`, exactly 2 for `sub` and `div`.
    #[schema(no_recursion, min_items = 2, max_items = 8)]
    args: Vec<DashboardFormulaData>,
}

/// A leaf (`metric` or `const`) or an operation; at most 12 leaves and a depth of at most 12,
/// counting the leaf.
#[derive(ToSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum DashboardFormulaData {
    Metric(DashboardMetricFormulaData),
    Constant(DashboardConstantFormulaData),
    Operation(DashboardOperationFormulaData),
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardCardInput {
    id: Uuid,
    kind: DashboardCardKindData,
    #[schema(min_length = 1, max_length = 60)]
    title: String,
    #[schema(minimum = 1, maximum = 3)]
    width: i32,
    format: DashboardFormatData,
    formula: DashboardFormulaData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCardData {
    id: Uuid,
    #[schema(value_type = DashboardCardKindData)]
    kind: &'static str,
    #[schema(example = "Caixa menos contas a pagar")]
    title: String,
    #[schema(minimum = 1, maximum = 3)]
    width: u8,
    #[schema(value_type = DashboardFormatData)]
    format: &'static str,
    #[schema(value_type = DashboardFormulaData)]
    formula: Value,
}

impl From<&Card> for DashboardCardData {
    fn from(card: &Card) -> Self {
        Self {
            id: card.id(),
            kind: NUMBER,
            title: card.title().to_string(),
            width: card.width(),
            format: card.format().as_str(),
            formula: formula_state(card.formula()),
        }
    }
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardUnsupportedKindData {
    Unsupported,
}

/// A stored card this version cannot read. `title` and `width` are ignored.
#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardUnsupportedCardInput {
    id: Uuid,
    kind: DashboardUnsupportedKindData,
    #[schema(nullable = false)]
    title: Option<String>,
    #[schema(nullable = false)]
    width: Option<i32>,
}

#[derive(ToSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum DashboardLayoutCardInput {
    Card(DashboardCardInput),
    Chart(DashboardChartCardInput),
    Unsupported(DashboardUnsupportedCardInput),
}

/// A stored card this version cannot read: kept as it is and never evaluated.
#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardUnsupportedCardData {
    id: Uuid,
    #[schema(value_type = DashboardUnsupportedKindData)]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, minimum = 1, maximum = 3)]
    width: Option<u8>,
}

impl From<&UnsupportedCard> for DashboardUnsupportedCardData {
    fn from(card: &UnsupportedCard) -> Self {
        Self {
            id: card.id(),
            kind: UNSUPPORTED,
            title: card.title(),
            width: card.width(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum DashboardLayoutCardData {
    Card(DashboardCardData),
    Chart(DashboardChartCardData),
    Unsupported(DashboardUnsupportedCardData),
}

impl From<&Slot> for DashboardLayoutCardData {
    fn from(slot: &Slot) -> Self {
        match slot {
            Slot::Readable(card) => Self::Card(card.into()),
            Slot::Chart(card) => Self::Chart(card.into()),
            Slot::Unsupported(card) => Self::Unsupported(card.into()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardData {
    #[schema(minimum = 0)]
    version: i32,
    cards: Vec<DashboardLayoutCardData>,
}

impl From<&StoredLayout> for DashboardData {
    fn from(stored: &StoredLayout) -> Self {
        Self {
            version: stored.version,
            cards: stored.layout.slots().iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardBody {
    data: DashboardData,
}

impl DashboardBody {
    pub fn new(stored: &StoredLayout) -> Self {
        Self {
            data: stored.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardSuggestionsMeta {
    truncated: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardSuggestionsBody {
    data: DashboardData,
    meta: DashboardSuggestionsMeta,
}

impl DashboardSuggestionsBody {
    pub fn new(stored: &StoredLayout, truncated: bool) -> Self {
        Self {
            data: stored.into(),
            meta: DashboardSuggestionsMeta { truncated },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardUnitData {
    Brl,
    Kg,
    Sc,
    T,
    ProductUnit,
    Count,
    BrlPerSc,
    BrlPerKg,
    BrlPerT,
    None,
}

impl From<Unit> for DashboardUnitData {
    fn from(unit: Unit) -> Self {
        match unit {
            Unit::Brl => Self::Brl,
            Unit::Kilogram => Self::Kg,
            Unit::Sack => Self::Sc,
            Unit::Ton => Self::T,
            Unit::Product(_) => Self::ProductUnit,
            Unit::Count => Self::Count,
            Unit::BrlPerSack => Self::BrlPerSc,
            Unit::BrlPerKilogram => Self::BrlPerKg,
            Unit::BrlPerTon => Self::BrlPerT,
            Unit::None => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardCardStateData {
    Ok,
    NoPermission,
    Unavailable,
    DivisionByZero,
    TooLarge,
    NoCurrentHarvest,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardReasonCodeData {
    NotFound,
    NoBoardPrice,
    NoPricedPurchase,
    NoPricedSale,
    NotServed,
    SourceFailed,
    Deadline,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardReasonData {
    code: DashboardReasonCodeData,
    /// Only with `no_board_price`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    product_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardWarningCodeData {
    MixedUnits,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardWarningData {
    code: DashboardWarningCodeData,
    units: Vec<DashboardUnitData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardHarvestRefData {
    id: Uuid,
    #[schema(example = "Soja 2026/27")]
    name: String,
    #[schema(example = "soybean")]
    crop: String,
}

impl From<&Harvest> for DashboardHarvestRefData {
    fn from(harvest: &Harvest) -> Self {
        Self {
            id: harvest.id,
            name: harvest.name.clone(),
            crop: harvest.crop.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardLineData {
    harvest: DashboardHarvestRefData,
    #[schema(example = "3000.00")]
    value: String,
    unit: DashboardUnitData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCardValueData {
    id: Uuid,
    state: DashboardCardStateData,
    /// A decimal string already in the card's format, rounded once.
    #[schema(required = true, example = "182340.55")]
    value: Option<String>,
    /// Only with `unavailable` or `failed`.
    #[schema(required = true)]
    reason: Option<DashboardReasonData>,
    #[schema(required = true)]
    unit: Option<DashboardUnitData>,
    warnings: Vec<DashboardWarningData>,
    harvests: Vec<DashboardHarvestRefData>,
    /// One line per harvest in progress, for a one-leaf card with the current harvest and no
    /// type; `null` otherwise.
    #[schema(required = true)]
    lines: Option<Vec<DashboardLineData>>,
}

impl DashboardCardValueData {
    pub fn of_chart(id: Uuid) -> Self {
        Self {
            id,
            state: DashboardCardStateData::Ok,
            value: None,
            reason: None,
            unit: Some(DashboardUnitData::Brl),
            warnings: Vec::new(),
            harvests: Vec::new(),
            lines: None,
        }
    }
}

impl From<&CardValue> for DashboardCardValueData {
    fn from(card: &CardValue) -> Self {
        let mut data = Self {
            id: card.id,
            state: DashboardCardStateData::Ok,
            value: None,
            reason: None,
            unit: None,
            warnings: Vec::new(),
            harvests: card.harvests.iter().map(Into::into).collect(),
            lines: None,
        };
        match &card.state {
            CardState::Ok {
                shown,
                unit,
                mixed_units,
            } => {
                data.unit = Some((*unit).into());
                if !mixed_units.is_empty() {
                    data.warnings.push(DashboardWarningData {
                        code: DashboardWarningCodeData::MixedUnits,
                        units: mixed_units.iter().copied().map(Into::into).collect(),
                    });
                }
                match shown {
                    Shown::Value(value) => data.value = Some(value.clone()),
                    Shown::Lines(lines) => {
                        data.lines = Some(
                            lines
                                .iter()
                                .map(|line| DashboardLineData {
                                    harvest: (&line.harvest).into(),
                                    value: line.value.clone(),
                                    unit: (*unit).into(),
                                })
                                .collect(),
                        );
                    }
                }
            }
            CardState::NoPermission => data.state = DashboardCardStateData::NoPermission,
            CardState::Unavailable(reason) => {
                data.state = DashboardCardStateData::Unavailable;
                data.reason = Some(match reason {
                    Unavailable::NotFound => DashboardReasonCodeData::NotFound.alone(),
                    Unavailable::NoPricedPurchase => {
                        DashboardReasonCodeData::NoPricedPurchase.alone()
                    }
                    Unavailable::NoPricedSale => DashboardReasonCodeData::NoPricedSale.alone(),
                    Unavailable::NotServed => DashboardReasonCodeData::NotServed.alone(),
                    Unavailable::NoBoardPrice(product_id) => DashboardReasonData {
                        code: DashboardReasonCodeData::NoBoardPrice,
                        product_id: *product_id,
                    },
                });
            }
            CardState::Failed(failure) => {
                data.state = DashboardCardStateData::Failed;
                data.reason = Some(match failure {
                    Failure::Source => DashboardReasonCodeData::SourceFailed.alone(),
                    Failure::Deadline => DashboardReasonCodeData::Deadline.alone(),
                });
            }
            CardState::NoCurrentHarvest => data.state = DashboardCardStateData::NoCurrentHarvest,
            CardState::DivisionByZero => data.state = DashboardCardStateData::DivisionByZero,
            CardState::TooLarge => data.state = DashboardCardStateData::TooLarge,
        }
        data
    }
}

impl DashboardReasonCodeData {
    fn alone(self) -> DashboardReasonData {
        DashboardReasonData {
            code: self,
            product_id: None,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardValuesData {
    version: i32,
    evaluated_at: DateTime<Utc>,
    cards: Vec<DashboardCardValueData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardValuesBody {
    data: DashboardValuesData,
}

impl From<&DashboardValues> for DashboardValuesBody {
    fn from(values: &DashboardValues) -> Self {
        Self {
            data: DashboardValuesData {
                version: values.version,
                evaluated_at: values.evaluated_at,
                cards: values.cards.iter().map(Into::into).collect(),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCardValueBody {
    data: DashboardCardValueData,
}

impl From<&CardValue> for DashboardCardValueBody {
    fn from(value: &CardValue) -> Self {
        Self { data: value.into() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardCatalogUnitData {
    Brl,
    Quantity,
    Count,
    BrlPerSc,
    BrlOrQuantity,
}

impl From<CatalogUnit> for DashboardCatalogUnitData {
    fn from(unit: CatalogUnit) -> Self {
        match unit {
            CatalogUnit::Brl => Self::Brl,
            CatalogUnit::Quantity => Self::Quantity,
            CatalogUnit::Count => Self::Count,
            CatalogUnit::BrlPerSack => Self::BrlPerSc,
            CatalogUnit::BrlOrQuantity => Self::BrlOrQuantity,
        }
    }
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardParamData {
    AccountId,
    DueUntil,
    ProductId,
    Harvest,
    Season,
    Owner,
    Unit,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardMetricData {
    #[schema(example = "finance.account_balance")]
    id: &'static str,
    #[schema(example = "Saldo das contas")]
    name: &'static str,
    unit: DashboardCatalogUnitData,
    #[schema(value_type = Vec<DashboardParamData>)]
    params: Vec<&'static str>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardAccountOptionData {
    id: Uuid,
    #[schema(example = "Banco do Brasil")]
    name: String,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardCategoryKindData {
    Income,
    Expense,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCategoryOptionData {
    id: Uuid,
    #[schema(example = "Combustível")]
    name: String,
    kind: DashboardCategoryKindData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardProductOptionData {
    id: Uuid,
    #[schema(example = "Soja")]
    name: String,
    grain: bool,
    /// `null` for a product that is not grain.
    #[schema(required = true, example = "soybean")]
    crop: Option<String>,
    #[schema(example = "sc")]
    unit_label: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardHarvestOptionData {
    id: Uuid,
    #[schema(example = "Soja 2026/27")]
    name: String,
    #[schema(example = "soybean")]
    crop: String,
    /// `first`, `second` or `third`; `null` for a harvest with no type.
    #[schema(required = true, example = "first")]
    season: Option<String>,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    /// Its period contains today, in Brasília; several of a crop may be current.
    current: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCatalogData {
    metrics: Vec<DashboardMetricData>,
    charts: Vec<DashboardCatalogChartData>,
    categories: Vec<DashboardCategoryOptionData>,
    accounts: Vec<DashboardAccountOptionData>,
    products: Vec<DashboardProductOptionData>,
    harvests: Vec<DashboardHarvestOptionData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCatalogBody {
    data: DashboardCatalogData,
}

impl From<DashboardCatalog> for DashboardCatalogBody {
    fn from(catalog: DashboardCatalog) -> Self {
        let today = catalog.today;
        Self {
            data: DashboardCatalogData {
                metrics: catalog
                    .metrics
                    .into_iter()
                    .map(|metric| {
                        let definition = metric.definition();
                        DashboardMetricData {
                            id: metric.as_str(),
                            name: definition.name,
                            unit: definition.unit.into(),
                            params: metric.params().iter().map(|param| param.as_str()).collect(),
                        }
                    })
                    .collect(),
                charts: catalog.charts.into_iter().map(Into::into).collect(),
                categories: catalog
                    .categories
                    .into_iter()
                    .map(|category| DashboardCategoryOptionData {
                        id: category.id,
                        name: category.name,
                        kind: match category.kind {
                            CategoryKind::Income => DashboardCategoryKindData::Income,
                            CategoryKind::Expense => DashboardCategoryKindData::Expense,
                        },
                    })
                    .collect(),
                accounts: catalog
                    .accounts
                    .into_iter()
                    .map(|account| DashboardAccountOptionData {
                        id: account.id,
                        name: account.name,
                    })
                    .collect(),
                products: catalog
                    .products
                    .into_iter()
                    .map(|product| DashboardProductOptionData {
                        id: product.id,
                        name: product.name,
                        grain: product.crop.is_some(),
                        crop: product.crop,
                        unit_label: product.unit_label,
                    })
                    .collect(),
                harvests: catalog
                    .harvests
                    .into_iter()
                    .map(|harvest| DashboardHarvestOptionData {
                        id: harvest.id,
                        name: harvest.name,
                        crop: harvest.crop,
                        season: harvest.season,
                        starts_on: harvest.starts_on,
                        ends_on: harvest.ends_on,
                        current: (harvest.starts_on..=harvest.ends_on).contains(&today),
                    })
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DashboardVersionInput {
    /// The version read; 0 without a stored dashboard.
    #[schema(minimum = 0)]
    pub version: i32,
}
