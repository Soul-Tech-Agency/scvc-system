use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MeasurementUnit {
    Kilogram,
    Liter,
    Unit,
}

impl MeasurementUnit {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Kilogram => "kilogram",
            Self::Liter => "liter",
            Self::Unit => "unit",
        }
    }

    pub(crate) fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "kilogram" => Ok(Self::Kilogram),
            "liter" => Ok(Self::Liter),
            "unit" => Ok(Self::Unit),
            _ => Err(DomainError::invalid("unit", "Unidade inválida.")),
        }
    }

    pub(crate) fn smallest_per_unit(&self) -> i64 {
        match self {
            Self::Kilogram | Self::Liter => 1000,
            Self::Unit => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_stored_text() {
        for unit in [
            MeasurementUnit::Kilogram,
            MeasurementUnit::Liter,
            MeasurementUnit::Unit,
        ] {
            assert_eq!(MeasurementUnit::parse(unit.as_str()).ok(), Some(unit));
        }
        assert!(MeasurementUnit::parse("ton").is_err());
    }
}
