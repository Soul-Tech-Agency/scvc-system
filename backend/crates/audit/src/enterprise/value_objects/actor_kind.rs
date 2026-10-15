use std::fmt;
use std::str::FromStr;

use shared_kernel::{CallerKind, DomainError};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorKind {
    User,
    Integration,
    System,
    Anonymous,
}

impl ActorKind {
    pub const ALL: &'static [ActorKind] = &[
        ActorKind::User,
        ActorKind::Integration,
        ActorKind::System,
        ActorKind::Anonymous,
    ];

    pub fn of(actor: &CallerKind) -> Self {
        match actor {
            CallerKind::User(_) => ActorKind::User,
            CallerKind::Integration(_) => ActorKind::Integration,
            CallerKind::System => ActorKind::System,
            CallerKind::Anonymous => ActorKind::Anonymous,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ActorKind::User => "user",
            ActorKind::Integration => "integration",
            ActorKind::System => "system",
            ActorKind::Anonymous => "anonymous",
        }
    }

    pub fn with_id(self, actor_id: Option<Uuid>) -> Result<CallerKind, DomainError> {
        match (self, actor_id) {
            (ActorKind::User, Some(id)) => Ok(CallerKind::User(id)),
            (ActorKind::Integration, Some(id)) => Ok(CallerKind::Integration(id)),
            (ActorKind::System, None) => Ok(CallerKind::System),
            (ActorKind::Anonymous, None) => Ok(CallerKind::Anonymous),
            _ => Err(DomainError::Invalid {
                field: "actor_id",
                message: "Quem fez o registro está incompleto.".to_string(),
            }),
        }
    }
}

pub fn actor_id(actor: &CallerKind) -> Option<Uuid> {
    match actor {
        CallerKind::User(id) | CallerKind::Integration(id) => Some(*id),
        CallerKind::System | CallerKind::Anonymous => None,
    }
}

impl fmt::Display for ActorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ActorKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        ActorKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| DomainError::Invalid {
                field: "actor_kind",
                message: "Tipo de autor inválido.".to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_stored_as_snake_case_text() {
        let stored: Vec<&str> = ActorKind::ALL.iter().map(ActorKind::as_str).collect();

        assert_eq!(stored, ["user", "integration", "system", "anonymous"]);
    }

    #[test]
    fn round_trips_through_its_text() {
        for kind in ActorKind::ALL {
            assert_eq!(kind.as_str().parse::<ActorKind>().unwrap(), *kind);
            assert_eq!(kind.to_string(), kind.as_str());
        }
    }

    #[test]
    fn rejects_an_unknown_kind() {
        assert!(matches!(
            "admin".parse::<ActorKind>(),
            Err(DomainError::Invalid {
                field: "actor_kind",
                ..
            })
        ));
    }

    #[test]
    fn takes_the_kind_and_the_id_of_a_caller() {
        let id = Uuid::now_v7();

        for (caller, kind, expected_id) in [
            (CallerKind::User(id), ActorKind::User, Some(id)),
            (
                CallerKind::Integration(id),
                ActorKind::Integration,
                Some(id),
            ),
            (CallerKind::System, ActorKind::System, None),
            (CallerKind::Anonymous, ActorKind::Anonymous, None),
        ] {
            assert_eq!(ActorKind::of(&caller), kind);
            assert_eq!(actor_id(&caller), expected_id);
            assert_eq!(kind.with_id(expected_id).unwrap(), caller);
        }
    }

    #[test]
    fn a_user_or_a_key_needs_an_id_and_the_others_have_none() {
        let id = Some(Uuid::now_v7());

        for (kind, actor_id) in [
            (ActorKind::User, None),
            (ActorKind::Integration, None),
            (ActorKind::System, id),
            (ActorKind::Anonymous, id),
        ] {
            assert!(matches!(
                kind.with_id(actor_id),
                Err(DomainError::Invalid {
                    field: "actor_id",
                    ..
                })
            ));
        }
    }
}
