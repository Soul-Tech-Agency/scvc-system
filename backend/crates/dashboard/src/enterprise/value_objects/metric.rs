use shared_kernel::value_objects::CompanyKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Param {
    AccountId,
    DueUntil,
    ProductId,
    Harvest,
    Season,
    Owner,
    Unit,
    CategoryId,
}

impl Param {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AccountId => "account_id",
            Self::DueUntil => "due_until",
            Self::ProductId => "product_id",
            Self::Harvest => "harvest",
            Self::Season => "season",
            Self::Owner => "owner",
            Self::Unit => "unit",
            Self::CategoryId => "category_id",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    AccountBalance,
    ReceivableOpen,
    PayableOpen,
    ReceivableOverdue,
    PayableOverdue,
    CardsOwed,
    Stock,
    NegativeCount,
    ContractsToDeliver,
    ContractsToReceive,
    UnsignedContracts,
    PositionBought,
    PositionSold,
    PositionUncovered,
    AveragePurchasePrice,
    AverageSalePrice,
    ReceivingCapacity,
    BoardPrice,
    MoneyIn,
    MoneyOut,
    ExpensesWithoutPersonnel,
    ExpensesWithPersonnel,
    CategoryAmount,
    GrainBought,
    GrainSold,
    GrainBoughtValue,
    GrainSoldValue,
    MonthPurchasePrice,
    MonthSalePrice,
}

const BY_HARVEST: &[Param] = &[Param::ProductId, Param::Harvest, Param::Season];

impl Metric {
    pub const ALL: &'static [Metric] = &[
        Self::AccountBalance,
        Self::ReceivableOpen,
        Self::PayableOpen,
        Self::ReceivableOverdue,
        Self::PayableOverdue,
        Self::CardsOwed,
        Self::Stock,
        Self::NegativeCount,
        Self::ContractsToDeliver,
        Self::ContractsToReceive,
        Self::UnsignedContracts,
        Self::PositionBought,
        Self::PositionSold,
        Self::PositionUncovered,
        Self::AveragePurchasePrice,
        Self::AverageSalePrice,
        Self::ReceivingCapacity,
        Self::BoardPrice,
        Self::MoneyIn,
        Self::MoneyOut,
        Self::ExpensesWithoutPersonnel,
        Self::ExpensesWithPersonnel,
        Self::CategoryAmount,
        Self::GrainBought,
        Self::GrainSold,
        Self::GrainBoughtValue,
        Self::GrainSoldValue,
        Self::MonthPurchasePrice,
        Self::MonthSalePrice,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AccountBalance => "finance.account_balance",
            Self::ReceivableOpen => "finance.receivable_open",
            Self::PayableOpen => "finance.payable_open",
            Self::ReceivableOverdue => "finance.receivable_overdue",
            Self::PayableOverdue => "finance.payable_overdue",
            Self::CardsOwed => "finance.cards_owed",
            Self::Stock => "inventory.stock",
            Self::NegativeCount => "inventory.negative_count",
            Self::ContractsToDeliver => "finance.contracts_to_deliver",
            Self::ContractsToReceive => "finance.contracts_to_receive",
            Self::UnsignedContracts => "finance.unsigned_contracts",
            Self::PositionBought => "finance.position_bought",
            Self::PositionSold => "finance.position_sold",
            Self::PositionUncovered => "finance.position_uncovered",
            Self::AveragePurchasePrice => "finance.average_purchase_price",
            Self::AverageSalePrice => "finance.average_sale_price",
            Self::ReceivingCapacity => "finance.receiving_capacity",
            Self::BoardPrice => "finance.board_price",
            Self::MoneyIn => "finance.money_in",
            Self::MoneyOut => "finance.money_out",
            Self::ExpensesWithoutPersonnel => "finance.expenses_without_personnel",
            Self::ExpensesWithPersonnel => "finance.expenses_with_personnel",
            Self::CategoryAmount => "finance.category_amount",
            Self::GrainBought => "finance.grain_bought",
            Self::GrainSold => "finance.grain_sold",
            Self::GrainBoughtValue => "finance.grain_bought_value",
            Self::GrainSoldValue => "finance.grain_sold_value",
            Self::MonthPurchasePrice => "finance.month_purchase_price",
            Self::MonthSalePrice => "finance.month_sale_price",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|metric| metric.as_str() == text)
    }

    pub fn params(self) -> &'static [Param] {
        match self {
            Self::AccountBalance | Self::MoneyIn | Self::MoneyOut => &[Param::AccountId],
            Self::ReceivableOpen | Self::PayableOpen => &[Param::DueUntil],
            Self::Stock => &[
                Param::ProductId,
                Param::Harvest,
                Param::Season,
                Param::Owner,
                Param::Unit,
            ],
            Self::ContractsToDeliver
            | Self::ContractsToReceive
            | Self::PositionBought
            | Self::PositionSold
            | Self::PositionUncovered
            | Self::AveragePurchasePrice
            | Self::AverageSalePrice => BY_HARVEST,
            Self::ReceivingCapacity | Self::BoardPrice => &[Param::ProductId],
            Self::CategoryAmount => &[Param::CategoryId],
            Self::GrainBought
            | Self::GrainSold
            | Self::GrainBoughtValue
            | Self::GrainSoldValue
            | Self::MonthPurchasePrice
            | Self::MonthSalePrice => &[Param::ProductId, Param::Harvest],
            Self::ReceivableOverdue
            | Self::PayableOverdue
            | Self::CardsOwed
            | Self::NegativeCount
            | Self::UnsignedContracts
            | Self::ExpensesWithoutPersonnel
            | Self::ExpensesWithPersonnel => &[],
        }
    }

    pub fn takes(self, param: Param) -> bool {
        self.params().contains(&param)
    }

    pub fn needs(self, param: Param) -> bool {
        match param {
            Param::ProductId => self.takes(param) && self != Self::ReceivingCapacity,
            Param::Owner | Param::CategoryId => self.takes(param),
            _ => false,
        }
    }

    pub fn only_by_harvest(self) -> bool {
        self.takes(Param::Season) && self != Self::Stock
    }

    /// Whether it is what happened in a month, with no value today: never in a number card.
    pub fn reads_only_month(self) -> bool {
        matches!(
            self,
            Self::MoneyIn
                | Self::MoneyOut
                | Self::ExpensesWithoutPersonnel
                | Self::ExpensesWithPersonnel
                | Self::CategoryAmount
                | Self::GrainBought
                | Self::GrainSold
                | Self::GrainBoughtValue
                | Self::GrainSoldValue
                | Self::MonthPurchasePrice
                | Self::MonthSalePrice
        )
    }

    /// Whether it has a value at the end of a past month.
    pub fn has_month_end(self) -> bool {
        matches!(self, Self::AccountBalance | Self::Stock | Self::BoardPrice)
    }

    /// Of the figures of a number card. `month_refusal` decides the ones by month.
    pub fn served_to(self, kind: CompanyKind) -> bool {
        match self {
            Self::ContractsToReceive
            | Self::PositionBought
            | Self::PositionSold
            | Self::PositionUncovered
            | Self::AveragePurchasePrice
            | Self::AverageSalePrice
            | Self::ReceivingCapacity
            | Self::BoardPrice => kind == CompanyKind::GrainMerchant,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_metric_round_trips_through_its_id() {
        for metric in Metric::ALL {
            assert_eq!(Metric::parse(metric.as_str()), Some(*metric));
        }
        assert_eq!(Metric::parse("payroll.total"), None);
    }

    #[test]
    fn a_farm_gets_no_purchase_side_no_position_no_capacity_and_no_board_price() {
        let farm: Vec<&str> = Metric::ALL
            .iter()
            .filter(|metric| !metric.reads_only_month() && metric.served_to(CompanyKind::Farm))
            .map(|metric| metric.as_str())
            .collect();

        assert_eq!(
            farm,
            [
                "finance.account_balance",
                "finance.receivable_open",
                "finance.payable_open",
                "finance.receivable_overdue",
                "finance.payable_overdue",
                "finance.cards_owed",
                "inventory.stock",
                "inventory.negative_count",
                "finance.contracts_to_deliver",
                "finance.unsigned_contracts",
            ]
        );
        assert!(
            Metric::ALL
                .iter()
                .all(|metric| metric.served_to(CompanyKind::GrainMerchant))
        );
    }
}
