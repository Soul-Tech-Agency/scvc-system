use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use super::data::{DashboardCardInput, DashboardCardValueData, DashboardGridData};
use crate::application::evaluation::card_value::CardValue;
use crate::application::evaluation::chart::{
    Bar, BarName, Chart, ChartValue, Column, Dates, Delay, Drawing, Drawn, Missing, Note, Rest,
    Series, SeriesKey, Total,
};
use crate::application::evaluation::history::Comparison;
use crate::application::layout_state::options_state;
use crate::application::usecases::dashboard::preview_chart::PreviewChartResponse;
use crate::enterprise::entities::chart_card::{CHART, ChartCard};
use crate::enterprise::value_objects::presentation::Grid;
use crate::enterprise::value_objects::ready_chart::{ChartId, Shape};

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardChartKindData {
    Chart,
}

/// Permanent ids.
#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardChartIdData {
    MoneyInAndOut,
    AccountBalanceByMonth,
    OpenByDueMonth,
    ExpensesByCategory,
    MoneyLeftByMonth,
    ExpectedCash,
    BalanceByAccount,
    OverdueByDelay,
    IncomeByCategory,
    ExpensesByMonth,
    CategoryByMonth,
    PaidBySupplier,
    ReceivableByClient,
    PayableBySupplier,
    PayableByCategory,
    GrainTradesByMonth,
    OwnStockByMonth,
    StockByProduct,
    GrainTradeValuesByMonth,
    GrainAveragePricesByMonth,
    BoardPriceByMonth,
    ThirdPartyStockByMonth,
    StockByHarvest,
    StockAtBoardPrice,
    FarmSalesByMonth,
    PurchasesByProducer,
    SalesByBuyer,
    ScaleMovementByMonth,
    GrainLossesByMonth,
    InputPurchasesByMonth,
    HarvestedByMonth,
    FieldCostPerHectare,
    WithdrawalsByMonth,
    FieldYieldPerHectare,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardChartPeriodData {
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
}

/// Only what the chart takes. The catalog says which are required; without `account_id` the chart is
/// of every account, and without an optional `harvest` of every harvest and of none.
#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardChartOptionsData {
    /// 6 or 12.
    #[schema(nullable = false, minimum = 6, maximum = 12, multiple_of = 6)]
    months: Option<i32>,
    #[schema(nullable = false)]
    period: Option<DashboardChartPeriodData>,
    #[schema(nullable = false)]
    account_id: Option<Uuid>,
    #[schema(nullable = false)]
    category_id: Option<Uuid>,
    #[schema(nullable = false)]
    product_id: Option<Uuid>,
    /// A harvest id; `current` is refused.
    #[schema(nullable = false)]
    harvest: Option<Uuid>,
    /// A crop, as in the catalog's products and harvests.
    #[schema(nullable = false)]
    crop: Option<String>,
}

#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardReadyChartInput {
    chart: DashboardChartIdData,
    options: DashboardChartOptionsData,
}

/// `grid`, `model`, `phone` and `width` as in a number card.
#[derive(ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub struct DashboardChartCardInput {
    id: Uuid,
    kind: DashboardChartKindData,
    #[schema(min_length = 1, max_length = 60)]
    title: String,
    #[schema(minimum = 1, maximum = 3)]
    width: i32,
    ready: DashboardReadyChartInput,
    #[schema(nullable = false)]
    grid: Option<DashboardGridData>,
    /// How the chart is drawn; the names are the screen's. `null` goes back to automatic.
    #[schema(pattern = "^[a-z_]{1,40}$")]
    model: Option<String>,
    /// The order on the phone.
    #[schema(nullable = false, minimum = 0, maximum = 999)]
    phone: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardReadyChartData {
    #[schema(value_type = DashboardChartIdData)]
    chart: &'static str,
    #[schema(value_type = DashboardChartOptionsData)]
    options: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartCardData {
    id: Uuid,
    #[schema(value_type = DashboardChartKindData)]
    kind: &'static str,
    #[schema(example = "Entradas e saídas por mês")]
    title: String,
    #[schema(minimum = 1, maximum = 3)]
    width: u8,
    ready: DashboardReadyChartData,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = DashboardGridData, required = false)]
    grid: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, pattern = "^[a-z_]{1,40}$")]
    model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, minimum = 0, maximum = 999)]
    phone: Option<u16>,
}

impl From<&ChartCard> for DashboardChartCardData {
    fn from(card: &ChartCard) -> Self {
        Self {
            id: card.id(),
            kind: CHART,
            title: card.title().to_string(),
            width: card.width(),
            ready: DashboardReadyChartData {
                chart: card.ready().id().as_str(),
                options: options_state(card.ready()),
            },
            grid: card.grid().map(Grid::state),
            model: card.model().map(str::to_string),
            phone: card.phone(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartNoteData {
    TransfersLeftOut,
    OneAccount,
    NotProfit,
    ExpectedCash,
    PayrollHidden,
    PayrollLeftOut,
    CardBillsLeftOut,
    GrainAndWithheldLeftOut,
    MoneyDatedAhead,
    OffsetsIncluded,
    OnlyPriced,
    TodaysShareholders,
    FarmOwnStock,
    CompanyStock,
}

impl From<Note> for DashboardChartNoteData {
    fn from(note: Note) -> Self {
        match note {
            Note::TransfersLeftOut => Self::TransfersLeftOut,
            Note::OneAccount => Self::OneAccount,
            Note::NotProfit => Self::NotProfit,
            Note::ExpectedCash => Self::ExpectedCash,
            Note::PayrollHidden => Self::PayrollHidden,
            Note::PayrollLeftOut => Self::PayrollLeftOut,
            Note::CardBillsLeftOut => Self::CardBillsLeftOut,
            Note::GrainAndWithheldLeftOut => Self::GrainAndWithheldLeftOut,
            Note::MoneyDatedAhead => Self::MoneyDatedAhead,
            Note::OffsetsIncluded => Self::OffsetsIncluded,
            Note::OnlyPriced => Self::OnlyPriced,
            Note::TodaysShareholders => Self::TodaysShareholders,
            Note::FarmOwnStock => Self::FarmOwnStock,
            Note::CompanyStock => Self::CompanyStock,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartNameCodeData {
    Personnel,
    NoPartner,
    RemovedPartner,
    NoHarvest,
    Hidden,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartNameTextData {
    text: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartNameByCodeData {
    code: DashboardChartNameCodeData,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum DashboardChartNameData {
    Text(DashboardChartNameTextData),
    Code(DashboardChartNameByCodeData),
}

impl From<&BarName> for DashboardChartNameData {
    fn from(name: &BarName) -> Self {
        let code = match name {
            BarName::Text(text) => {
                return Self::Text(DashboardChartNameTextData { text: text.clone() });
            }
            BarName::Personnel => DashboardChartNameCodeData::Personnel,
            BarName::NoPartner => DashboardChartNameCodeData::NoPartner,
            BarName::RemovedPartner => DashboardChartNameCodeData::RemovedPartner,
            BarName::NoHarvest => DashboardChartNameCodeData::NoHarvest,
            BarName::Hidden => DashboardChartNameCodeData::Hidden,
        };
        Self::Code(DashboardChartNameByCodeData { code })
    }
}

/// What the chart was saved with; `null` when not chosen.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct DashboardChartChosenData {
    #[schema(required = true)]
    product: Option<DashboardChartNameData>,
    #[schema(required = true)]
    harvest: Option<DashboardChartNameData>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartColumnKindData {
    Month,
    Overdue,
    Later,
    Late,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub enum DashboardChartDelayData {
    #[serde(rename = "30")]
    To30,
    #[serde(rename = "60")]
    To60,
    #[serde(rename = "90")]
    To90,
    #[serde(rename = "over_90")]
    Over90,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartColumnData {
    kind: DashboardChartColumnKindData,
    /// Only with `month`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, pattern = "^[0-9]{4}-[0-9]{2}$", example = "2026-11")]
    month: Option<String>,
    /// Only with `month`; `false` in `open_by_due_month` and `expected_cash`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    in_progress: Option<bool>,
    /// Only with `late`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    days: Option<DashboardChartDelayData>,
}

impl From<&Column> for DashboardChartColumnData {
    fn from(column: &Column) -> Self {
        let alone = |kind| Self {
            kind,
            month: None,
            in_progress: None,
            days: None,
        };
        match *column {
            Column::Month { month, in_progress } => Self {
                month: Some(month_text(month)),
                in_progress: Some(in_progress),
                ..alone(DashboardChartColumnKindData::Month)
            },
            Column::Overdue => alone(DashboardChartColumnKindData::Overdue),
            Column::Later => alone(DashboardChartColumnKindData::Later),
            Column::Late(delay) => Self {
                days: Some(match delay {
                    Delay::To30 => DashboardChartDelayData::To30,
                    Delay::To60 => DashboardChartDelayData::To60,
                    Delay::To90 => DashboardChartDelayData::To90,
                    Delay::Over90 => DashboardChartDelayData::Over90,
                }),
                ..alone(DashboardChartColumnKindData::Late)
            },
        }
    }
}

fn month_text(month: NaiveDate) -> String {
    format!("{:04}-{:02}", month.year(), month.month())
}

#[derive(ToSchema)]
#[serde(untagged)]
#[allow(dead_code)]
pub enum DashboardChartPreviewCardInput {
    Chart(DashboardChartCardInput),
    Card(DashboardCardInput),
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartSeriesKeyData {
    MoneyIn,
    MoneyOut,
    Balance,
    ToReceive,
    ToPay,
    Left,
    Expected,
    Expenses,
    Category,
    Value,
    Bought,
    Sold,
    Stock,
    Price,
    WeighedIn,
    WeighedOut,
    Lost,
    Inputs,
    Harvested,
    Withdrawn,
}

impl From<SeriesKey> for DashboardChartSeriesKeyData {
    fn from(key: SeriesKey) -> Self {
        match key {
            SeriesKey::MoneyIn => Self::MoneyIn,
            SeriesKey::MoneyOut => Self::MoneyOut,
            SeriesKey::Balance => Self::Balance,
            SeriesKey::ToReceive => Self::ToReceive,
            SeriesKey::ToPay => Self::ToPay,
            SeriesKey::Left => Self::Left,
            SeriesKey::Expected => Self::Expected,
            SeriesKey::Expenses => Self::Expenses,
            SeriesKey::Category => Self::Category,
            SeriesKey::Value => Self::Value,
            SeriesKey::Bought => Self::Bought,
            SeriesKey::Sold => Self::Sold,
            SeriesKey::Stock => Self::Stock,
            SeriesKey::Price => Self::Price,
            SeriesKey::WeighedIn => Self::WeighedIn,
            SeriesKey::WeighedOut => Self::WeighedOut,
            SeriesKey::Lost => Self::Lost,
            SeriesKey::Inputs => Self::Inputs,
            SeriesKey::Harvested => Self::Harvested,
            SeriesKey::Withdrawn => Self::Withdrawn,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartMissingData {
    NoAccount,
    NoPricedPurchase,
    NoPricedSale,
    NoBoardPrice,
    DivisionByZero,
    TooLarge,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartPointData {
    /// A decimal string, rounded once. Zero is a value; `null` comes with `reason`.
    #[schema(required = true, example = "120000.00")]
    value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    reason: Option<DashboardChartMissingData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartSeriesData {
    #[schema(required = true)]
    key: Option<DashboardChartSeriesKeyData>,
    /// The member's own name; `null` in a ready-made chart.
    #[schema(required = true)]
    label: Option<String>,
    /// One per column, in order.
    points: Vec<DashboardChartPointData>,
}

impl From<&Series> for DashboardChartSeriesData {
    fn from(series: &Series) -> Self {
        let point = |point: &Result<String, Missing>| match point {
            Ok(value) => DashboardChartPointData {
                value: Some(value.clone()),
                reason: None,
            },
            Err(missing) => DashboardChartPointData {
                value: None,
                reason: Some(match missing {
                    Missing::NoAccount => DashboardChartMissingData::NoAccount,
                    Missing::NoPricedPurchase => DashboardChartMissingData::NoPricedPurchase,
                    Missing::NoPricedSale => DashboardChartMissingData::NoPricedSale,
                    Missing::NoBoardPrice => DashboardChartMissingData::NoBoardPrice,
                    Missing::DivisionByZero => DashboardChartMissingData::DivisionByZero,
                    Missing::TooLarge => DashboardChartMissingData::TooLarge,
                }),
            },
        };
        Self {
            key: Some(series.key.into()),
            label: None,
            points: series.points.iter().map(point).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartDatesData {
    from: NaiveDate,
    to: NaiveDate,
}

impl From<Dates> for DashboardChartDatesData {
    fn from(dates: Dates) -> Self {
        Self {
            from: dates.from,
            to: dates.to,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartBarData {
    /// The id, `personnel`, `no_partner`, or `no_harvest`.
    key: String,
    name: DashboardChartNameData,
    #[schema(example = "45000.00")]
    value: String,
}

impl From<&Bar> for DashboardChartBarData {
    fn from(bar: &Bar) -> Self {
        Self {
            key: bar.key.clone(),
            name: (&bar.name).into(),
            value: bar.value.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartRestData {
    count: usize,
    value: String,
}

impl From<&Rest> for DashboardChartRestData {
    fn from(rest: &Rest) -> Self {
        Self {
            count: rest.count,
            value: rest.value.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartTotalKindData {
    All,
    WithoutPersonnel,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartTotalData {
    kind: DashboardChartTotalKindData,
    value: String,
}

impl From<&Total> for DashboardChartTotalData {
    fn from(total: &Total) -> Self {
        Self {
            kind: if total.without_personnel {
                DashboardChartTotalKindData::WithoutPersonnel
            } else {
                DashboardChartTotalKindData::All
            },
            value: total.value.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardColumnsShapeData {
    Columns,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardBarsShapeData {
    Bars,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardColumnsChartData {
    /// How much of what is drawn was paid or received by encontro de contas, as a figure.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, required = false)]
    encontro_amount: Option<String>,
    shape: DashboardColumnsShapeData,
    empty: bool,
    notes: Vec<DashboardChartNoteData>,
    chosen: DashboardChartChosenData,
    columns: Vec<DashboardChartColumnData>,
    #[schema(min_items = 1, max_items = 3)]
    series: Vec<DashboardChartSeriesData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardBarsChartData {
    /// How much of what is drawn was paid or received by encontro de contas, as a figure.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false, required = false)]
    encontro_amount: Option<String>,
    shape: DashboardBarsShapeData,
    empty: bool,
    notes: Vec<DashboardChartNoteData>,
    chosen: DashboardChartChosenData,
    /// The dates read; `null` where the chart is about now.
    #[schema(required = true)]
    period: Option<DashboardChartDatesData>,
    /// In drawing order.
    #[schema(max_items = 8)]
    bars: Vec<DashboardChartBarData>,
    #[schema(required = true)]
    rest: Option<DashboardChartRestData>,
    #[schema(required = true)]
    total: Option<DashboardChartTotalData>,
    /// Bars not drawn where they do not add up.
    left_out: usize,
    /// The products with stock and no price on the lousa, in no bar and not in the total. They
    /// come also with `empty`, and are still to be listed.
    without_price: Vec<DashboardChartNameData>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum DashboardChartData {
    Columns(DashboardColumnsChartData),
    Bars(DashboardBarsChartData),
}

impl From<&Chart> for DashboardChartData {
    fn from(chart: &Chart) -> Self {
        let empty = chart.empty;
        let encontro_amount = chart.encontro.clone();
        let notes = chart.notes.iter().copied().map(Into::into).collect();
        let chosen = DashboardChartChosenData {
            product: chart.chosen.product.as_ref().map(Into::into),
            harvest: chart.chosen.harvest.as_ref().map(Into::into),
        };
        match &chart.drawing {
            Drawing::Columns { columns, series } => Self::Columns(DashboardColumnsChartData {
                shape: DashboardColumnsShapeData::Columns,
                encontro_amount,
                empty,
                notes,
                chosen,
                columns: columns.iter().map(Into::into).collect(),
                series: series.iter().map(Into::into).collect(),
            }),
            Drawing::Bars {
                period,
                bars,
                rest,
                total,
                left_out,
                without_price,
            } => Self::Bars(DashboardBarsChartData {
                shape: DashboardBarsShapeData::Bars,
                encontro_amount,
                empty,
                notes,
                chosen,
                period: period.map(Into::into),
                bars: bars.iter().map(Into::into).collect(),
                rest: rest.as_ref().map(Into::into),
                total: total.as_ref().map(Into::into),
                left_out: *left_out,
                without_price: without_price.iter().map(Into::into).collect(),
            }),
        }
    }
}

/// The end of last month, in the card's format.
#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardLastMonthData {
    #[schema(example = "2026-10", pattern = "^[0-9]{4}-[0-9]{2}$")]
    month: String,
    #[schema(example = "110000.00")]
    value: String,
    /// Today's value less this one, subtracted exactly and rounded once.
    #[schema(example = "10000.00")]
    difference: String,
}

impl From<&Comparison> for DashboardLastMonthData {
    fn from(comparison: &Comparison) -> Self {
        Self {
            month: month_text(comparison.month),
            value: comparison.value.clone(),
            difference: comparison.difference.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartValueData {
    #[serde(flatten)]
    value: DashboardCardValueData,
    /// `null` in any state but `ok`.
    #[schema(required = true)]
    chart: Option<DashboardChartData>,
    /// Only of a number card; `null` when the end of last month has no value.
    #[schema(required = true)]
    comparison: Option<DashboardLastMonthData>,
}

impl From<&ChartValue> for DashboardChartValueData {
    fn from(value: &ChartValue) -> Self {
        match &value.drawn {
            Ok(Drawn::Chart(chart)) => Self {
                value: DashboardCardValueData::of_chart(value.id, chart.unit),
                chart: Some(chart.as_ref().into()),
                comparison: None,
            },
            Ok(Drawn::History(history)) => Self {
                value: (&history.today).into(),
                chart: Some((&history.chart).into()),
                comparison: history.comparison.as_ref().map(Into::into),
            },
            Err(state) => Self {
                value: (&CardValue {
                    id: value.id,
                    state: state.clone(),
                    harvests: Vec::new(),
                    payroll_hidden: false,
                    by_value_left_out: false,
                })
                    .into(),
                chart: None,
                comparison: None,
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartMeta {
    /// The layout's version when the chart was read.
    #[schema(minimum = 0)]
    version: i32,
    evaluated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartValueBody {
    data: DashboardChartValueData,
    meta: DashboardChartMeta,
}

impl From<&PreviewChartResponse> for DashboardChartValueBody {
    fn from(response: &PreviewChartResponse) -> Self {
        Self {
            data: (&response.data).into(),
            meta: DashboardChartMeta {
                version: response.version,
                evaluated_at: response.evaluated_at,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DashboardChartShapeData {
    Columns,
    Bars,
}

#[derive(ToSchema)]
#[schema(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum DashboardChartOptionNameData {
    Months,
    Period,
    AccountId,
    CategoryId,
    ProductId,
    Harvest,
    Crop,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardChartOptionData {
    #[schema(value_type = DashboardChartOptionNameData)]
    name: &'static str,
    required: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DashboardCatalogChartData {
    #[schema(value_type = DashboardChartIdData)]
    id: &'static str,
    shape: DashboardChartShapeData,
    options: Vec<DashboardChartOptionData>,
    customizable: bool,
}

impl From<ChartId> for DashboardCatalogChartData {
    fn from(chart: ChartId) -> Self {
        Self {
            id: chart.as_str(),
            shape: match chart.shape() {
                Shape::Columns => DashboardChartShapeData::Columns,
                Shape::Bars => DashboardChartShapeData::Bars,
            },
            options: chart
                .options()
                .iter()
                .map(|option| DashboardChartOptionData {
                    name: option.as_str(),
                    required: chart.requires(*option),
                })
                .collect(),
            customizable: false,
        }
    }
}
