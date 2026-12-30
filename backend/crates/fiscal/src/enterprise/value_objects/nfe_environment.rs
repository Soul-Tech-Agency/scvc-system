#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NfeEnvironment {
    Homologation,
    Production,
}

text_enum!(NfeEnvironment, "environment", "Ambiente inválido: use homologation ou production.", {
    Homologation => "homologation",
    Production => "production",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for environment in NfeEnvironment::ALL {
            assert_eq!(
                environment.as_str().parse::<NfeEnvironment>().unwrap(),
                *environment
            );
        }
        assert!("producao".parse::<NfeEnvironment>().is_err());
    }
}
