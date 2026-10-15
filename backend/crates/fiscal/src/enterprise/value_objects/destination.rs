#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Destination {
    InState,
    OutOfState,
}

text_enum!(Destination, "destination", "Destino inválido: use in_state ou out_of_state.", {
    InState => "in_state",
    OutOfState => "out_of_state",
});

impl Destination {
    pub fn between(issuer_state: &str, recipient_state: &str) -> Self {
        if issuer_state.eq_ignore_ascii_case(recipient_state) {
            Destination::InState
        } else {
            Destination::OutOfState
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Destination::InState => "dentro do estado",
            Destination::OutOfState => "fora do estado",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recipient_in_the_issuers_state_is_in_state() {
        assert_eq!(Destination::between("PR", "PR"), Destination::InState);
        assert_eq!(Destination::between("PR", "SC"), Destination::OutOfState);
    }

    #[test]
    fn round_trips_its_stored_values() {
        for destination in Destination::ALL {
            assert_eq!(
                destination.as_str().parse::<Destination>().unwrap(),
                *destination
            );
        }
        assert!("dentro".parse::<Destination>().is_err());
    }
}
