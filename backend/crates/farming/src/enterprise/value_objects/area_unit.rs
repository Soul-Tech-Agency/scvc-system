#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaUnit {
    Hectare,
    AlqueirePaulista,
    AlqueireMineiro,
}

text_enum!(AreaUnit, "dose_area_unit", "Unidade de área inválida.", {
    Hectare => "hectare",
    AlqueirePaulista => "alqueire_paulista",
    AlqueireMineiro => "alqueire_mineiro",
});

impl AreaUnit {
    pub fn square_meters(&self) -> i64 {
        match self {
            AreaUnit::Hectare => 10_000,
            AreaUnit::AlqueirePaulista => 24_200,
            AreaUnit::AlqueireMineiro => 48_400,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_unit_round_trips_and_has_its_area() {
        for unit in AreaUnit::ALL {
            assert_eq!(unit.as_str().parse::<AreaUnit>().unwrap(), *unit);
        }
        assert_eq!(
            AreaUnit::ALL
                .iter()
                .map(AreaUnit::square_meters)
                .collect::<Vec<_>>(),
            [10_000, 24_200, 48_400]
        );
    }
}
