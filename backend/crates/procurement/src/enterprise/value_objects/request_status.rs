use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PurchaseRequestStatus {
    Waiting,
    Quoting,
    AwaitingApproval,
    Approved,
    Rejected,
    Bought,
    Canceled,
}

impl PurchaseRequestStatus {
    pub const ALL: [PurchaseRequestStatus; 7] = [
        Self::Waiting,
        Self::Quoting,
        Self::AwaitingApproval,
        Self::Approved,
        Self::Rejected,
        Self::Bought,
        Self::Canceled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Quoting => "quoting",
            Self::AwaitingApproval => "awaiting_approval",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Bought => "bought",
            Self::Canceled => "canceled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Aguardando",
            Self::Quoting => "Em cotação",
            Self::AwaitingApproval => "Aguardando aprovação",
            Self::Approved => "Aprovado",
            Self::Rejected => "Não aprovado",
            Self::Bought => "Comprado",
            Self::Canceled => "Cancelado",
        }
    }
}

impl FromStr for PurchaseRequestStatus {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| DomainError::Invalid {
                field: "status",
                message: "Situação do pedido inválida.".to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_status_round_trips_through_its_stored_value() {
        for status in PurchaseRequestStatus::ALL {
            assert_eq!(
                status.as_str().parse::<PurchaseRequestStatus>().unwrap(),
                status
            );
        }
    }

    #[test]
    fn an_unknown_status_is_invalid() {
        assert!("paid".parse::<PurchaseRequestStatus>().is_err());
    }
}
