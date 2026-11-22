use std::fmt;
use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UserPurgeStatus {
    AwaitingCode,
    Scheduled,
    Canceled,
}

impl UserPurgeStatus {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::AwaitingCode => "awaiting_code",
            Self::Scheduled => "scheduled",
            Self::Canceled => "canceled",
        }
    }
}

impl FromStr for UserPurgeStatus {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "awaiting_code" => Ok(Self::AwaitingCode),
            "scheduled" => Ok(Self::Scheduled),
            "canceled" => Ok(Self::Canceled),
            _ => Err(DomainError::invalid(
                "status",
                "Situação do pedido inválida.",
            )),
        }
    }
}

impl fmt::Display for UserPurgeStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [(UserPurgeStatus, &str); 3] = [
        (UserPurgeStatus::AwaitingCode, "awaiting_code"),
        (UserPurgeStatus::Scheduled, "scheduled"),
        (UserPurgeStatus::Canceled, "canceled"),
    ];

    #[test]
    fn round_trips_every_stored_text() {
        for (status, text) in ALL {
            assert_eq!(status.as_str(), text);
            assert_eq!(UserPurgeStatus::from_str(text).ok(), Some(status));
        }
    }

    #[test]
    fn rejects_an_unknown_text() {
        assert!(matches!(
            UserPurgeStatus::from_str("exporting"),
            Err(DomainError::Invalid {
                field: "status",
                ..
            })
        ));
    }
}
