#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HarvestSeason {
    First,
    Second,
    Third,
}

text_enum!(HarvestSeason, "season", "Tipo de safra inválido.", {
    First => "first",
    Second => "second",
    Third => "third",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_stored_as_first_second_or_third() {
        for season in HarvestSeason::ALL {
            assert_eq!(season.as_str().parse::<HarvestSeason>().unwrap(), *season);
        }
        assert_eq!(HarvestSeason::Second.as_str(), "second");
        assert!("safrinha".parse::<HarvestSeason>().is_err());
    }
}
