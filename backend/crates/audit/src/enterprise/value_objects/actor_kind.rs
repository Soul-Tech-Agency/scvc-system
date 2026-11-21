use std::fmt;
use std::str::FromStr;

use shared_kernel::{CallerKind, DomainError};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ActorKind {
    User,
    Integration,
    System,
    Anonymous,
}

impl ActorKind {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Integration => "integration",
            Self::System => "system",
            Self::Anonymous => "anonymous",
        }
    }

    pub(crate) fn of(caller: &CallerKind) -> (Self, Option<Uuid>) {
        match caller {
            CallerKind::User(id) => (Self::User, Some(*id)),
            CallerKind::Integration(id) => (Self::Integration, Some(*id)),
            CallerKind::System => (Self::System, None),
            CallerKind::Anonymous => (Self::Anonymous, None),
        }
    }

    pub(crate) fn has_id(&self) -> bool {
        matches!(self, Self::User | Self::Integration)
    }
}

impl FromStr for ActorKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "user" => Ok(Self::User),
            "integration" => Ok(Self::Integration),
            "system" => Ok(Self::System),
            "anonymous" => Ok(Self::Anonymous),
            _ => Err(DomainError::invalid(
                "actor_kind",
                "Tipo de autor inválido.",
            )),
        }
    }
}

impl fmt::Display for ActorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_text() {
        for kind in [
            ActorKind::User,
            ActorKind::Integration,
            ActorKind::System,
            ActorKind::Anonymous,
        ] {
            assert_eq!(kind.as_str().parse::<ActorKind>().unwrap(), kind);
        }
        assert!("admin".parse::<ActorKind>().is_err());
    }

    #[test]
    fn takes_the_kind_and_the_id_from_the_caller() {
        let id = Uuid::now_v7();

        assert_eq!(
            ActorKind::of(&CallerKind::User(id)),
            (ActorKind::User, Some(id))
        );
        assert_eq!(
            ActorKind::of(&CallerKind::Integration(id)),
            (ActorKind::Integration, Some(id))
        );
        assert_eq!(
            ActorKind::of(&CallerKind::System),
            (ActorKind::System, None)
        );
        assert_eq!(
            ActorKind::of(&CallerKind::Anonymous),
            (ActorKind::Anonymous, None)
        );
    }
}
