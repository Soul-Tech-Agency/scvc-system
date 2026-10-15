#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaxRegime {
    Simples,
    SimplesExcess,
    Normal,
    Mei,
}

text_enum!(TaxRegime, "tax_regime", "Escolha o regime tributário.", {
    Simples => "simples",
    SimplesExcess => "simples_excess",
    Normal => "normal",
    Mei => "mei",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_its_stored_values() {
        for regime in TaxRegime::ALL {
            assert_eq!(regime.as_str().parse::<TaxRegime>().unwrap(), *regime);
        }
        assert!("lucro_real".parse::<TaxRegime>().is_err());
    }
}
