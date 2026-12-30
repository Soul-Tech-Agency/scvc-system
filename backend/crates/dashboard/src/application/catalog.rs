use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;

use crate::enterprise::value_objects::metric::Metric;
use crate::enterprise::value_objects::ready_chart::{ChartId, ChartOption};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogUnit {
    Brl,
    Quantity,
    Count,
    BrlPerSack,
    BrlOrQuantity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Definition {
    pub name: &'static str,
    pub unit: CatalogUnit,
    pub permission: &'static str,
}

const fn definition(name: &'static str, unit: CatalogUnit, permission: &'static str) -> Definition {
    Definition {
        name,
        unit,
        permission,
    }
}

impl Metric {
    pub fn definition(self) -> Definition {
        use CatalogUnit::{Brl, BrlOrQuantity, BrlPerSack, Count, Quantity};
        match self {
            Self::AccountBalance => definition("Saldo das contas", Brl, "account:read"),
            Self::ReceivableOpen => definition("A receber em aberto", Brl, "title:read"),
            Self::PayableOpen => definition("A pagar em aberto", Brl, "title:read"),
            Self::ReceivableOverdue => definition("Vencidos a receber", Brl, "title:read"),
            Self::PayableOverdue => definition("Vencidos a pagar", Brl, "title:read"),
            Self::CardsOwed => definition("Total devido nos cartões", Brl, "account:read"),
            Self::InterestPaid => {
                definition("Juros e multas pagos no mês", Brl, "finance_report:read")
            }
            Self::InterestReceived => definition(
                "Juros e multas recebidos no mês",
                Brl,
                "finance_report:read",
            ),
            Self::DiscountObtained => {
                definition("Descontos obtidos no mês", Brl, "finance_report:read")
            }
            Self::DiscountGiven => definition("Descontos dados no mês", Brl, "finance_report:read"),
            Self::Stock => definition("Estoque", Quantity, "stock_balance:read"),
            Self::NegativeCount => {
                definition("Saldos negativos (quantidade)", Count, "stock_balance:read")
            }
            Self::ContractsToDeliver => {
                definition("Contratos: a entregar", Quantity, "contract:read")
            }
            Self::ContractsToReceive => {
                definition("Contratos: a receber", Quantity, "contract:read")
            }
            Self::UnsignedContracts => {
                definition("Contratos sem via assinada", Count, "contract:read")
            }
            Self::PositionBought => definition(
                "Posição da safra: comprado",
                Quantity,
                "finance_report:read",
            ),
            Self::PositionSold => {
                definition("Posição da safra: vendido", Quantity, "finance_report:read")
            }
            Self::PositionUncovered => definition(
                "Posição da safra: descoberto",
                Quantity,
                "finance_report:read",
            ),
            Self::AveragePurchasePrice => {
                definition("Preço médio de compra", BrlPerSack, "finance_report:read")
            }
            Self::AverageSalePrice => {
                definition("Preço médio de venda", BrlPerSack, "finance_report:read")
            }
            Self::ReceivingCapacity => definition(
                "Capacidade de recebimento",
                BrlOrQuantity,
                "receiving_capacity:read",
            ),
            Self::BoardPrice => {
                definition("Preço da lousa em vigor", BrlPerSack, "board_price:read")
            }
        }
    }

    pub fn readable_by(self, actor: &Actor) -> bool {
        actor.has(self.definition().permission)
    }

    /// The difference of two months of a balance tells what came in and went out, so it asks for
    /// the entries too.
    pub fn month_end_readable_by(self, actor: &Actor) -> bool {
        self.has_month_end()
            && self.readable_by(actor)
            && (self != Self::AccountBalance || actor.has("transaction:read"))
    }

    pub fn offered_to(self, actor: &Actor, kind: CompanyKind) -> bool {
        self.served_to(kind) && self.readable_by(actor)
    }
}

pub fn reads_payroll(actor: &Actor) -> bool {
    actor.has("payroll_summary:read") || actor.has("payroll:read")
}

impl ChartId {
    pub fn permissions(self) -> &'static [&'static str] {
        match self {
            Self::MoneyInAndOut | Self::MoneyLeftByMonth => &["transaction:read"],
            Self::AccountBalanceByMonth => &["account:read", "transaction:read"],
            Self::OpenByDueMonth | Self::OverdueByDelay => &["title:read"],
            Self::ExpensesByCategory | Self::IncomeByCategory | Self::ExpensesByMonth => {
                &["finance_report:read"]
            }
            Self::ExpectedCash => &["account:read", "title:read"],
            Self::BalanceByAccount => &["account:read"],
            Self::CategoryByMonth => &["finance_report:read", "category:read"],
            Self::PaidBySupplier => &["finance_report:read", "title:read"],
            Self::ReceivableByClient | Self::PayableBySupplier => &["title:read"],
            Self::PayableByCategory => &["title:read", "category:read"],
            Self::GrainTradesByMonth
            | Self::GrainTradeValuesByMonth
            | Self::GrainAveragePricesByMonth
            | Self::FarmSalesByMonth => &["finance_report:read"],
            Self::OwnStockByMonth
            | Self::StockByProduct
            | Self::ThirdPartyStockByMonth
            | Self::StockByHarvest => &["stock_balance:read"],
            Self::BoardPriceByMonth => &["board_price:read"],
            Self::StockAtBoardPrice => &["stock_balance:read", "board_price:read"],
            Self::PurchasesByProducer => &["finance_report:read", "purchase:read"],
            Self::SalesByBuyer => &["finance_report:read", "sale:read"],
            Self::ScaleMovementByMonth => &["ticket:read"],
            Self::GrainLossesByMonth => &["movement:read"],
            Self::InputPurchasesByMonth => &["input_purchase:read"],
            Self::HarvestedByMonth => &["field_harvest:read"],
            Self::FieldCostPerHectare | Self::FieldYieldPerHectare => &["field_cost:read"],
            Self::WithdrawalsByMonth => &["withdrawal:read"],
        }
    }

    pub fn readable_by(self, actor: &Actor) -> bool {
        self.permissions()
            .iter()
            .all(|permission| actor.has(permission))
    }

    /// A chart of one product is offered only to who can choose it.
    pub fn offered_to(self, actor: &Actor, kind: CompanyKind) -> bool {
        self.served_to(kind)
            && self.readable_by(actor)
            && (!self.requires(ChartOption::ProductId) || actor.has("product:read"))
            && (!self.requires(ChartOption::Harvest) || actor.has("harvest:read"))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use uuid::Uuid;

    use super::*;

    const PERMISSIONS: [(Metric, &str); 22] = [
        (Metric::AccountBalance, "account:read"),
        (Metric::ReceivableOpen, "title:read"),
        (Metric::PayableOpen, "title:read"),
        (Metric::ReceivableOverdue, "title:read"),
        (Metric::PayableOverdue, "title:read"),
        (Metric::CardsOwed, "account:read"),
        (Metric::InterestPaid, "finance_report:read"),
        (Metric::InterestReceived, "finance_report:read"),
        (Metric::DiscountObtained, "finance_report:read"),
        (Metric::DiscountGiven, "finance_report:read"),
        (Metric::Stock, "stock_balance:read"),
        (Metric::NegativeCount, "stock_balance:read"),
        (Metric::ContractsToDeliver, "contract:read"),
        (Metric::ContractsToReceive, "contract:read"),
        (Metric::UnsignedContracts, "contract:read"),
        (Metric::PositionBought, "finance_report:read"),
        (Metric::PositionSold, "finance_report:read"),
        (Metric::PositionUncovered, "finance_report:read"),
        (Metric::AveragePurchasePrice, "finance_report:read"),
        (Metric::AverageSalePrice, "finance_report:read"),
        (Metric::ReceivingCapacity, "receiving_capacity:read"),
        (Metric::BoardPrice, "board_price:read"),
    ];

    fn member(permissions: BTreeSet<String>) -> Actor {
        Actor::user(None, Uuid::now_v7(), Uuid::now_v7(), false, permissions)
    }

    #[test]
    fn each_metric_is_read_with_its_permission_and_no_other() {
        let every: BTreeSet<String> = PERMISSIONS
            .iter()
            .map(|(_, permission)| permission.to_string())
            .chain(["product:read".to_string(), "harvest:read".to_string()])
            .collect();
        for metric in Metric::ALL {
            let (_, permission) = PERMISSIONS
                .iter()
                .find(|(listed, _)| listed == metric)
                .unwrap();
            let mut others = every.clone();
            others.remove(*permission);

            let alone = member([permission.to_string()].into());
            assert!(metric.readable_by(&alone), "{metric:?}");
            assert!(!metric.readable_by(&member(others)), "{metric:?}");
        }
        assert_eq!(Metric::ALL.len(), PERMISSIONS.len());
    }
}
