use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::weights::moment;

const NOT_OPEN: &str = "Este ticket não tem alerta de exclusão na balança aberto.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleRemovalStatus {
    Open,
    Kept,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScaleRemoval {
    id: Uuid,
    detected_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    kept_at: Option<DateTime<Utc>>,
    kept_by_user_id: Option<Uuid>,
    returned_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub struct ScaleRemovalRecord {
    pub id: Uuid,
    pub detected_at: DateTime<Utc>,
    pub removed_at_scale_at: Option<DateTime<Utc>>,
    pub kept_at: Option<DateTime<Utc>>,
    pub kept_by_user_id: Option<Uuid>,
    pub returned_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

fn rule(message: &str) -> DomainError {
    DomainError::Rule {
        code: "scale_removal_not_open",
        message: message.to_string(),
    }
}

fn corrupt(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl ScaleRemoval {
    pub fn open(
        detected_at: DateTime<Utc>,
        removed_at_scale_at: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            detected_at: moment(detected_at),
            removed_at_scale_at: removed_at_scale_at.map(moment),
            kept_at: None,
            kept_by_user_id: None,
            returned_at: None,
            created_at: moment(now),
        }
    }

    pub fn restore(record: ScaleRemovalRecord) -> Result<Self, DomainError> {
        if record.kept_at.is_some() != record.kept_by_user_id.is_some() {
            return Err(corrupt("kept_by_user_id", "Mantido sem usuário."));
        }
        if record
            .returned_at
            .is_some_and(|returned_at| returned_at < record.detected_at)
        {
            return Err(corrupt("returned_at", "Voltou antes de ser detectado."));
        }
        if record
            .kept_at
            .is_some_and(|kept_at| kept_at < record.detected_at)
        {
            return Err(corrupt("kept_at", "Mantido antes de ser detectado."));
        }
        Ok(Self {
            id: record.id,
            detected_at: record.detected_at,
            removed_at_scale_at: record.removed_at_scale_at,
            kept_at: record.kept_at,
            kept_by_user_id: record.kept_by_user_id,
            returned_at: record.returned_at,
            created_at: record.created_at,
        })
    }

    #[cfg(test)]
    pub fn created_earlier_for_test(&self, by: chrono::Duration) -> Self {
        Self {
            created_at: self.created_at - by,
            ..self.clone()
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn detected_at(&self) -> DateTime<Utc> {
        self.detected_at
    }

    pub fn removed_at_scale_at(&self) -> Option<DateTime<Utc>> {
        self.removed_at_scale_at
    }

    pub fn kept_at(&self) -> Option<DateTime<Utc>> {
        self.kept_at
    }

    pub fn kept_by_user_id(&self) -> Option<Uuid> {
        self.kept_by_user_id
    }

    pub fn returned_at(&self) -> Option<DateTime<Utc>> {
        self.returned_at
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn is_returned(&self) -> bool {
        self.returned_at.is_some()
    }

    pub fn status(&self) -> Option<ScaleRemovalStatus> {
        if self.returned_at.is_some() {
            None
        } else if self.kept_at.is_some() {
            Some(ScaleRemovalStatus::Kept)
        } else {
            Some(ScaleRemovalStatus::Open)
        }
    }

    pub fn is_open(&self) -> bool {
        self.status() == Some(ScaleRemovalStatus::Open)
    }

    pub fn keep(&mut self, user_id: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(rule(NOT_OPEN));
        }
        self.kept_at = Some(moment(at).max(self.detected_at));
        self.kept_by_user_id = Some(user_id);
        Ok(())
    }

    pub fn give_back(&mut self, at: DateTime<Utc>) -> Result<(), DomainError> {
        let at = moment(at);
        if self.returned_at.is_some() || at < self.detected_at {
            return Err(corrupt("returned_at", "Retorno inválido."));
        }
        self.returned_at = Some(at);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    #[test]
    fn a_new_episode_is_open_and_keeping_it_records_who_and_when() {
        let mut removal = ScaleRemoval::open(at("2026-10-29T17:00:00Z"), None, Utc::now());
        let user = Uuid::now_v7();

        assert_eq!(removal.status(), Some(ScaleRemovalStatus::Open));
        removal.keep(user, at("2026-10-29T17:05:00Z")).unwrap();

        assert_eq!(removal.status(), Some(ScaleRemovalStatus::Kept));
        assert_eq!(removal.kept_by_user_id(), Some(user));
        assert_eq!(removal.kept_at(), Some(at("2026-10-29T17:05:00Z")));
    }

    #[test]
    fn a_kept_or_returned_episode_cannot_be_kept_again() {
        let mut kept = ScaleRemoval::open(at("2026-10-29T17:00:00Z"), None, Utc::now());
        kept.keep(Uuid::now_v7(), at("2026-10-29T17:05:00Z"))
            .unwrap();
        let mut returned = ScaleRemoval::open(at("2026-10-29T17:00:00Z"), None, Utc::now());
        returned.give_back(at("2026-10-29T17:10:00Z")).unwrap();

        for removal in [&mut kept, &mut returned] {
            assert!(matches!(
                removal.keep(Uuid::now_v7(), at("2026-10-29T17:20:00Z")),
                Err(DomainError::Rule {
                    code: "scale_removal_not_open",
                    ..
                })
            ));
        }
    }

    #[test]
    fn coming_back_closes_an_open_or_a_kept_episode_but_never_before_it_was_detected() {
        let mut open = ScaleRemoval::open(at("2026-10-29T17:00:00Z"), None, Utc::now());
        assert!(open.give_back(at("2026-10-29T16:59:59Z")).is_err());
        open.give_back(at("2026-10-29T17:00:00Z")).unwrap();

        assert!(open.is_returned());
        assert_eq!(open.status(), None);
        assert!(open.give_back(at("2026-10-29T18:00:00Z")).is_err());
    }

    #[test]
    fn a_stored_episode_that_breaks_the_database_checks_is_refused() {
        let record = |kept_at, kept_by, returned_at| ScaleRemovalRecord {
            id: Uuid::now_v7(),
            detected_at: at("2026-10-29T17:00:00Z"),
            removed_at_scale_at: None,
            kept_at,
            kept_by_user_id: kept_by,
            returned_at,
            created_at: at("2026-10-29T17:00:01Z"),
        };

        assert!(
            ScaleRemoval::restore(record(Some(at("2026-10-29T17:01:00Z")), None, None)).is_err()
        );
        assert!(ScaleRemoval::restore(record(None, Some(Uuid::now_v7()), None)).is_err());
        assert!(
            ScaleRemoval::restore(record(None, None, Some(at("2026-10-29T16:00:00Z")))).is_err()
        );
        assert!(
            ScaleRemoval::restore(record(
                Some(at("2026-10-29T16:00:00Z")),
                Some(Uuid::now_v7()),
                None
            ))
            .is_err()
        );
        assert!(
            ScaleRemoval::restore(record(
                Some(at("2026-10-29T18:00:00Z")),
                Some(Uuid::now_v7()),
                Some(at("2026-10-29T17:30:00Z"))
            ))
            .is_ok()
        );
    }
}
