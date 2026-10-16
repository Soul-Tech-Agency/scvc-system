use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportStatus {
    Building,
    Ready,
    Expired,
}

impl ExportStatus {
    pub const ALL: &'static [ExportStatus] = &[
        ExportStatus::Building,
        ExportStatus::Ready,
        ExportStatus::Expired,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ExportStatus::Building => "building",
            ExportStatus::Ready => "ready",
            ExportStatus::Expired => "expired",
        }
    }
}

impl FromStr for ExportStatus {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        ExportStatus::ALL
            .iter()
            .find(|status| status.as_str() == value)
            .copied()
            .ok_or_else(|| DomainError::Invalid {
                field: "status",
                message: "Situação da exportação inválida.".to_string(),
            })
    }
}

impl fmt::Display for ExportStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_status_round_trips_through_its_stored_text() {
        for status in ExportStatus::ALL {
            assert_eq!(status.as_str().parse::<ExportStatus>().unwrap(), *status);
            assert_eq!(status.to_string(), status.as_str());
        }
    }

    #[test]
    fn is_stored_as_snake_case_text() {
        assert_eq!(ExportStatus::Building.as_str(), "building");
        assert_eq!(ExportStatus::Ready.as_str(), "ready");
        assert_eq!(ExportStatus::Expired.as_str(), "expired");
    }

    #[test]
    fn rejects_an_unknown_status() {
        assert!(matches!(
            "canceled".parse::<ExportStatus>(),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
    }
}
