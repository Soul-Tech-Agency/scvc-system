use std::collections::HashSet;
use std::marker::PhantomData;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

pub const NOTE_MAX_CHARS: usize = 500;

pub trait AllocationSource {
    const MAX_ALLOCATIONS: usize;
    const EXCEEDS_CODE: &'static str;
    const EXCEEDS_MESSAGE: &'static str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationLine {
    pub target_id: Uuid,
    pub quantity: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Replaced,
    Corrected,
}

text_enum!(EndReason, "end_reason", "Motivo de encerramento inválido.", {
    Replaced => "replaced",
    Corrected => "corrected",
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    id: Uuid,
    target_id: Uuid,
    quantity: i64,
    position: i16,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
}

impl Allocation {
    pub fn restore(
        id: Uuid,
        target_id: Uuid,
        quantity: i64,
        position: i16,
        created_at: DateTime<Utc>,
        created_by: Option<Uuid>,
    ) -> Self {
        Self {
            id,
            target_id,
            quantity,
            position,
            created_at,
            created_by,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn target_id(&self) -> Uuid {
        self.target_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn position(&self) -> i16 {
        self.position
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn created_by(&self) -> Option<Uuid> {
        self.created_by
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationChange {
    pub at: DateTime<Utc>,
    pub by: Option<Uuid>,
    pub reason: EndReason,
    pub note: Option<String>,
    /// The allocations that end and are created again even when their line is asked for unchanged.
    pub renew: Vec<Uuid>,
}

impl AllocationChange {
    pub fn replaced(by: Option<Uuid>) -> Self {
        Self {
            at: Utc::now(),
            by,
            reason: EndReason::Replaced,
            note: None,
            renew: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndedAllocation {
    pub id: Uuid,
    pub ended_at: DateTime<Utc>,
    pub ended_by: Option<Uuid>,
    pub reason: EndReason,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllocationDiff {
    pub kept: Vec<Allocation>,
    pub ended: Vec<Allocation>,
    pub created: Vec<Allocation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocations<S> {
    active: Vec<Allocation>,
    ended: Vec<EndedAllocation>,
    created: HashSet<Uuid>,
    moved: HashSet<Uuid>,
    source: PhantomData<fn() -> S>,
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "allocations",
        message: message.to_string(),
    }
}

fn total(quantities: impl Iterator<Item = i64>) -> i128 {
    quantities.map(i128::from).sum()
}

impl<S: AllocationSource> Allocations<S> {
    pub fn empty() -> Self {
        Self {
            active: Vec::new(),
            ended: Vec::new(),
            created: HashSet::new(),
            moved: HashSet::new(),
            source: PhantomData,
        }
    }

    pub fn restore(mut active: Vec<Allocation>, source_quantity: i64) -> Result<Self, DomainError> {
        active.sort_by_key(Allocation::position);
        let targets: HashSet<Uuid> = active.iter().map(Allocation::target_id).collect();
        let positions: HashSet<i16> = active.iter().map(Allocation::position).collect();
        if active.len() > S::MAX_ALLOCATIONS
            || targets.len() != active.len()
            || positions.len() != active.len()
            || active
                .iter()
                .any(|allocation| allocation.quantity <= 0 || allocation.position <= 0)
            || total(active.iter().map(Allocation::quantity)) > i128::from(source_quantity)
        {
            return Err(invalid("Alocações gravadas inválidas."));
        }
        Ok(Self {
            active,
            ended: Vec::new(),
            created: HashSet::new(),
            moved: HashSet::new(),
            source: PhantomData,
        })
    }

    pub fn active(&self) -> &[Allocation] {
        &self.active
    }

    pub fn ended(&self) -> &[EndedAllocation] {
        &self.ended
    }

    pub fn moved(&self) -> impl Iterator<Item = &Allocation> {
        self.active
            .iter()
            .filter(|allocation| self.moved.contains(&allocation.id))
    }

    pub fn created(&self) -> impl Iterator<Item = &Allocation> {
        self.active
            .iter()
            .filter(|allocation| self.created.contains(&allocation.id))
    }

    pub fn replace(
        &mut self,
        lines: &[AllocationLine],
        source_quantity: i64,
        change: AllocationChange,
    ) -> Result<AllocationDiff, DomainError> {
        let note = check_note(&change)?;
        let mut merged: Vec<AllocationLine> = Vec::new();
        for line in lines {
            if line.quantity <= 0 {
                return Err(invalid(
                    "A quantidade de cada alocação deve ser maior que zero.",
                ));
            }
            match merged
                .iter_mut()
                .find(|kept| kept.target_id == line.target_id)
            {
                Some(kept) => {
                    kept.quantity = kept
                        .quantity
                        .checked_add(line.quantity)
                        .ok_or_else(|| exceeds::<S>())?;
                }
                None => merged.push(*line),
            }
        }
        if merged.len() > S::MAX_ALLOCATIONS {
            return Err(invalid(&format!(
                "São no máximo {} alocações.",
                S::MAX_ALLOCATIONS
            )));
        }
        if total(merged.iter().map(|line| line.quantity)) > i128::from(source_quantity) {
            return Err(exceeds::<S>());
        }

        let mut diff = AllocationDiff::default();
        let mut active = Vec::with_capacity(merged.len());
        let mut remaining = std::mem::take(&mut self.active);
        for (index, line) in merged.iter().enumerate() {
            let position = i16::try_from(index + 1).map_err(|_| invalid("Alocações demais."))?;
            let unchanged = remaining.iter().position(|allocation| {
                !change.renew.contains(&allocation.id)
                    && allocation.target_id == line.target_id
                    && allocation.quantity == line.quantity
            });
            match unchanged {
                Some(found) => {
                    let mut kept = remaining.swap_remove(found);
                    if kept.position != position && !self.created.contains(&kept.id) {
                        self.moved.insert(kept.id);
                    }
                    kept.position = position;
                    diff.kept.push(kept.clone());
                    active.push(kept);
                }
                None => {
                    let created = Allocation {
                        id: Uuid::now_v7(),
                        target_id: line.target_id,
                        quantity: line.quantity,
                        position,
                        created_at: change.at,
                        created_by: change.by,
                    };
                    self.created.insert(created.id);
                    diff.created.push(created.clone());
                    active.push(created);
                }
            }
        }
        remaining.sort_by_key(Allocation::position);
        for ended in remaining {
            self.moved.remove(&ended.id);
            if !self.created.remove(&ended.id) {
                self.ended.push(EndedAllocation {
                    id: ended.id,
                    ended_at: change.at,
                    ended_by: change.by,
                    reason: change.reason,
                    note: note.clone(),
                });
            }
            diff.ended.push(ended);
        }
        self.active = active;
        Ok(diff)
    }
}

fn exceeds<S: AllocationSource>() -> DomainError {
    DomainError::Rule {
        code: S::EXCEEDS_CODE,
        message: S::EXCEEDS_MESSAGE.to_string(),
    }
}

fn check_note(change: &AllocationChange) -> Result<Option<String>, DomainError> {
    let note = change
        .note
        .as_deref()
        .map(str::trim)
        .filter(|note| !note.is_empty());
    match (change.reason, note) {
        (EndReason::Replaced, None) => Ok(None),
        (EndReason::Corrected, Some(note)) if note.chars().count() <= NOTE_MAX_CHARS => {
            Ok(Some(note.to_string()))
        }
        (EndReason::Corrected, Some(_)) => Err(DomainError::Invalid {
            field: "correction",
            message: format!("O motivo tem no máximo {NOTE_MAX_CHARS} caracteres."),
        }),
        (EndReason::Corrected, None) => Err(DomainError::Invalid {
            field: "correction",
            message: "Informe o motivo da correção.".to_string(),
        }),
        (EndReason::Replaced, Some(_)) => Err(DomainError::Invalid {
            field: "correction",
            message: "O motivo só acompanha uma correção.".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Source;

    impl AllocationSource for Source {
        const MAX_ALLOCATIONS: usize = 3;
        const EXCEEDS_CODE: &'static str = "allocation_exceeds_source";
        const EXCEEDS_MESSAGE: &'static str = "Passa da origem.";
    }

    text_enum_tests!(EndReason);

    fn line(target_id: Uuid, quantity: i64) -> AllocationLine {
        AllocationLine {
            target_id,
            quantity,
        }
    }

    fn replaced() -> AllocationChange {
        AllocationChange::replaced(None)
    }

    fn stored(lines: &[AllocationLine], source_quantity: i64) -> Allocations<Source> {
        let mut allocations = Allocations::<Source>::empty();
        allocations
            .replace(lines, source_quantity, replaced())
            .unwrap();
        Allocations::restore(allocations.active().to_vec(), source_quantity).unwrap()
    }

    #[test]
    fn new_lines_get_positions_in_the_typed_order() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut allocations = Allocations::<Source>::empty();

        let diff = allocations
            .replace(&[line(b, 10), line(a, 20)], 30, replaced())
            .unwrap();

        assert_eq!(diff.created.len(), 2);
        assert!(diff.kept.is_empty() && diff.ended.is_empty());
        let order: Vec<(Uuid, i16)> = allocations
            .active()
            .iter()
            .map(|allocation| (allocation.target_id(), allocation.position()))
            .collect();
        assert_eq!(order, vec![(b, 1), (a, 2)]);
        assert_eq!(allocations.created().count(), 2);
    }

    #[test]
    fn only_kept_shares_whose_position_changed_are_moved() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut allocations = stored(&[line(a, 10), line(b, 20)], 30);

        allocations
            .replace(&[line(a, 10), line(b, 20)], 30, replaced())
            .unwrap();
        assert_eq!(allocations.moved().count(), 0);

        allocations
            .replace(&[line(b, 20), line(a, 10)], 30, replaced())
            .unwrap();
        assert_eq!(allocations.moved().count(), 2);
        assert_eq!(allocations.created().count(), 0);
    }

    #[test]
    fn lines_of_the_same_target_are_merged() {
        let a = Uuid::now_v7();
        let mut allocations = Allocations::<Source>::empty();

        allocations
            .replace(&[line(a, 10), line(a, 5)], 30, replaced())
            .unwrap();

        assert_eq!(allocations.active().len(), 1);
        assert_eq!(allocations.active()[0].quantity(), 15);
    }

    #[test]
    fn rejects_a_sum_above_the_source_quantity() {
        let mut allocations = Allocations::<Source>::empty();

        let refused = allocations.replace(
            &[line(Uuid::now_v7(), 20), line(Uuid::now_v7(), 11)],
            30,
            replaced(),
        );

        assert!(matches!(
            refused,
            Err(DomainError::Rule {
                code: "allocation_exceeds_source",
                ..
            })
        ));
        assert!(allocations.active().is_empty());
    }

    #[test]
    fn rejects_a_zero_quantity_and_more_lines_than_the_limit() {
        let mut allocations = Allocations::<Source>::empty();

        assert!(matches!(
            allocations.replace(&[line(Uuid::now_v7(), 0)], 30, replaced()),
            Err(DomainError::Invalid { .. })
        ));
        let four: Vec<AllocationLine> = (0..4).map(|_| line(Uuid::now_v7(), 1)).collect();
        assert!(matches!(
            allocations.replace(&four, 30, replaced()),
            Err(DomainError::Invalid { .. })
        ));
    }

    #[test]
    fn an_unchanged_line_keeps_its_id_and_a_changed_one_is_ended_and_created() {
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let mut allocations = stored(&[line(a, 10), line(b, 20)], 30);
        let kept_id = allocations.active()[1].id();
        let changed_id = allocations.active()[0].id();

        let diff = allocations
            .replace(&[line(b, 20), line(a, 5)], 30, replaced())
            .unwrap();

        assert_eq!(diff.kept.len(), 1);
        assert_eq!(diff.kept[0].id(), kept_id);
        assert_eq!(diff.kept[0].position(), 1);
        assert_eq!(diff.ended.len(), 1);
        assert_eq!(diff.ended[0].id(), changed_id);
        assert_eq!(diff.created.len(), 1);
        assert_eq!(diff.created[0].position(), 2);
        assert_eq!(allocations.ended().len(), 1);
        assert_eq!(allocations.ended()[0].id, changed_id);
        assert_eq!(allocations.ended()[0].reason, EndReason::Replaced);
        assert_eq!(allocations.created().count(), 1);
    }

    #[test]
    fn an_allocation_created_and_ended_before_saving_is_not_recorded_as_ended() {
        let a = Uuid::now_v7();
        let mut allocations = Allocations::<Source>::empty();
        allocations.replace(&[line(a, 10)], 30, replaced()).unwrap();

        allocations.replace(&[], 30, replaced()).unwrap();

        assert!(allocations.active().is_empty());
        assert!(allocations.ended().is_empty());
        assert_eq!(allocations.created().count(), 0);
    }

    #[test]
    fn a_correction_needs_a_trimmed_note_of_at_most_500_characters() {
        let a = Uuid::now_v7();
        let mut allocations = stored(&[line(a, 10)], 30);
        let correction = |note: Option<&str>| AllocationChange {
            at: Utc::now(),
            by: Some(Uuid::now_v7()),
            reason: EndReason::Corrected,
            note: note.map(str::to_string),
            renew: Vec::new(),
        };

        assert!(
            allocations
                .replace(&[], 30, correction(Some("   ")))
                .is_err()
        );
        assert!(
            allocations
                .replace(&[], 30, correction(Some(&"x".repeat(501))))
                .is_err()
        );
        allocations
            .replace(&[], 30, correction(Some("  nota errada  ")))
            .unwrap();

        assert_eq!(allocations.ended()[0].note.as_deref(), Some("nota errada"));
        assert_eq!(allocations.ended()[0].reason, EndReason::Corrected);
    }

    #[test]
    fn restore_refuses_rows_above_the_source_or_with_a_repeated_target() {
        let a = Uuid::now_v7();
        let row = |target, quantity, position| {
            Allocation::restore(Uuid::now_v7(), target, quantity, position, Utc::now(), None)
        };

        assert!(Allocations::<Source>::restore(vec![row(a, 31, 1)], 30).is_err());
        assert!(Allocations::<Source>::restore(vec![row(a, 1, 1), row(a, 1, 2)], 30).is_err());
        assert!(
            Allocations::<Source>::restore(vec![row(a, 1, 1), row(Uuid::now_v7(), 1, 1)], 30)
                .is_err()
        );
        assert!(
            Allocations::<Source>::restore(vec![row(a, 1, 2), row(Uuid::now_v7(), 1, 1)], 30)
                .is_ok()
        );
    }
}
