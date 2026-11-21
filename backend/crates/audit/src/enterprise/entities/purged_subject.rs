use chrono::{DateTime, SubsecRound, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::SubjectKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurgedSubject {
    subject_id: Uuid,
    kind: SubjectKind,
    replacement_id: Option<Uuid>,
    purged_at: DateTime<Utc>,
}

impl PurgedSubject {
    pub(crate) fn new(
        kind: SubjectKind,
        subject_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let replacement_id = match kind {
            SubjectKind::Company => None,
            SubjectKind::User | SubjectKind::Partner => Some(Uuid::now_v7()),
        };
        Self::restore(subject_id, kind, replacement_id, now.trunc_subsecs(6))
    }

    pub(crate) fn restore(
        subject_id: Uuid,
        kind: SubjectKind,
        replacement_id: Option<Uuid>,
        purged_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if (kind == SubjectKind::Company) != replacement_id.is_none() {
            return Err(DomainError::invalid(
                "replacement_id",
                "Só usuários e parceiros têm um id substituto.",
            ));
        }
        Ok(Self {
            subject_id,
            kind,
            replacement_id,
            purged_at,
        })
    }

    pub(crate) fn subject_id(&self) -> Uuid {
        self.subject_id
    }

    pub(crate) fn kind(&self) -> SubjectKind {
        self.kind
    }

    pub(crate) fn replacement_id(&self) -> Option<Uuid> {
        self.replacement_id
    }

    pub(crate) fn purged_at(&self) -> DateTime<Utc> {
        self.purged_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn users_and_partners_get_a_replacement_id() {
        let id = Uuid::now_v7();

        for kind in [SubjectKind::User, SubjectKind::Partner] {
            let subject = PurgedSubject::new(kind, id, Utc::now()).unwrap();
            assert_eq!(subject.subject_id(), id);
            assert_eq!(subject.kind(), kind);
            assert!(
                subject
                    .replacement_id()
                    .is_some_and(|replacement| replacement != id)
            );
        }
    }

    #[test]
    fn a_company_has_no_replacement_id() {
        let subject = PurgedSubject::new(SubjectKind::Company, Uuid::now_v7(), Utc::now()).unwrap();

        assert!(subject.replacement_id().is_none());
    }

    #[test]
    fn restore_ties_the_replacement_to_the_kind() {
        let id = Uuid::now_v7();

        assert!(PurgedSubject::restore(id, SubjectKind::User, None, Utc::now()).is_err());
        assert!(
            PurgedSubject::restore(id, SubjectKind::Company, Some(Uuid::now_v7()), Utc::now())
                .is_err()
        );
    }
}
