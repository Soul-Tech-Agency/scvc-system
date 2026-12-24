use shared_kernel::Actor;
use shared_kernel::value_objects::CompanyKind;

use crate::enterprise::value_objects::metric::Metric;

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

    pub fn offered_to(self, actor: &Actor, kind: CompanyKind) -> bool {
        self.served_to(kind) && self.readable_by(actor)
    }
}
