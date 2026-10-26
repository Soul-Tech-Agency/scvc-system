#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Priority {
    High,
    Medium,
    Low,
}

text_enum!(Priority, "priority", "Escolha a prioridade: alta, média ou baixa.", {
    High => "high",
    Medium => "medium",
    Low => "low",
});

impl Priority {
    #[cfg(test)]
    pub fn rank(&self) -> u8 {
        match self {
            Priority::High => 0,
            Priority::Medium => 1,
            Priority::Low => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for priority in Priority::ALL {
            assert_eq!(priority.as_str().parse::<Priority>().unwrap(), *priority);
        }
    }

    #[test]
    fn rejects_an_unknown_text_on_the_priority_field() {
        assert!(matches!(
            "alta".parse::<Priority>(),
            Err(DomainError::Invalid {
                field: "priority",
                ..
            })
        ));
    }

    #[test]
    fn high_comes_before_medium_before_low() {
        assert!(Priority::High.rank() < Priority::Medium.rank());
        assert!(Priority::Medium.rank() < Priority::Low.rank());
    }
}
