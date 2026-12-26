/// What an entry of a task's timeline is; its text breaks a tie of time (ADR 0054 D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineKind {
    Comment,
    Concluded,
    Created,
    FileAdded,
    FileRemoved,
    Observation,
    Status,
}

text_enum!(TimelineKind, "after", "O cursor é inválido.", {
    Comment => "comment",
    Concluded => "concluded",
    Created => "created",
    FileAdded => "file_added",
    FileRemoved => "file_removed",
    Observation => "observation",
    Status => "status",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_text() {
        for kind in TimelineKind::ALL {
            assert_eq!(kind.as_str().parse::<TimelineKind>().unwrap(), *kind);
        }
        assert!("file".parse::<TimelineKind>().is_err());
    }
}
