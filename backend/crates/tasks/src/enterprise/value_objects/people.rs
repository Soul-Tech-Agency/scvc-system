use std::collections::HashSet;
use std::hash::Hash;

use shared_kernel::DomainError;

pub const NOT_A_MEMBER: &str = "Escolha um membro da companhia.";
pub const NOT_A_CURRENT_PERSON: &str = "Escolha um membro ou um funcionário atual da companhia.";
const MAX_ENTRIES: usize = 100;

pub struct PeopleRules {
    pub field: &'static str,
    pub min: usize,
    pub max: usize,
    pub too_few: &'static str,
    pub too_many: &'static str,
}

pub const RESPONSIBLES: PeopleRules = PeopleRules {
    field: "responsibles",
    min: 1,
    max: 10,
    too_few: "Escolha pelo menos um responsável.",
    too_many: "Escolha no máximo 10 responsáveis.",
};

pub const RESPONSIBLE_IDS: PeopleRules = PeopleRules {
    field: "responsible_ids",
    ..RESPONSIBLES
};

pub const ACTION_RESPONSIBLES: PeopleRules = PeopleRules {
    field: "action.responsibles",
    ..RESPONSIBLES
};

pub const ACTION_RESPONSIBLE_IDS: PeopleRules = PeopleRules {
    field: "action.responsible_ids",
    ..RESPONSIBLES
};

pub const CARETAKERS: PeopleRules = PeopleRules {
    field: "caretakers",
    min: 0,
    max: 3,
    too_few: "Escolha os responsáveis pelo setor.",
    too_many: "Escolha no máximo 3 responsáveis pelo setor.",
};

pub const CARETAKER_IDS: PeopleRules = PeopleRules {
    field: "caretaker_ids",
    ..CARETAKERS
};

impl PeopleRules {
    fn error(&self, message: &str) -> DomainError {
        DomainError::Invalid {
            field: self.field,
            message: message.to_string(),
        }
    }

    pub fn guard(&self, entries: usize) -> Result<(), DomainError> {
        if entries > MAX_ENTRIES {
            return Err(self.error(self.too_many));
        }
        Ok(())
    }

    pub fn check<T: Copy + Eq + Hash>(&self, ids: &[T]) -> Result<Vec<T>, DomainError> {
        self.guard(ids.len())?;
        let mut seen = HashSet::with_capacity(ids.len());
        let mut people: Vec<T> = Vec::with_capacity(self.max);
        for id in ids {
            if seen.insert(*id) {
                if people.len() == self.max {
                    return Err(self.error(self.too_many));
                }
                people.push(*id);
            }
        }
        if people.len() < self.min {
            return Err(self.error(self.too_few));
        }
        Ok(people)
    }
}

pub fn not_a_member(field: &'static str) -> DomainError {
    DomainError::Invalid {
        field,
        message: NOT_A_MEMBER.to_string(),
    }
}

pub fn not_a_current_person(field: &'static str) -> DomainError {
    DomainError::Invalid {
        field,
        message: NOT_A_CURRENT_PERSON.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn message_of(result: Result<Vec<Uuid>, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_repeated_id_does_not_count_twice_toward_the_maximum() {
        let ten: Vec<Uuid> = (0..10).map(|_| Uuid::now_v7()).collect();
        let mut with_repeats = ten.clone();
        with_repeats.extend(ten.iter().take(5));

        assert_eq!(RESPONSIBLES.check(&with_repeats).unwrap(), ten);
        with_repeats.push(Uuid::now_v7());
        assert_eq!(
            message_of(RESPONSIBLES.check(&with_repeats)),
            (
                "responsibles",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
    }

    #[test]
    fn a_list_of_more_than_100_entries_is_refused_before_its_repeats_are_removed() {
        let joao = Uuid::now_v7();

        assert_eq!(RESPONSIBLES.check(&vec![joao; 100]).unwrap(), [joao]);
        assert_eq!(
            message_of(RESPONSIBLES.check(&vec![joao; 101])),
            (
                "responsibles",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
    }

    #[test]
    fn keeps_the_order_and_drops_repeats() {
        let (joao, pedro) = (Uuid::now_v7(), Uuid::now_v7());

        assert_eq!(
            RESPONSIBLES.check(&[joao, pedro, joao]).unwrap(),
            vec![joao, pedro]
        );
    }

    #[test]
    fn a_task_needs_one_to_ten_responsibles() {
        let eleven: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();

        assert_eq!(
            message_of(RESPONSIBLES.check::<Uuid>(&[])),
            (
                "responsibles",
                "Escolha pelo menos um responsável.".to_string()
            )
        );
        assert_eq!(
            message_of(RESPONSIBLES.check(&eleven)),
            (
                "responsibles",
                "Escolha no máximo 10 responsáveis.".to_string()
            )
        );
        assert!(RESPONSIBLES.check(&eleven[..10]).is_ok());
    }

    #[test]
    fn a_sector_takes_no_caretaker_up_to_three() {
        let four: Vec<Uuid> = (0..4).map(|_| Uuid::now_v7()).collect();

        assert!(CARETAKERS.check::<Uuid>(&[]).unwrap().is_empty());
        assert!(CARETAKERS.check(&four[..3]).is_ok());
        assert_eq!(
            message_of(CARETAKERS.check(&four)),
            (
                "caretakers",
                "Escolha no máximo 3 responsáveis pelo setor.".to_string()
            )
        );
    }

    #[test]
    fn an_action_answers_on_its_own_field() {
        assert_eq!(
            message_of(ACTION_RESPONSIBLES.check::<Uuid>(&[])).0,
            "action.responsibles"
        );
        assert_eq!(
            message_of(ACTION_RESPONSIBLE_IDS.check::<Uuid>(&[])).0,
            "action.responsible_ids"
        );
        assert_eq!(
            message_of(RESPONSIBLE_IDS.check::<Uuid>(&[])).0,
            "responsible_ids"
        );
        assert_eq!(
            message_of(CARETAKER_IDS.check(&(0..4).map(|_| Uuid::now_v7()).collect::<Vec<_>>())).0,
            "caretaker_ids"
        );
    }
}
