use chrono::{DateTime, SubsecRound, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::SubjectKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurgedSubject {
    subject_id: Uuid,
    kind: SubjectKind,
    purged_at: DateTime<Utc>,
}

impl PurgedSubject {
    pub(crate) fn new(kind: SubjectKind, subject_id: Uuid, now: DateTime<Utc>) -> Self {
        Self::restore(subject_id, kind, now.trunc_subsecs(6))
    }

    pub(crate) fn restore(subject_id: Uuid, kind: SubjectKind, purged_at: DateTime<Utc>) -> Self {
        Self {
            subject_id,
            kind,
            purged_at,
        }
    }

    pub(crate) fn subject_id(&self) -> Uuid {
        self.subject_id
    }

    pub(crate) fn kind(&self) -> SubjectKind {
        self.kind
    }

    pub(crate) fn purged_at(&self) -> DateTime<Utc> {
        self.purged_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_subject_its_kind_and_when_without_a_replacement() {
        let id = Uuid::now_v7();
        let now = Utc::now();

        for kind in [
            SubjectKind::User,
            SubjectKind::Partner,
            SubjectKind::Company,
        ] {
            let subject = PurgedSubject::new(kind, id, now);
            assert_eq!(subject.subject_id(), id);
            assert_eq!(subject.kind(), kind);
            assert_eq!(subject.purged_at(), now.trunc_subsecs(6));
        }
    }
}
