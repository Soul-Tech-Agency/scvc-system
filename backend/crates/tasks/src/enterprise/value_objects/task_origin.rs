use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskOrigin {
    Manual,
    Observation(Uuid),
}

impl TaskOrigin {
    pub fn kind(&self) -> &'static str {
        match self {
            TaskOrigin::Manual => "manual",
            TaskOrigin::Observation(_) => "observation",
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            TaskOrigin::Manual => None,
            TaskOrigin::Observation(id) => Some(*id),
        }
    }

    pub fn restore(kind: &str, id: Option<Uuid>) -> Result<Self, DomainError> {
        match (kind, id) {
            ("manual", None) => Ok(TaskOrigin::Manual),
            ("observation", Some(id)) => Ok(TaskOrigin::Observation(id)),
            _ => Err(DomainError::Invalid {
                field: "origin",
                message: "Origem da tarefa inválida.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_kind_and_id() {
        let observation = TaskOrigin::Observation(Uuid::now_v7());

        for origin in [TaskOrigin::Manual, observation] {
            assert_eq!(
                TaskOrigin::restore(origin.kind(), origin.id()).unwrap(),
                origin
            );
        }
    }

    #[test]
    fn an_observation_origin_needs_its_id_and_a_manual_one_has_none() {
        assert!(TaskOrigin::restore("observation", None).is_err());
        assert!(TaskOrigin::restore("manual", Some(Uuid::now_v7())).is_err());
    }
}
