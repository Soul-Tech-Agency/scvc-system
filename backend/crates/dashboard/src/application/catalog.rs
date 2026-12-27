use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;

use crate::application::evaluation::card_value::{CardState, Unavailable};
use crate::enterprise::value_objects::formula::{MetricLeaf, StockOwner};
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
            Self::MoneyIn => definition("Entradas", Brl, "transaction:read"),
            Self::MoneyOut => definition("Saídas", Brl, "transaction:read"),
            Self::ExpensesWithoutPersonnel => {
                definition("Despesas sem pessoal", Brl, "finance_report:read")
            }
            Self::ExpensesWithPersonnel => {
                definition("Despesas com pessoal", Brl, "finance_report:read")
            }
            Self::CategoryAmount => definition("Uma categoria", Brl, "finance_report:read"),
            Self::GrainBought => definition("Comprado", Quantity, "finance_report:read"),
            Self::GrainSold => definition("Vendido", Quantity, "finance_report:read"),
            Self::GrainBoughtValue => definition("Valor comprado", Brl, "finance_report:read"),
            Self::GrainSoldValue => definition("Valor vendido", Brl, "finance_report:read"),
            Self::MonthPurchasePrice => {
                definition("Preço médio de compra", BrlPerSack, "finance_report:read")
            }
            Self::MonthSalePrice => {
                definition("Preço médio de venda", BrlPerSack, "finance_report:read")
            }
        }
    }

    /// Of the figures of a number card. `month_refusal` decides the ones by month.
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

/// Why a chart by month cannot have the figure, before any reading. A payroll category is known
/// only by reading it.
pub fn month_refusal(leaf: &MetricLeaf, actor: &Actor, kind: CompanyKind) -> Option<CardState> {
    let reads_report = actor.has("finance_report:read");
    let is_merchant = kind == CompanyKind::GrainMerchant;
    let (is_readable, is_served) = match leaf.metric() {
        Metric::AccountBalance => (
            actor.has("account:read") && actor.has("transaction:read"),
            true,
        ),
        Metric::MoneyIn | Metric::MoneyOut => (actor.has("transaction:read"), true),
        Metric::ExpensesWithoutPersonnel | Metric::GrainSold => (reads_report, true),
        Metric::ExpensesWithPersonnel => (reads_report && reads_payroll(actor), true),
        Metric::CategoryAmount => (reads_report && actor.has("category:read"), true),
        Metric::GrainBought
        | Metric::GrainBoughtValue
        | Metric::GrainSoldValue
        | Metric::MonthPurchasePrice
        | Metric::MonthSalePrice => (reads_report, is_merchant),
        Metric::Stock => (
            actor.has("stock_balance:read"),
            is_merchant || leaf.params().owner != Some(StockOwner::ThirdParties),
        ),
        Metric::BoardPrice => (actor.has("board_price:read"), is_merchant),
        Metric::ReceivableOpen
        | Metric::PayableOpen
        | Metric::ReceivableOverdue
        | Metric::PayableOverdue
        | Metric::CardsOwed
        | Metric::NegativeCount
        | Metric::ContractsToDeliver
        | Metric::ContractsToReceive
        | Metric::UnsignedContracts
        | Metric::PositionBought
        | Metric::PositionSold
        | Metric::PositionUncovered
        | Metric::AveragePurchasePrice
        | Metric::AverageSalePrice
        | Metric::ReceivingCapacity => (true, false),
    };
    if !is_readable {
        return Some(CardState::NoPermission);
    }
    (!is_served).then_some(CardState::Unavailable(Unavailable::NotServed))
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
    use crate::enterprise::value_objects::formula::Params;
    use crate::enterprise::value_objects::metric::Param;

    const PERMISSIONS: [(Metric, &str); 18] = [
        (Metric::AccountBalance, "account:read"),
        (Metric::ReceivableOpen, "title:read"),
        (Metric::PayableOpen, "title:read"),
        (Metric::ReceivableOverdue, "title:read"),
        (Metric::PayableOverdue, "title:read"),
        (Metric::CardsOwed, "account:read"),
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
        let of_numbers = || {
            Metric::ALL
                .iter()
                .filter(|metric| !metric.reads_only_month())
        };
        for metric in of_numbers() {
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
        assert_eq!(of_numbers().count(), PERMISSIONS.len());
    }

    const BOTH: [CompanyKind; 2] = [CompanyKind::Farm, CompanyKind::GrainMerchant];
    const MERCHANT: [CompanyKind; 1] = [CompanyKind::GrainMerchant];
    const REPORT: &[&str] = &["finance_report:read"];
    const COMPANY: Option<StockOwner> = Some(StockOwner::Company);
    const THIRD_PARTIES: Option<StockOwner> = Some(StockOwner::ThirdParties);

    /// Every figure a chart by month may have, with the permissions it needs all of and the
    /// kinds that have it.
    const BY_MONTH: [(Metric, Option<StockOwner>, &[&str], &[CompanyKind]); 15] = [
        (
            Metric::AccountBalance,
            None,
            &["account:read", "transaction:read"],
            &BOTH,
        ),
        (Metric::MoneyIn, None, &["transaction:read"], &BOTH),
        (Metric::MoneyOut, None, &["transaction:read"], &BOTH),
        (Metric::ExpensesWithoutPersonnel, None, REPORT, &BOTH),
        (Metric::ExpensesWithPersonnel, None, REPORT, &BOTH),
        (
            Metric::CategoryAmount,
            None,
            &["finance_report:read", "category:read"],
            &BOTH,
        ),
        (Metric::GrainSold, None, REPORT, &BOTH),
        (Metric::GrainBought, None, REPORT, &MERCHANT),
        (Metric::GrainBoughtValue, None, REPORT, &MERCHANT),
        (Metric::GrainSoldValue, None, REPORT, &MERCHANT),
        (Metric::MonthPurchasePrice, None, REPORT, &MERCHANT),
        (Metric::MonthSalePrice, None, REPORT, &MERCHANT),
        (Metric::Stock, COMPANY, &["stock_balance:read"], &BOTH),
        (
            Metric::Stock,
            THIRD_PARTIES,
            &["stock_balance:read"],
            &MERCHANT,
        ),
        (Metric::BoardPrice, None, &["board_price:read"], &MERCHANT),
    ];

    fn every_permission() -> BTreeSet<String> {
        PERMISSIONS
            .iter()
            .map(|(_, permission)| *permission)
            .chain([
                "transaction:read",
                "category:read",
                "product:read",
                "harvest:read",
                "payroll:read",
                "payroll_summary:read",
            ])
            .map(str::to_string)
            .collect()
    }

    fn leaf(metric: Metric, owner: Option<StockOwner>) -> MetricLeaf {
        let id = |param| metric.needs(param).then(Uuid::now_v7);
        let params = Params {
            product_id: id(Param::ProductId),
            category_id: id(Param::CategoryId),
            owner,
            ..Params::default()
        };
        MetricLeaf::new(metric, params, "formula").unwrap()
    }

    fn not_served() -> Option<CardState> {
        Some(CardState::Unavailable(Unavailable::NotServed))
    }

    #[test]
    fn a_figure_by_month_is_refused_without_any_one_of_its_permissions_and_by_the_kind() {
        for (metric, owner, needed, kinds) in BY_MONTH {
            let leaf = leaf(metric, owner);
            for kind in BOTH {
                let served = if kinds.contains(&kind) {
                    None
                } else {
                    not_served()
                };
                let every = every_permission();
                for taken in &every {
                    let mut others = every.clone();
                    others.remove(taken);
                    let expected = if needed.contains(&taken.as_str()) {
                        Some(CardState::NoPermission)
                    } else {
                        served.clone()
                    };
                    let refusal = month_refusal(&leaf, &member(others), kind);
                    assert_eq!(
                        refusal, expected,
                        "{metric:?} {owner:?} {kind:?} without {taken}"
                    );
                }
                assert_eq!(
                    month_refusal(&leaf, &member(BTreeSet::new()), kind),
                    Some(CardState::NoPermission),
                    "{metric:?}"
                );
                if metric != Metric::ExpensesWithPersonnel {
                    let only = needed.iter().map(|code| code.to_string()).collect();
                    assert_eq!(
                        month_refusal(&leaf, &member(only), kind),
                        served,
                        "{metric:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_expenses_with_personnel_need_one_of_the_payroll_permissions() {
        let leaf = leaf(Metric::ExpensesWithPersonnel, None);
        for kind in BOTH {
            for (kept, expected) in [
                (None, Some(CardState::NoPermission)),
                (Some("payroll:read"), None),
                (Some("payroll_summary:read"), None),
            ] {
                let mut permissions = every_permission();
                permissions
                    .retain(|code| !code.starts_with("payroll") || kept == Some(code.as_str()));
                assert_eq!(month_refusal(&leaf, &member(permissions), kind), expected);
            }
        }
    }

    #[test]
    fn a_figure_that_reads_only_now_is_never_in_a_chart_by_month() {
        let now: Vec<Metric> = Metric::ALL
            .iter()
            .copied()
            .filter(|metric| BY_MONTH.iter().all(|(by_month, ..)| by_month != metric))
            .collect();

        assert_eq!(now.len(), 15);
        for metric in now {
            assert!(!metric.reads_only_month() && !metric.has_month_end());
            for kind in BOTH {
                for permissions in [every_permission(), BTreeSet::new()] {
                    let refusal = month_refusal(&leaf(metric, None), &member(permissions), kind);
                    assert_eq!(refusal, not_served(), "{metric:?}");
                }
            }
        }
    }
}
