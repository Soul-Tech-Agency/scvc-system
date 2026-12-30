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
    InterestPaid,
    InterestReceived,
    DiscountObtained,
    DiscountGiven,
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
        Self::InterestPaid,
        Self::InterestReceived,
        Self::DiscountObtained,
        Self::DiscountGiven,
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
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AccountBalance => "finance.account_balance",
            Self::ReceivableOpen => "finance.receivable_open",
            Self::PayableOpen => "finance.payable_open",
            Self::ReceivableOverdue => "finance.receivable_overdue",
            Self::PayableOverdue => "finance.payable_overdue",
            Self::CardsOwed => "finance.cards_owed",
            Self::InterestPaid => "finance.interest_paid",
            Self::InterestReceived => "finance.interest_received",
            Self::DiscountObtained => "finance.discount_obtained",
            Self::DiscountGiven => "finance.discount_given",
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
            Self::AccountBalance => &[Param::AccountId],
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
            Self::ReceivableOverdue
            | Self::PayableOverdue
            | Self::CardsOwed
            | Self::InterestPaid
            | Self::InterestReceived
            | Self::DiscountObtained
            | Self::DiscountGiven
            | Self::NegativeCount
            | Self::UnsignedContracts => &[],
        }
    }

    pub fn takes(self, param: Param) -> bool {
        self.params().contains(&param)
    }

    pub fn needs(self, param: Param) -> bool {
        match param {
            Param::ProductId => self.takes(param) && self != Self::ReceivingCapacity,
            Param::Owner => self.takes(param),
            _ => false,
        }
    }

    pub fn only_by_harvest(self) -> bool {
        self.takes(Param::Harvest) && self != Self::Stock
    }

    /// Whether it has a value at the end of a past month.
    pub fn has_month_end(self) -> bool {
        matches!(self, Self::AccountBalance | Self::Stock | Self::BoardPrice)
    }

    /// Whether it adds up payroll, which only who reads payroll gets in the sum.
    pub fn counts_payroll(self) -> bool {
        matches!(self, Self::InterestPaid | Self::DiscountObtained)
    }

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
            .filter(|metric| metric.served_to(CompanyKind::Farm))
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
                "finance.interest_paid",
                "finance.interest_received",
                "finance.discount_obtained",
                "finance.discount_given",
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
