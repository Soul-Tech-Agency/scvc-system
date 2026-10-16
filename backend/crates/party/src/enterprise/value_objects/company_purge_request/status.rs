use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompanyPurgeStatus {
    AwaitingCode,
    Scheduled,
    Canceled,
    Exporting,
}

impl CompanyPurgeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            CompanyPurgeStatus::AwaitingCode => "awaiting_code",
            CompanyPurgeStatus::Scheduled => "scheduled",
            CompanyPurgeStatus::Canceled => "canceled",
            CompanyPurgeStatus::Exporting => "exporting",
        }
    }
}

impl FromStr for CompanyPurgeStatus {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "awaiting_code" => Ok(CompanyPurgeStatus::AwaitingCode),
            "scheduled" => Ok(CompanyPurgeStatus::Scheduled),
            "canceled" => Ok(CompanyPurgeStatus::Canceled),
            "exporting" => Ok(CompanyPurgeStatus::Exporting),
            _ => Err(DomainError::Invalid {
                field: "status",
                message: "Situação do pedido inválida.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [CompanyPurgeStatus; 4] = [
        CompanyPurgeStatus::AwaitingCode,
        CompanyPurgeStatus::Scheduled,
        CompanyPurgeStatus::Canceled,
        CompanyPurgeStatus::Exporting,
    ];

    #[test]
    fn is_stored_as_snake_case_text() {
        assert_eq!(
            ALL.map(|status| status.as_str()),
            ["awaiting_code", "scheduled", "canceled", "exporting"]
        );
    }

    #[test]
    fn round_trips_through_its_text() {
        for status in ALL {
            assert_eq!(
                status.as_str().parse::<CompanyPurgeStatus>().unwrap(),
                status
            );
        }
    }

    #[test]
    fn rejects_an_unknown_status() {
        assert!(matches!(
            "done".parse::<CompanyPurgeStatus>(),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
    }
}
