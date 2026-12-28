use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleOriginKind {
    Manual,
    Purchase,
    Sale,
    Fixation,
    Withdrawal,
    Freight,
    InputPurchase,
    Brokerage,
    MonthlyWithholding,
    EmployeePayment,
    IntercompanyReceivable,
    IntercompanyPayable,
    IntercompanyRefundReceivable,
    IntercompanyRefundPayable,
    ServiceStatement,
    WaiverShortfallCharge,
    ContractShortfall,
    SaleAllocation,
    BrokerDebit,
}

text_enum!(TitleOriginKind, "origin", "Origem inválida.", {
    Manual => "manual",
    Purchase => "purchase",
    Sale => "sale",
    Fixation => "fixation",
    Withdrawal => "withdrawal",
    Freight => "freight",
    InputPurchase => "input_purchase",
    Brokerage => "brokerage",
    MonthlyWithholding => "monthly_withholding",
    EmployeePayment => "employee_payment",
    IntercompanyReceivable => "intercompany_receivable",
    IntercompanyPayable => "intercompany_payable",
    IntercompanyRefundReceivable => "intercompany_refund_receivable",
    IntercompanyRefundPayable => "intercompany_refund_payable",
    ServiceStatement => "service_statement",
    WaiverShortfallCharge => "waiver_shortfall_charge",
    ContractShortfall => "contract_shortfall",
    SaleAllocation => "sale_allocation",
    BrokerDebit => "broker_debit",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TitleOrigin {
    Manual,
    Purchase(Uuid),
    Sale(Uuid),
    Fixation(Uuid),
    Withdrawal(Uuid),
    Freight(Uuid),
    InputPurchase(Uuid),
    Brokerage(Uuid),
    MonthlyWithholding(Uuid),
    EmployeePayment(Uuid),
    /// ADR 0025: the account's company's claim on the paying company; the id is the payment's.
    IntercompanyReceivable(Uuid),
    /// ADR 0025: the paying company's debt to the account's company; the id is the payment's.
    IntercompanyPayable(Uuid),
    /// ADR 0053 D10: the paying company's claim for a refund its debt didn't cover; the id is the
    /// refund's.
    IntercompanyRefundReceivable(Uuid),
    /// ADR 0053 D10: the same debt, in the account's company; the id is the refund's.
    IntercompanyRefundPayable(Uuid),
    ServiceStatement(Uuid),
    WaiverShortfallCharge(Uuid),
    /// What one side owes the other for a contract closed short (#148); the id is the contract's.
    /// Only read: nothing creates one yet.
    ContractShortfall(Uuid),
    /// The receivable of one share of a sale (ADR 0037 D7); the id is the allocation's.
    SaleAllocation(Uuid),
    /// What the broker owes for a reversed commission already paid to them (ADR 0037 R2 12.3); the
    /// id is the proposal's. Only read: nothing creates one yet.
    BrokerDebit(Uuid),
}

impl TitleOrigin {
    pub fn new(kind: TitleOriginKind, id: Option<Uuid>) -> Result<Self, DomainError> {
        let invalid = || DomainError::Invalid {
            field: "origin_id",
            message: "Origem inválida.".to_string(),
        };
        match (kind, id) {
            (TitleOriginKind::Manual, None) => Ok(TitleOrigin::Manual),
            (TitleOriginKind::Manual, Some(_)) => Err(invalid()),
            (_, None) => Err(invalid()),
            (TitleOriginKind::Purchase, Some(id)) => Ok(TitleOrigin::Purchase(id)),
            (TitleOriginKind::Sale, Some(id)) => Ok(TitleOrigin::Sale(id)),
            (TitleOriginKind::Fixation, Some(id)) => Ok(TitleOrigin::Fixation(id)),
            (TitleOriginKind::Withdrawal, Some(id)) => Ok(TitleOrigin::Withdrawal(id)),
            (TitleOriginKind::Freight, Some(id)) => Ok(TitleOrigin::Freight(id)),
            (TitleOriginKind::InputPurchase, Some(id)) => Ok(TitleOrigin::InputPurchase(id)),
            (TitleOriginKind::Brokerage, Some(id)) => Ok(TitleOrigin::Brokerage(id)),
            (TitleOriginKind::MonthlyWithholding, Some(id)) => {
                Ok(TitleOrigin::MonthlyWithholding(id))
            }
            (TitleOriginKind::EmployeePayment, Some(id)) => Ok(TitleOrigin::EmployeePayment(id)),
            (TitleOriginKind::IntercompanyReceivable, Some(id)) => {
                Ok(TitleOrigin::IntercompanyReceivable(id))
            }
            (TitleOriginKind::IntercompanyPayable, Some(id)) => {
                Ok(TitleOrigin::IntercompanyPayable(id))
            }
            (TitleOriginKind::IntercompanyRefundReceivable, Some(id)) => {
                Ok(TitleOrigin::IntercompanyRefundReceivable(id))
            }
            (TitleOriginKind::IntercompanyRefundPayable, Some(id)) => {
                Ok(TitleOrigin::IntercompanyRefundPayable(id))
            }
            (TitleOriginKind::ServiceStatement, Some(id)) => Ok(TitleOrigin::ServiceStatement(id)),
            (TitleOriginKind::WaiverShortfallCharge, Some(id)) => {
                Ok(TitleOrigin::WaiverShortfallCharge(id))
            }
            (TitleOriginKind::ContractShortfall, Some(id)) => {
                Ok(TitleOrigin::ContractShortfall(id))
            }
            (TitleOriginKind::SaleAllocation, Some(id)) => Ok(TitleOrigin::SaleAllocation(id)),
            (TitleOriginKind::BrokerDebit, Some(id)) => Ok(TitleOrigin::BrokerDebit(id)),
        }
    }

    pub fn kind(&self) -> TitleOriginKind {
        match self {
            TitleOrigin::Manual => TitleOriginKind::Manual,
            TitleOrigin::Purchase(_) => TitleOriginKind::Purchase,
            TitleOrigin::Sale(_) => TitleOriginKind::Sale,
            TitleOrigin::Fixation(_) => TitleOriginKind::Fixation,
            TitleOrigin::Withdrawal(_) => TitleOriginKind::Withdrawal,
            TitleOrigin::Freight(_) => TitleOriginKind::Freight,
            TitleOrigin::InputPurchase(_) => TitleOriginKind::InputPurchase,
            TitleOrigin::Brokerage(_) => TitleOriginKind::Brokerage,
            TitleOrigin::MonthlyWithholding(_) => TitleOriginKind::MonthlyWithholding,
            TitleOrigin::EmployeePayment(_) => TitleOriginKind::EmployeePayment,
            TitleOrigin::IntercompanyReceivable(_) => TitleOriginKind::IntercompanyReceivable,
            TitleOrigin::IntercompanyPayable(_) => TitleOriginKind::IntercompanyPayable,
            TitleOrigin::IntercompanyRefundReceivable(_) => {
                TitleOriginKind::IntercompanyRefundReceivable
            }
            TitleOrigin::IntercompanyRefundPayable(_) => TitleOriginKind::IntercompanyRefundPayable,
            TitleOrigin::ServiceStatement(_) => TitleOriginKind::ServiceStatement,
            TitleOrigin::WaiverShortfallCharge(_) => TitleOriginKind::WaiverShortfallCharge,
            TitleOrigin::ContractShortfall(_) => TitleOriginKind::ContractShortfall,
            TitleOrigin::SaleAllocation(_) => TitleOriginKind::SaleAllocation,
            TitleOrigin::BrokerDebit(_) => TitleOriginKind::BrokerDebit,
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            TitleOrigin::Manual => None,
            TitleOrigin::Purchase(id)
            | TitleOrigin::Sale(id)
            | TitleOrigin::Fixation(id)
            | TitleOrigin::Withdrawal(id)
            | TitleOrigin::Freight(id)
            | TitleOrigin::InputPurchase(id)
            | TitleOrigin::Brokerage(id)
            | TitleOrigin::MonthlyWithholding(id)
            | TitleOrigin::EmployeePayment(id)
            | TitleOrigin::IntercompanyReceivable(id)
            | TitleOrigin::IntercompanyPayable(id)
            | TitleOrigin::IntercompanyRefundReceivable(id)
            | TitleOrigin::IntercompanyRefundPayable(id)
            | TitleOrigin::ServiceStatement(id)
            | TitleOrigin::WaiverShortfallCharge(id)
            | TitleOrigin::ContractShortfall(id)
            | TitleOrigin::SaleAllocation(id)
            | TitleOrigin::BrokerDebit(id) => Some(*id),
        }
    }

    pub fn is_generated(&self) -> bool {
        !matches!(self, TitleOrigin::Manual)
    }

    /// The payment of an inter-company title (ADR 0025), for either side.
    pub fn intercompany_payment_id(&self) -> Option<Uuid> {
        match self {
            TitleOrigin::IntercompanyReceivable(id) | TitleOrigin::IntercompanyPayable(id) => {
                Some(*id)
            }
            _ => None,
        }
    }

    /// The refund of an inter-company title born with it (ADR 0053 D10), for either side.
    pub fn intercompany_refund_id(&self) -> Option<Uuid> {
        match self {
            TitleOrigin::IntercompanyRefundReceivable(id)
            | TitleOrigin::IntercompanyRefundPayable(id) => Some(*id),
            _ => None,
        }
    }

    pub fn is_intercompany(&self) -> bool {
        self.intercompany_payment_id().is_some() || self.intercompany_refund_id().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    text_enum_tests!(TitleOriginKind);

    #[test]
    fn every_origin_comes_back_from_its_kind_and_id() {
        let id = Uuid::now_v7();
        for origin in [
            TitleOrigin::Manual,
            TitleOrigin::Purchase(id),
            TitleOrigin::Sale(id),
            TitleOrigin::Fixation(id),
            TitleOrigin::Withdrawal(id),
            TitleOrigin::Freight(id),
            TitleOrigin::InputPurchase(id),
            TitleOrigin::Brokerage(id),
            TitleOrigin::MonthlyWithholding(id),
            TitleOrigin::EmployeePayment(id),
            TitleOrigin::IntercompanyReceivable(id),
            TitleOrigin::IntercompanyPayable(id),
            TitleOrigin::IntercompanyRefundReceivable(id),
            TitleOrigin::IntercompanyRefundPayable(id),
            TitleOrigin::ServiceStatement(id),
            TitleOrigin::WaiverShortfallCharge(id),
            TitleOrigin::ContractShortfall(id),
            TitleOrigin::SaleAllocation(id),
            TitleOrigin::BrokerDebit(id),
        ] {
            assert_eq!(
                TitleOrigin::new(origin.kind(), origin.id()).unwrap(),
                origin
            );
        }
    }

    #[test]
    fn only_a_manual_origin_has_no_id() {
        assert!(TitleOrigin::new(TitleOriginKind::Manual, Some(Uuid::now_v7())).is_err());
        assert!(TitleOrigin::new(TitleOriginKind::Sale, None).is_err());
        assert!(!TitleOrigin::Manual.is_generated());
        assert!(TitleOrigin::Sale(Uuid::now_v7()).is_generated());
    }
}
