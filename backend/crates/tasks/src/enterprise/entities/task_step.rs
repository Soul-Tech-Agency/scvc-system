use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::text::STEP_TEXT;

pub const MAX_STEPS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepDone {
    pub by: Uuid,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskStep {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    text: String,
    done: Option<StepDone>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    version: i64,
}

pub struct TaskStepRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub task_id: Uuid,
    pub text: String,
    pub done: Option<StepDone>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub version: i64,
}

pub fn step_limit() -> DomainError {
    DomainError::Rule {
        code: "task_step_limit",
        message: format!("A tarefa pode ter no máximo {MAX_STEPS} passos."),
    }
}

/// The order after `id` goes to the 1-based `place`; a place past the end is the last one.
pub fn moved(ids: &[Uuid], id: Uuid, place: usize) -> Vec<Uuid> {
    let mut order: Vec<Uuid> = ids.iter().copied().filter(|other| *other != id).collect();
    order.insert(place.saturating_sub(1).min(order.len()), id);
    order
}

/// Where a step goes, with what the screen showed when it was asked: the step's own place and
/// the step it changes places with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepMove {
    pub place: usize,
    pub seen_place: Option<usize>,
    pub seen_neighbour: Option<Uuid>,
}

impl StepMove {
    /// Whether `ids` still is the order the screen showed, as far as it was sent.
    pub fn still_holds(&self, ids: &[Uuid], id: Uuid) -> bool {
        let at = |place: usize| place.checked_sub(1).and_then(|index| ids.get(index));
        self.seen_place.is_none_or(|place| at(place) == Some(&id))
            && self
                .seen_neighbour
                .is_none_or(|neighbour| at(self.place) == Some(&neighbour))
    }
}

impl TaskStep {
    pub fn new(
        company_id: Uuid,
        task_id: Uuid,
        text: &str,
        created_by: Uuid,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            task_id,
            text: STEP_TEXT.required(text)?,
            done: None,
            created_by,
            created_at: Utc::now(),
            version: 0,
        })
    }

    pub fn restore(record: TaskStepRecord) -> Self {
        Self {
            id: record.id,
            company_id: record.company_id,
            task_id: record.task_id,
            text: record.text,
            done: record.done,
            created_by: record.created_by,
            created_at: record.created_at,
            version: record.version,
        }
    }

    /// Whether the text changed.
    pub fn rename(&mut self, text: &str) -> Result<bool, DomainError> {
        let text = STEP_TEXT.required(text)?;
        let changed = text != self.text;
        self.text = text;
        Ok(changed)
    }

    /// Ticking a step already done keeps who did it first.
    pub fn mark(&mut self, done: bool, by: Uuid) {
        self.done = match (done, self.done) {
            (true, None) => Some(StepDone { by, at: Utc::now() }),
            (true, kept) => kept,
            (false, _) => None,
        };
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn task_id(&self) -> Uuid {
        self.task_id
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn done(&self) -> Option<StepDone> {
        self.done
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn bump_version(&mut self) {
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(text: &str) -> Result<TaskStep, DomainError> {
        TaskStep::new(Uuid::now_v7(), Uuid::now_v7(), text, Uuid::now_v7())
    }

    #[test]
    fn a_step_needs_a_text_of_at_most_200_characters_in_one_line() {
        assert_eq!(
            step("  Ligar para as lojas ").unwrap().text(),
            "Ligar para as lojas"
        );
        for bad in ["  ".to_string(), "a".repeat(201), "um\u{7}dois".to_string()] {
            assert!(matches!(
                step(&bad),
                Err(DomainError::Invalid { field: "text", .. })
            ));
        }
    }

    #[test]
    fn ticking_twice_keeps_the_first_person_and_unticking_forgets_him() {
        let mut step = step("Medir").unwrap();
        let (first, second) = (Uuid::now_v7(), Uuid::now_v7());
        step.mark(true, first);
        let done = step.done();
        step.mark(true, second);
        assert_eq!(step.done(), done);
        assert_eq!(step.done().unwrap().by, first);
        step.mark(false, second);
        assert_eq!(step.done(), None);
    }

    #[test]
    fn a_move_takes_the_place_asked_and_past_the_end_is_the_last() {
        let ids: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        assert_eq!(moved(&ids, c, 1), [c, a, b]);
        assert_eq!(moved(&ids, a, 2), [b, a, c]);
        assert_eq!(moved(&ids, a, 99), [b, c, a]);
        assert_eq!(moved(&ids, b, 2), ids);
    }
}
