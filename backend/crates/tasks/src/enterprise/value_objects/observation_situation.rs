use crate::enterprise::value_objects::priority::Priority;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObservationSituation {
    Ok,
    Done,
    Minor,
    Moderate,
    Severe,
}

text_enum!(ObservationSituation, "situation", "Escolha a situação.", {
    Ok => "ok",
    Done => "done",
    Minor => "minor",
    Moderate => "moderate",
    Severe => "severe",
});

impl ObservationSituation {
    pub fn takes_action(&self) -> bool {
        matches!(
            self,
            ObservationSituation::Minor
                | ObservationSituation::Moderate
                | ObservationSituation::Severe
        )
    }

    pub fn requires_action(&self) -> bool {
        matches!(self, ObservationSituation::Severe)
    }

    pub fn priority(&self) -> Option<Priority> {
        match self {
            ObservationSituation::Severe => Some(Priority::High),
            ObservationSituation::Moderate => Some(Priority::Medium),
            ObservationSituation::Minor => Some(Priority::Low),
            ObservationSituation::Ok | ObservationSituation::Done => None,
        }
    }

    pub fn penalty_tenths(&self) -> i64 {
        match self {
            ObservationSituation::Ok | ObservationSituation::Done => 0,
            ObservationSituation::Minor => 5,
            ObservationSituation::Moderate => 10,
            ObservationSituation::Severe => 20,
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for situation in ObservationSituation::ALL {
            assert_eq!(
                situation.as_str().parse::<ObservationSituation>().unwrap(),
                *situation
            );
        }
    }

    #[test]
    fn rejects_an_unknown_situation() {
        assert!(matches!(
            "grave".parse::<ObservationSituation>(),
            Err(DomainError::Invalid {
                field: "situation",
                ..
            })
        ));
    }

    #[test]
    fn only_minor_moderate_and_severe_take_an_action_and_severe_requires_one() {
        let taking: Vec<_> = ObservationSituation::ALL
            .iter()
            .filter(|situation| situation.takes_action())
            .collect();
        let requiring: Vec<_> = ObservationSituation::ALL
            .iter()
            .filter(|situation| situation.requires_action())
            .collect();

        assert_eq!(
            taking,
            [
                &ObservationSituation::Minor,
                &ObservationSituation::Moderate,
                &ObservationSituation::Severe
            ]
        );
        assert_eq!(requiring, [&ObservationSituation::Severe]);
    }

    #[test]
    fn the_task_priority_follows_the_situation() {
        assert_eq!(
            ObservationSituation::Severe.priority(),
            Some(Priority::High)
        );
        assert_eq!(
            ObservationSituation::Moderate.priority(),
            Some(Priority::Medium)
        );
        assert_eq!(ObservationSituation::Minor.priority(), Some(Priority::Low));
        assert_eq!(ObservationSituation::Ok.priority(), None);
    }
}
