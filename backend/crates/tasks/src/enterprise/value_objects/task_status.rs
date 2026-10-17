#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskStatus {
    ToDo,
    InProgress,
    Done,
    Canceled,
}

text_enum!(TaskStatus, "status", "Escolha o status: a fazer, em andamento, concluída ou cancelada.", {
    ToDo => "to_do",
    InProgress => "in_progress",
    Done => "done",
    Canceled => "canceled",
});

impl TaskStatus {
    pub fn is_open(&self) -> bool {
        matches!(self, TaskStatus::ToDo | TaskStatus::InProgress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for status in TaskStatus::ALL {
            assert_eq!(status.as_str().parse::<TaskStatus>().unwrap(), *status);
        }
    }

    #[test]
    fn only_to_do_and_in_progress_are_open() {
        assert!(TaskStatus::ToDo.is_open());
        assert!(TaskStatus::InProgress.is_open());
        assert!(!TaskStatus::Done.is_open());
        assert!(!TaskStatus::Canceled.is_open());
    }
}
