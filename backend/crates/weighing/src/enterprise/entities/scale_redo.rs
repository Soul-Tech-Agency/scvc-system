use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::scale_review::{RedoMatch, RedoStatus};
use crate::enterprise::value_objects::weights::moment;

const NOT_OPEN: &str = "Esta ligação já foi desfeita.";

pub fn redo_not_open() -> DomainError {
    DomainError::Rule {
        code: "scale_redo_not_open",
        message: NOT_OPEN.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedoCandidate {
    pub ticket_id: Uuid,
    pub scale_code: String,
    pub final_weight_grams: i64,
    pub matched_on: Vec<RedoMatch>,
}

impl RedoCandidate {
    pub fn is_strong(&self) -> bool {
        self.matched_on
            .iter()
            .any(|matched| matches!(matched, RedoMatch::ScaleCode | RedoMatch::TractorPlate))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pairing {
    Linked(ScaleRedo),
    Suggested(ScaleRedo),
}

pub fn pair_automatically(
    old_ticket_id: Uuid,
    candidates: &[RedoCandidate],
    at: DateTime<Utc>,
) -> Option<Pairing> {
    let [candidate] = candidates else {
        return None;
    };
    let redo = ScaleRedo::new(
        old_ticket_id,
        candidate.ticket_id,
        candidate.matched_on.clone(),
        at,
    );
    Some(if candidate.is_strong() {
        Pairing::Linked(ScaleRedo {
            status: RedoStatus::Confirmed,
            resolved_at: Some(redo.suggested_at),
            ..redo
        })
    } else {
        Pairing::Suggested(redo)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleRedo {
    id: Uuid,
    old_ticket_id: Uuid,
    new_ticket_id: Uuid,
    status: RedoStatus,
    matched_on: Vec<RedoMatch>,
    suggested_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
}

pub struct ScaleRedoRecord {
    pub id: Uuid,
    pub old_ticket_id: Uuid,
    pub new_ticket_id: Uuid,
    pub status: RedoStatus,
    pub matched_on: Vec<RedoMatch>,
    pub suggested_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by_user_id: Option<Uuid>,
}

impl ScaleRedo {
    fn new(
        old_ticket_id: Uuid,
        new_ticket_id: Uuid,
        matched_on: Vec<RedoMatch>,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            old_ticket_id,
            new_ticket_id,
            status: RedoStatus::Suggested,
            matched_on,
            suggested_at: moment(at),
            resolved_at: None,
            resolved_by_user_id: None,
        }
    }

    pub fn manual(
        old_ticket_id: Uuid,
        new_ticket_id: Uuid,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Self {
        let mut redo = Self::new(old_ticket_id, new_ticket_id, vec![RedoMatch::Manual], at);
        redo.status = RedoStatus::Confirmed;
        redo.resolved_at = Some(redo.suggested_at);
        redo.resolved_by_user_id = Some(user_id);
        redo
    }

    pub fn restore(record: ScaleRedoRecord) -> Result<Self, DomainError> {
        if record.old_ticket_id == record.new_ticket_id
            || (record.status == RedoStatus::Suggested) == record.resolved_at.is_some()
            || (record.resolved_by_user_id.is_some() && record.resolved_at.is_none())
        {
            return Err(DomainError::Invalid {
                field: "status",
                message: "Ligação entre tickets inválida.".to_string(),
            });
        }
        Ok(Self {
            id: record.id,
            old_ticket_id: record.old_ticket_id,
            new_ticket_id: record.new_ticket_id,
            status: record.status,
            matched_on: record.matched_on,
            suggested_at: record.suggested_at,
            resolved_at: record.resolved_at,
            resolved_by_user_id: record.resolved_by_user_id,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn old_ticket_id(&self) -> Uuid {
        self.old_ticket_id
    }

    pub fn new_ticket_id(&self) -> Uuid {
        self.new_ticket_id
    }

    pub fn status(&self) -> RedoStatus {
        self.status
    }

    pub fn matched_on(&self) -> &[RedoMatch] {
        &self.matched_on
    }

    pub fn suggested_at(&self) -> DateTime<Utc> {
        self.suggested_at
    }

    pub fn resolved_at(&self) -> Option<DateTime<Utc>> {
        self.resolved_at
    }

    pub fn resolved_by_user_id(&self) -> Option<Uuid> {
        self.resolved_by_user_id
    }

    pub fn is_open(&self) -> bool {
        self.status != RedoStatus::Rejected
    }

    pub fn confirm(&mut self, user_id: Uuid, at: DateTime<Utc>) -> bool {
        if !self.is_open() || self.resolved_by_user_id.is_some() {
            return false;
        }
        self.status = RedoStatus::Confirmed;
        self.resolved_at = Some(moment(at).max(self.suggested_at));
        self.resolved_by_user_id = Some(user_id);
        true
    }

    pub fn reject(&mut self, user_id: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(redo_not_open());
        }
        self.status = RedoStatus::Rejected;
        self.resolved_at = Some(moment(at).max(self.suggested_at));
        self.resolved_by_user_id = Some(user_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(matched_on: Vec<RedoMatch>) -> RedoCandidate {
        RedoCandidate {
            ticket_id: Uuid::now_v7(),
            scale_code: "1201".to_string(),
            final_weight_grams: 30_000_000,
            matched_on,
        }
    }

    #[test]
    fn one_candidate_with_the_same_code_or_plate_is_linked_by_the_system() {
        let old = Uuid::now_v7();
        for matched in [RedoMatch::ScaleCode, RedoMatch::TractorPlate] {
            let candidate = candidate(vec![matched, RedoMatch::FirstWeighingAt]);

            let Some(Pairing::Linked(redo)) =
                pair_automatically(old, std::slice::from_ref(&candidate), Utc::now())
            else {
                panic!("expected a link");
            };

            assert_eq!(redo.status(), RedoStatus::Confirmed);
            assert_eq!(redo.old_ticket_id(), old);
            assert_eq!(redo.new_ticket_id(), candidate.ticket_id);
            assert!(redo.resolved_by_user_id().is_none());
        }
    }

    #[test]
    fn one_candidate_without_code_or_plate_is_only_suggested() {
        let candidate = candidate(vec![RedoMatch::FirstWeighingAt]);

        let pairing = pair_automatically(Uuid::now_v7(), &[candidate], Utc::now());

        let Some(Pairing::Suggested(redo)) = pairing else {
            panic!("expected a suggestion");
        };
        assert_eq!(redo.status(), RedoStatus::Suggested);
        assert!(redo.resolved_at().is_none());
    }

    #[test]
    fn several_candidates_or_none_link_nothing() {
        let strong = candidate(vec![RedoMatch::ScaleCode]);
        assert!(
            pair_automatically(Uuid::now_v7(), &[strong.clone(), strong], Utc::now()).is_none()
        );
        assert!(pair_automatically(Uuid::now_v7(), &[], Utc::now()).is_none());
    }

    #[test]
    fn a_person_confirms_or_rejects_a_pair_and_a_rejected_pair_stays_rejected() {
        let user = Uuid::now_v7();
        let Some(Pairing::Suggested(mut redo)) =
            pair_automatically(Uuid::now_v7(), &[candidate(Vec::new())], Utc::now())
        else {
            panic!("expected a suggestion");
        };

        assert!(redo.confirm(user, Utc::now()));
        assert_eq!(redo.status(), RedoStatus::Confirmed);
        assert!(!redo.confirm(user, Utc::now()));

        redo.reject(user, Utc::now()).unwrap();
        assert_eq!(redo.status(), RedoStatus::Rejected);
        assert!(matches!(
            redo.reject(user, Utc::now()),
            Err(DomainError::Rule {
                code: "scale_redo_not_open",
                ..
            })
        ));
    }

    #[test]
    fn a_manual_pair_is_confirmed_by_the_person() {
        let user = Uuid::now_v7();
        let redo = ScaleRedo::manual(Uuid::now_v7(), Uuid::now_v7(), user, Utc::now());

        assert_eq!(redo.status(), RedoStatus::Confirmed);
        assert_eq!(redo.matched_on(), [RedoMatch::Manual]);
        assert_eq!(redo.resolved_by_user_id(), Some(user));
    }
}
