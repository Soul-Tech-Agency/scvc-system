#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeasurementUnit {
    Kilogram,
    Liter,
    Unit,
}

text_enum!(MeasurementUnit, "unit", "Unidade inválida.", {
    Kilogram => "kilogram",
    Liter => "liter",
    Unit => "unit",
});

impl MeasurementUnit {
    pub fn smallest_units(&self) -> i64 {
        match self {
            MeasurementUnit::Kilogram | MeasurementUnit::Liter => 1_000,
            MeasurementUnit::Unit => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kilograms_and_liters_are_kept_in_thousandths_and_units_in_units() {
        assert_eq!(MeasurementUnit::Kilogram.smallest_units(), 1_000);
        assert_eq!(MeasurementUnit::Liter.smallest_units(), 1_000);
        assert_eq!(MeasurementUnit::Unit.smallest_units(), 1);
    }

    #[test]
    fn round_trips_through_its_stored_value() {
        for unit in MeasurementUnit::ALL {
            assert_eq!(unit.as_str().parse::<MeasurementUnit>().unwrap(), *unit);
        }
        assert!("kg".parse::<MeasurementUnit>().is_err());
    }
}
