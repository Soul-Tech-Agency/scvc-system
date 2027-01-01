use shared_kernel::DomainError;
use shared_kernel::value_objects::CompanyKind;
use uuid::Uuid;

use super::card_field::OptionField;
use super::crop::Crop;
use super::formula::invalid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartId {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Columns,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartOption {
    Months,
    Period,
    AccountId,
    CategoryId,
    ProductId,
    Harvest,
    Crop,
}

impl ChartOption {
    const ALL: &'static [ChartOption] = &[
        Self::Months,
        Self::Period,
        Self::AccountId,
        Self::CategoryId,
        Self::ProductId,
        Self::Harvest,
        Self::Crop,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Months => "months",
            Self::Period => "period",
            Self::AccountId => "account_id",
            Self::CategoryId => "category_id",
            Self::ProductId => "product_id",
            Self::Harvest => "harvest",
            Self::Crop => "crop",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|option| option.as_str() == text)
    }
}

impl ChartId {
    pub const ALL: &'static [ChartId] = &[
        Self::MoneyInAndOut,
        Self::AccountBalanceByMonth,
        Self::OpenByDueMonth,
        Self::ExpensesByCategory,
        Self::MoneyLeftByMonth,
        Self::ExpectedCash,
        Self::BalanceByAccount,
        Self::OverdueByDelay,
        Self::IncomeByCategory,
        Self::ExpensesByMonth,
        Self::CategoryByMonth,
        Self::PaidBySupplier,
        Self::ReceivableByClient,
        Self::PayableBySupplier,
        Self::PayableByCategory,
        Self::GrainTradesByMonth,
        Self::OwnStockByMonth,
        Self::StockByProduct,
        Self::GrainTradeValuesByMonth,
        Self::GrainAveragePricesByMonth,
        Self::BoardPriceByMonth,
        Self::ThirdPartyStockByMonth,
        Self::StockByHarvest,
        Self::StockAtBoardPrice,
        Self::FarmSalesByMonth,
        Self::PurchasesByProducer,
        Self::SalesByBuyer,
        Self::ScaleMovementByMonth,
        Self::GrainLossesByMonth,
        Self::InputPurchasesByMonth,
        Self::HarvestedByMonth,
        Self::FieldCostPerHectare,
        Self::WithdrawalsByMonth,
        Self::FieldYieldPerHectare,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MoneyInAndOut => "money_in_and_out",
            Self::AccountBalanceByMonth => "account_balance_by_month",
            Self::OpenByDueMonth => "open_by_due_month",
            Self::ExpensesByCategory => "expenses_by_category",
            Self::MoneyLeftByMonth => "money_left_by_month",
            Self::ExpectedCash => "expected_cash",
            Self::BalanceByAccount => "balance_by_account",
            Self::OverdueByDelay => "overdue_by_delay",
            Self::IncomeByCategory => "income_by_category",
            Self::ExpensesByMonth => "expenses_by_month",
            Self::CategoryByMonth => "category_by_month",
            Self::PaidBySupplier => "paid_by_supplier",
            Self::ReceivableByClient => "receivable_by_client",
            Self::PayableBySupplier => "payable_by_supplier",
            Self::PayableByCategory => "payable_by_category",
            Self::GrainTradesByMonth => "grain_trades_by_month",
            Self::OwnStockByMonth => "own_stock_by_month",
            Self::StockByProduct => "stock_by_product",
            Self::GrainTradeValuesByMonth => "grain_trade_values_by_month",
            Self::GrainAveragePricesByMonth => "grain_average_prices_by_month",
            Self::BoardPriceByMonth => "board_price_by_month",
            Self::ThirdPartyStockByMonth => "third_party_stock_by_month",
            Self::StockByHarvest => "stock_by_harvest",
            Self::StockAtBoardPrice => "stock_at_board_price",
            Self::FarmSalesByMonth => "farm_sales_by_month",
            Self::PurchasesByProducer => "purchases_by_producer",
            Self::SalesByBuyer => "sales_by_buyer",
            Self::ScaleMovementByMonth => "scale_movement_by_month",
            Self::GrainLossesByMonth => "grain_losses_by_month",
            Self::InputPurchasesByMonth => "input_purchases_by_month",
            Self::HarvestedByMonth => "harvested_by_month",
            Self::FieldCostPerHectare => "field_cost_per_hectare",
            Self::WithdrawalsByMonth => "withdrawals_by_month",
            Self::FieldYieldPerHectare => "field_yield_per_hectare",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|chart| chart.as_str() == text)
    }

    pub fn shape(self) -> Shape {
        match self {
            Self::ExpensesByCategory
            | Self::BalanceByAccount
            | Self::IncomeByCategory
            | Self::PaidBySupplier
            | Self::ReceivableByClient
            | Self::PayableBySupplier
            | Self::PayableByCategory
            | Self::StockByProduct
            | Self::StockByHarvest
            | Self::StockAtBoardPrice
            | Self::PurchasesByProducer
            | Self::SalesByBuyer
            | Self::FieldCostPerHectare
            | Self::FieldYieldPerHectare => Shape::Bars,
            _ => Shape::Columns,
        }
    }

    pub fn options(self) -> &'static [ChartOption] {
        use ChartOption::{AccountId, CategoryId, Crop, Harvest, Months, Period, ProductId};
        match self {
            Self::MoneyInAndOut | Self::AccountBalanceByMonth | Self::MoneyLeftByMonth => {
                &[Months, AccountId]
            }
            Self::ExpensesByCategory | Self::IncomeByCategory | Self::PaidBySupplier => &[Period],
            Self::ExpensesByMonth | Self::InputPurchasesByMonth => &[Months],
            Self::CategoryByMonth => &[CategoryId, Months],
            Self::OpenByDueMonth
            | Self::ExpectedCash
            | Self::BalanceByAccount
            | Self::OverdueByDelay
            | Self::ReceivableByClient
            | Self::PayableBySupplier
            | Self::PayableByCategory
            | Self::StockByProduct
            | Self::StockAtBoardPrice => &[],
            Self::GrainTradesByMonth
            | Self::OwnStockByMonth
            | Self::GrainTradeValuesByMonth
            | Self::GrainAveragePricesByMonth
            | Self::ThirdPartyStockByMonth
            | Self::FarmSalesByMonth
            | Self::GrainLossesByMonth
            | Self::WithdrawalsByMonth => &[ProductId, Harvest, Months],
            Self::PurchasesByProducer | Self::SalesByBuyer => &[ProductId, Period],
            Self::BoardPriceByMonth | Self::ScaleMovementByMonth => &[ProductId, Months],
            Self::StockByHarvest => &[ProductId],
            Self::HarvestedByMonth => &[Crop, Harvest, Months],
            Self::FieldCostPerHectare | Self::FieldYieldPerHectare => &[Harvest],
        }
    }
}

impl ChartId {
    pub fn requires(self, option: ChartOption) -> bool {
        match option {
            ChartOption::Harvest => {
                matches!(self, Self::FieldCostPerHectare | Self::FieldYieldPerHectare)
            }
            ChartOption::AccountId => false,
            _ => self.options().contains(&option),
        }
    }

    pub fn served_to(self, kind: CompanyKind) -> bool {
        match self {
            Self::GrainTradesByMonth
            | Self::GrainTradeValuesByMonth
            | Self::GrainAveragePricesByMonth
            | Self::BoardPriceByMonth
            | Self::ThirdPartyStockByMonth
            | Self::StockAtBoardPrice
            | Self::PurchasesByProducer
            | Self::ScaleMovementByMonth
            | Self::WithdrawalsByMonth => kind == CompanyKind::GrainMerchant,
            Self::FarmSalesByMonth
            | Self::HarvestedByMonth
            | Self::FieldCostPerHectare
            | Self::FieldYieldPerHectare => kind == CompanyKind::Farm,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Months {
    Six,
    Twelve,
}

impl Months {
    pub fn count(self) -> u32 {
        match self {
            Self::Six => 6,
            Self::Twelve => 12,
        }
    }

    pub fn of(count: u64) -> Option<Self> {
        [Self::Six, Self::Twelve]
            .into_iter()
            .find(|months| u64::from(months.count()) == count)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartPeriod {
    ThisMonth,
    LastMonth,
    ThisYear,
    LastYear,
}

impl ChartPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ThisMonth => "this_month",
            Self::LastMonth => "last_month",
            Self::ThisYear => "this_year",
            Self::LastYear => "last_year",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::ThisMonth,
            Self::LastMonth,
            Self::ThisYear,
            Self::LastYear,
        ]
        .into_iter()
        .find(|period| period.as_str() == text)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChartOptions {
    pub months: Option<Months>,
    pub period: Option<ChartPeriod>,
    pub account_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
    pub harvest: Option<Uuid>,
    pub crop: Option<Crop>,
}

/// One product, in every harvest and sem safra unless one is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrainMonths {
    pub product_id: Uuid,
    pub harvest: Option<Uuid>,
    pub months: Months,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyChart {
    MoneyInAndOut {
        months: Months,
        account_id: Option<Uuid>,
    },
    AccountBalanceByMonth {
        months: Months,
        account_id: Option<Uuid>,
    },
    OpenByDueMonth,
    ExpensesByCategory {
        period: ChartPeriod,
    },
    MoneyLeftByMonth {
        months: Months,
        account_id: Option<Uuid>,
    },
    ExpectedCash,
    BalanceByAccount,
    OverdueByDelay,
    IncomeByCategory {
        period: ChartPeriod,
    },
    ExpensesByMonth {
        months: Months,
    },
    CategoryByMonth {
        months: Months,
        category_id: Uuid,
    },
    PaidBySupplier {
        period: ChartPeriod,
    },
    ReceivableByClient,
    PayableBySupplier,
    PayableByCategory,
    GrainTradesByMonth(GrainMonths),
    OwnStockByMonth(GrainMonths),
    StockByProduct,
    GrainTradeValuesByMonth(GrainMonths),
    GrainAveragePricesByMonth(GrainMonths),
    BoardPriceByMonth {
        months: Months,
        product_id: Uuid,
    },
    ThirdPartyStockByMonth(GrainMonths),
    StockByHarvest {
        product_id: Uuid,
    },
    StockAtBoardPrice,
    FarmSalesByMonth(GrainMonths),
    PurchasesByProducer {
        product_id: Uuid,
        period: ChartPeriod,
    },
    SalesByBuyer {
        product_id: Uuid,
        period: ChartPeriod,
    },
    ScaleMovementByMonth {
        months: Months,
        product_id: Uuid,
    },
    GrainLossesByMonth(GrainMonths),
    InputPurchasesByMonth {
        months: Months,
    },
    HarvestedByMonth {
        crop: Crop,
        harvest: Option<Uuid>,
        months: Months,
    },
    FieldCostPerHectare {
        harvest: Uuid,
    },
    WithdrawalsByMonth(GrainMonths),
    FieldYieldPerHectare {
        harvest: Uuid,
    },
}

impl ReadyChart {
    pub fn new(
        chart: ChartId,
        options: ChartOptions,
        field: OptionField,
    ) -> Result<Self, DomainError> {
        let months = || {
            options
                .months
                .ok_or_else(|| invalid(field.months, "Escolha 6 ou 12 meses."))
        };
        let period = || {
            options
                .period
                .ok_or_else(|| invalid(field.period, "Escolha o período."))
        };
        let account_id = options.account_id;
        let product = || {
            options
                .product_id
                .ok_or_else(|| invalid(field.product_id, "Escolha o produto."))
        };
        let grain = || -> Result<GrainMonths, DomainError> {
            Ok(GrainMonths {
                product_id: product()?,
                harvest: options.harvest,
                months: months()?,
            })
        };
        let harvest = || {
            options
                .harvest
                .ok_or_else(|| invalid(field.harvest, "Escolha a safra."))
        };
        Ok(match chart {
            ChartId::MoneyInAndOut => Self::MoneyInAndOut {
                months: months()?,
                account_id,
            },
            ChartId::AccountBalanceByMonth => Self::AccountBalanceByMonth {
                months: months()?,
                account_id,
            },
            ChartId::OpenByDueMonth => Self::OpenByDueMonth,
            ChartId::ExpensesByCategory => Self::ExpensesByCategory { period: period()? },
            ChartId::MoneyLeftByMonth => Self::MoneyLeftByMonth {
                months: months()?,
                account_id,
            },
            ChartId::ExpectedCash => Self::ExpectedCash,
            ChartId::BalanceByAccount => Self::BalanceByAccount,
            ChartId::OverdueByDelay => Self::OverdueByDelay,
            ChartId::IncomeByCategory => Self::IncomeByCategory { period: period()? },
            ChartId::ExpensesByMonth => Self::ExpensesByMonth { months: months()? },
            ChartId::CategoryByMonth => Self::CategoryByMonth {
                category_id: options
                    .category_id
                    .ok_or_else(|| invalid(field.category_id, "Escolha a categoria."))?,
                months: months()?,
            },
            ChartId::PaidBySupplier => Self::PaidBySupplier { period: period()? },
            ChartId::ReceivableByClient => Self::ReceivableByClient,
            ChartId::PayableBySupplier => Self::PayableBySupplier,
            ChartId::PayableByCategory => Self::PayableByCategory,
            ChartId::GrainTradesByMonth => Self::GrainTradesByMonth(grain()?),
            ChartId::OwnStockByMonth => Self::OwnStockByMonth(grain()?),
            ChartId::GrainTradeValuesByMonth => Self::GrainTradeValuesByMonth(grain()?),
            ChartId::GrainAveragePricesByMonth => Self::GrainAveragePricesByMonth(grain()?),
            ChartId::ThirdPartyStockByMonth => Self::ThirdPartyStockByMonth(grain()?),
            ChartId::FarmSalesByMonth => Self::FarmSalesByMonth(grain()?),
            ChartId::StockByProduct => Self::StockByProduct,
            ChartId::BoardPriceByMonth => Self::BoardPriceByMonth {
                product_id: product()?,
                months: months()?,
            },
            ChartId::StockByHarvest => Self::StockByHarvest {
                product_id: product()?,
            },
            ChartId::StockAtBoardPrice => Self::StockAtBoardPrice,
            ChartId::PurchasesByProducer => Self::PurchasesByProducer {
                product_id: product()?,
                period: period()?,
            },
            ChartId::SalesByBuyer => Self::SalesByBuyer {
                product_id: product()?,
                period: period()?,
            },
            ChartId::ScaleMovementByMonth => Self::ScaleMovementByMonth {
                product_id: product()?,
                months: months()?,
            },
            ChartId::GrainLossesByMonth => Self::GrainLossesByMonth(grain()?),
            ChartId::InputPurchasesByMonth => Self::InputPurchasesByMonth { months: months()? },
            ChartId::HarvestedByMonth => Self::HarvestedByMonth {
                crop: options
                    .crop
                    .ok_or_else(|| invalid(field.crop, "Escolha a cultura."))?,
                harvest: options.harvest,
                months: months()?,
            },
            ChartId::FieldCostPerHectare => Self::FieldCostPerHectare {
                harvest: harvest()?,
            },
            ChartId::WithdrawalsByMonth => Self::WithdrawalsByMonth(grain()?),
            ChartId::FieldYieldPerHectare => Self::FieldYieldPerHectare {
                harvest: harvest()?,
            },
        })
    }

    pub fn id(&self) -> ChartId {
        match self {
            Self::MoneyInAndOut { .. } => ChartId::MoneyInAndOut,
            Self::AccountBalanceByMonth { .. } => ChartId::AccountBalanceByMonth,
            Self::OpenByDueMonth => ChartId::OpenByDueMonth,
            Self::ExpensesByCategory { .. } => ChartId::ExpensesByCategory,
            Self::MoneyLeftByMonth { .. } => ChartId::MoneyLeftByMonth,
            Self::ExpectedCash => ChartId::ExpectedCash,
            Self::BalanceByAccount => ChartId::BalanceByAccount,
            Self::OverdueByDelay => ChartId::OverdueByDelay,
            Self::IncomeByCategory { .. } => ChartId::IncomeByCategory,
            Self::ExpensesByMonth { .. } => ChartId::ExpensesByMonth,
            Self::CategoryByMonth { .. } => ChartId::CategoryByMonth,
            Self::PaidBySupplier { .. } => ChartId::PaidBySupplier,
            Self::ReceivableByClient => ChartId::ReceivableByClient,
            Self::PayableBySupplier => ChartId::PayableBySupplier,
            Self::PayableByCategory => ChartId::PayableByCategory,
            Self::GrainTradesByMonth(_) => ChartId::GrainTradesByMonth,
            Self::OwnStockByMonth(_) => ChartId::OwnStockByMonth,
            Self::StockByProduct => ChartId::StockByProduct,
            Self::GrainTradeValuesByMonth(_) => ChartId::GrainTradeValuesByMonth,
            Self::GrainAveragePricesByMonth(_) => ChartId::GrainAveragePricesByMonth,
            Self::BoardPriceByMonth { .. } => ChartId::BoardPriceByMonth,
            Self::ThirdPartyStockByMonth(_) => ChartId::ThirdPartyStockByMonth,
            Self::StockByHarvest { .. } => ChartId::StockByHarvest,
            Self::StockAtBoardPrice => ChartId::StockAtBoardPrice,
            Self::FarmSalesByMonth(_) => ChartId::FarmSalesByMonth,
            Self::PurchasesByProducer { .. } => ChartId::PurchasesByProducer,
            Self::SalesByBuyer { .. } => ChartId::SalesByBuyer,
            Self::ScaleMovementByMonth { .. } => ChartId::ScaleMovementByMonth,
            Self::GrainLossesByMonth(_) => ChartId::GrainLossesByMonth,
            Self::InputPurchasesByMonth { .. } => ChartId::InputPurchasesByMonth,
            Self::HarvestedByMonth { .. } => ChartId::HarvestedByMonth,
            Self::FieldCostPerHectare { .. } => ChartId::FieldCostPerHectare,
            Self::WithdrawalsByMonth(_) => ChartId::WithdrawalsByMonth,
            Self::FieldYieldPerHectare { .. } => ChartId::FieldYieldPerHectare,
        }
    }

    pub fn options(&self) -> ChartOptions {
        let mut options = ChartOptions::default();
        match *self {
            Self::MoneyInAndOut { months, account_id }
            | Self::AccountBalanceByMonth { months, account_id }
            | Self::MoneyLeftByMonth { months, account_id } => {
                options.months = Some(months);
                options.account_id = account_id;
            }
            Self::ExpensesByCategory { period }
            | Self::IncomeByCategory { period }
            | Self::PaidBySupplier { period } => {
                options.period = Some(period);
            }
            Self::ExpensesByMonth { months } | Self::InputPurchasesByMonth { months } => {
                options.months = Some(months)
            }
            Self::CategoryByMonth {
                months,
                category_id,
            } => {
                options.months = Some(months);
                options.category_id = Some(category_id);
            }
            Self::OpenByDueMonth
            | Self::ExpectedCash
            | Self::BalanceByAccount
            | Self::OverdueByDelay
            | Self::ReceivableByClient
            | Self::PayableBySupplier
            | Self::PayableByCategory
            | Self::StockByProduct
            | Self::StockAtBoardPrice => {}
            Self::GrainTradesByMonth(grain)
            | Self::OwnStockByMonth(grain)
            | Self::GrainTradeValuesByMonth(grain)
            | Self::GrainAveragePricesByMonth(grain)
            | Self::ThirdPartyStockByMonth(grain)
            | Self::FarmSalesByMonth(grain)
            | Self::GrainLossesByMonth(grain)
            | Self::WithdrawalsByMonth(grain) => {
                options.product_id = Some(grain.product_id);
                options.harvest = grain.harvest;
                options.months = Some(grain.months);
            }
            Self::BoardPriceByMonth { months, product_id }
            | Self::ScaleMovementByMonth { months, product_id } => {
                options.product_id = Some(product_id);
                options.months = Some(months);
            }
            Self::StockByHarvest { product_id } => options.product_id = Some(product_id),
            Self::HarvestedByMonth {
                crop,
                harvest,
                months,
            } => {
                options.crop = Some(crop);
                options.harvest = harvest;
                options.months = Some(months);
            }
            Self::FieldCostPerHectare { harvest } | Self::FieldYieldPerHectare { harvest } => {
                options.harvest = Some(harvest)
            }
            Self::PurchasesByProducer { product_id, period }
            | Self::SalesByBuyer { product_id, period } => {
                options.product_id = Some(product_id);
                options.period = Some(period);
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::card_field::CardField;

    #[test]
    fn the_ids_and_the_options_are_read_back_by_their_names() {
        assert_eq!(ChartId::ALL.len(), 34);
        for chart in ChartId::ALL {
            assert_eq!(ChartId::parse(chart.as_str()), Some(*chart));
        }
        for option in ChartOption::ALL {
            assert_eq!(ChartOption::parse(option.as_str()), Some(*option));
        }
        assert_eq!(ChartId::parse("rain_by_month"), None);
        assert_eq!(ChartOption::parse("series"), None);
    }

    #[test]
    fn a_chart_keeps_its_options_and_asks_for_the_required_ones() {
        let field = CardField::at(3).options;
        let given = ChartOptions {
            months: Some(Months::Twelve),
            period: Some(ChartPeriod::ThisYear),
            account_id: Some(Uuid::now_v7()),
            category_id: Some(Uuid::now_v7()),
            product_id: Some(Uuid::now_v7()),
            harvest: Some(Uuid::now_v7()),
            crop: Crop::parse("soybean"),
        };
        for chart in ChartId::ALL {
            let takes = |option| chart.options().contains(&option);
            let ready = ReadyChart::new(*chart, given, field).unwrap();
            assert_eq!(ready.id(), *chart);
            assert_eq!(
                ready.options(),
                ChartOptions {
                    months: given.months.filter(|_| takes(ChartOption::Months)),
                    period: given.period.filter(|_| takes(ChartOption::Period)),
                    account_id: given.account_id.filter(|_| takes(ChartOption::AccountId)),
                    category_id: given.category_id.filter(|_| takes(ChartOption::CategoryId)),
                    product_id: given.product_id.filter(|_| takes(ChartOption::ProductId)),
                    harvest: given.harvest.filter(|_| takes(ChartOption::Harvest)),
                    crop: given.crop.filter(|_| takes(ChartOption::Crop)),
                }
            );
            let first_required = chart
                .options()
                .iter()
                .find(|option| chart.requires(**option))
                .map(|option| format!("cards/3/ready/options/{}", option.as_str()));
            let refused = ReadyChart::new(*chart, ChartOptions::default(), field)
                .err()
                .map(|error| match error {
                    DomainError::Invalid { field, .. } => field.to_string(),
                    other => format!("{other:?}"),
                });
            assert_eq!(refused, first_required, "{chart:?}");
        }
    }

    #[test]
    fn each_kind_has_the_grain_charts_of_its_own_business() {
        let only = |kind, other| -> Vec<&str> {
            ChartId::ALL
                .iter()
                .filter(|chart| chart.served_to(kind) && !chart.served_to(other))
                .map(|chart| chart.as_str())
                .collect()
        };

        assert_eq!(
            only(CompanyKind::GrainMerchant, CompanyKind::Farm),
            [
                "grain_trades_by_month",
                "grain_trade_values_by_month",
                "grain_average_prices_by_month",
                "board_price_by_month",
                "third_party_stock_by_month",
                "stock_at_board_price",
                "purchases_by_producer",
                "scale_movement_by_month",
                "withdrawals_by_month",
            ]
        );
        assert_eq!(
            only(CompanyKind::Farm, CompanyKind::GrainMerchant),
            [
                "farm_sales_by_month",
                "harvested_by_month",
                "field_cost_per_hectare",
                "field_yield_per_hectare"
            ]
        );
    }
}
