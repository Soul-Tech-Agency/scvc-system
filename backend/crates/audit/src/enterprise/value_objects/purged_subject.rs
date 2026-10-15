use std::str::FromStr;

use sha2::{Digest, Sha256};
use shared_kernel::DomainError;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubjectKind {
    User,
    Partner,
    Company,
}

impl SubjectKind {
    pub const ALL: &'static [SubjectKind] = &[
        SubjectKind::User,
        SubjectKind::Partner,
        SubjectKind::Company,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            SubjectKind::User => "user",
            SubjectKind::Partner => "partner",
            SubjectKind::Company => "company",
        }
    }
}

impl FromStr for SubjectKind {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        SubjectKind::ALL
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| DomainError::Invalid {
                field: "kind",
                message: "Tipo de titular inválido.".to_string(),
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgedSubject {
    User {
        user_id: Uuid,
        replacement_id: Uuid,
    },
    Partner {
        partner_id: Uuid,
        replacement_id: Uuid,
    },
    Company {
        company_id: Uuid,
    },
}

impl PurgedSubject {
    pub fn user(user_id: Uuid) -> Self {
        PurgedSubject::User {
            user_id,
            replacement_id: Uuid::new_v4(),
        }
    }

    pub fn partner(partner_id: Uuid) -> Self {
        PurgedSubject::Partner {
            partner_id,
            replacement_id: Uuid::new_v4(),
        }
    }

    pub fn company(company_id: Uuid) -> Self {
        PurgedSubject::Company { company_id }
    }

    pub fn restore(
        kind: SubjectKind,
        subject_id: Uuid,
        replacement_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        match (kind, replacement_id) {
            (SubjectKind::User, Some(replacement_id)) => Ok(PurgedSubject::User {
                user_id: subject_id,
                replacement_id,
            }),
            (SubjectKind::Partner, Some(replacement_id)) => Ok(PurgedSubject::Partner {
                partner_id: subject_id,
                replacement_id,
            }),
            (SubjectKind::Company, None) => Ok(PurgedSubject::Company {
                company_id: subject_id,
            }),
            _ => Err(DomainError::Invalid {
                field: "replacement_id",
                message: "Só pessoas e parceiros apagados têm um id substituto.".to_string(),
            }),
        }
    }

    pub fn kind(&self) -> SubjectKind {
        match self {
            PurgedSubject::User { .. } => SubjectKind::User,
            PurgedSubject::Partner { .. } => SubjectKind::Partner,
            PurgedSubject::Company { .. } => SubjectKind::Company,
        }
    }

    pub fn subject_id(&self) -> Uuid {
        match self {
            PurgedSubject::User { user_id, .. } => *user_id,
            PurgedSubject::Partner { partner_id, .. } => *partner_id,
            PurgedSubject::Company { company_id } => *company_id,
        }
    }

    pub fn replacement_id(&self) -> Option<Uuid> {
        match self {
            PurgedSubject::User { replacement_id, .. }
            | PurgedSubject::Partner { replacement_id, .. } => Some(*replacement_id),
            PurgedSubject::Company { .. } => None,
        }
    }

    pub fn hash(&self) -> Vec<u8> {
        subject_hash(self.subject_id())
    }
}

pub fn subject_hash(subject_id: Uuid) -> Vec<u8> {
    Sha256::digest(subject_id.as_bytes()).to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_kinds_are_stored_as_snake_case_text() {
        for kind in SubjectKind::ALL {
            assert_eq!(kind.as_str().parse::<SubjectKind>().unwrap(), *kind);
        }
        assert!(matches!(
            "member".parse::<SubjectKind>(),
            Err(DomainError::Invalid { field: "kind", .. })
        ));
    }

    #[test]
    fn a_purged_user_or_partner_gets_a_random_replacement_id() {
        let user_id = Uuid::now_v7();
        let first = PurgedSubject::user(user_id);
        let second = PurgedSubject::user(user_id);
        let partner = PurgedSubject::partner(user_id);

        assert_ne!(first.replacement_id(), Some(user_id));
        assert_ne!(first.replacement_id(), second.replacement_id());
        assert_eq!(
            first.replacement_id().map(|id| id.get_version_num()),
            Some(4)
        );
        assert!(partner.replacement_id().is_some());
        assert_eq!(first.subject_id(), user_id);
    }

    #[test]
    fn a_purged_company_has_no_replacement_id() {
        let company_id = Uuid::now_v7();

        let company = PurgedSubject::company(company_id);

        assert_eq!(company.replacement_id(), None);
        assert_eq!(company.kind(), SubjectKind::Company);
        assert_eq!(company.subject_id(), company_id);
    }

    #[test]
    fn restores_each_kind_with_its_replacement_rule() {
        let (subject_id, replacement_id) = (Uuid::now_v7(), Uuid::new_v4());

        assert_eq!(
            PurgedSubject::restore(SubjectKind::User, subject_id, Some(replacement_id)).unwrap(),
            PurgedSubject::User {
                user_id: subject_id,
                replacement_id
            }
        );
        assert_eq!(
            PurgedSubject::restore(SubjectKind::Partner, subject_id, Some(replacement_id))
                .unwrap()
                .kind(),
            SubjectKind::Partner
        );
        assert_eq!(
            PurgedSubject::restore(SubjectKind::Company, subject_id, None).unwrap(),
            PurgedSubject::Company {
                company_id: subject_id
            }
        );
        for (kind, replacement) in [
            (SubjectKind::User, None),
            (SubjectKind::Partner, None),
            (SubjectKind::Company, Some(replacement_id)),
        ] {
            assert!(PurgedSubject::restore(kind, subject_id, replacement).is_err());
        }
    }

    #[test]
    fn the_hash_is_the_sha256_of_the_id_and_not_the_id() {
        let subject_id = Uuid::now_v7();

        let hash = PurgedSubject::user(subject_id).hash();

        assert_eq!(hash.len(), 32);
        assert_eq!(hash, subject_hash(subject_id));
        assert_ne!(hash, subject_hash(Uuid::now_v7()));
        assert!(
            !hash
                .windows(16)
                .any(|window| window == subject_id.as_bytes())
        );
    }
}
