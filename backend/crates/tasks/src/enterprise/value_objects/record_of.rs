use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOf {
    Inspection,
    Task(Uuid),
    RoutineRun(Uuid),
}

impl RecordOf {
    pub fn kind(&self) -> &'static str {
        match self {
            RecordOf::Inspection => "inspection",
            RecordOf::Task(_) => "task",
            RecordOf::RoutineRun(_) => "routine_run",
        }
    }

    pub fn id(&self) -> Option<Uuid> {
        match self {
            RecordOf::Inspection => None,
            RecordOf::Task(id) | RecordOf::RoutineRun(id) => Some(*id),
        }
    }

    pub fn task_id(&self) -> Option<Uuid> {
        match self {
            RecordOf::Task(id) => Some(*id),
            RecordOf::Inspection | RecordOf::RoutineRun(_) => None,
        }
    }

    pub fn run_id(&self) -> Option<Uuid> {
        match self {
            RecordOf::RoutineRun(id) => Some(*id),
            RecordOf::Inspection | RecordOf::Task(_) => None,
        }
    }

    pub fn restore(kind: &str, id: Option<Uuid>) -> Result<Self, DomainError> {
        match (kind, id) {
            ("inspection", None) => Ok(RecordOf::Inspection),
            ("task", Some(id)) => Ok(RecordOf::Task(id)),
            ("routine_run", Some(id)) => Ok(RecordOf::RoutineRun(id)),
            _ => Err(DomainError::Invalid {
                field: "record_of",
                message: "Registro da observação inválido.".to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_kind_and_id() {
        for record_of in [
            RecordOf::Inspection,
            RecordOf::Task(Uuid::now_v7()),
            RecordOf::RoutineRun(Uuid::now_v7()),
        ] {
            assert_eq!(
                RecordOf::restore(record_of.kind(), record_of.id()).unwrap(),
                record_of
            );
        }
    }

    #[test]
    fn a_task_or_run_record_needs_its_id_and_an_inspection_has_none() {
        assert!(RecordOf::restore("task", None).is_err());
        assert!(RecordOf::restore("routine_run", None).is_err());
        assert!(RecordOf::restore("inspection", Some(Uuid::now_v7())).is_err());
        assert!(RecordOf::restore("sector", Some(Uuid::now_v7())).is_err());
    }
}
