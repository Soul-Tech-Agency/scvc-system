use std::str::FromStr;

use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PurchaseUnit {
    Unit,
    Piece,
    Pair,
    Set,
    Box,
    Pack,
    Bale,
    Bag,
    Roll,
    Bar,
    Can,
    Gallon,
    Bucket,
    Meter,
    SquareMeter,
    CubicMeter,
    Liter,
    Kilogram,
    Ton,
    Hour,
    Day,
    Service,
}

impl PurchaseUnit {
    pub const ALL: [PurchaseUnit; 22] = [
        Self::Unit,
        Self::Piece,
        Self::Pair,
        Self::Set,
        Self::Box,
        Self::Pack,
        Self::Bale,
        Self::Bag,
        Self::Roll,
        Self::Bar,
        Self::Can,
        Self::Gallon,
        Self::Bucket,
        Self::Meter,
        Self::SquareMeter,
        Self::CubicMeter,
        Self::Liter,
        Self::Kilogram,
        Self::Ton,
        Self::Hour,
        Self::Day,
        Self::Service,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Piece => "piece",
            Self::Pair => "pair",
            Self::Set => "set",
            Self::Box => "box",
            Self::Pack => "pack",
            Self::Bale => "bale",
            Self::Bag => "bag",
            Self::Roll => "roll",
            Self::Bar => "bar",
            Self::Can => "can",
            Self::Gallon => "gallon",
            Self::Bucket => "bucket",
            Self::Meter => "meter",
            Self::SquareMeter => "square_meter",
            Self::CubicMeter => "cubic_meter",
            Self::Liter => "liter",
            Self::Kilogram => "kilogram",
            Self::Ton => "ton",
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Service => "service",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Unit => "Unidade",
            Self::Piece => "Peça",
            Self::Pair => "Par",
            Self::Set => "Jogo",
            Self::Box => "Caixa",
            Self::Pack => "Pacote",
            Self::Bale => "Fardo",
            Self::Bag => "Saco",
            Self::Roll => "Rolo",
            Self::Bar => "Barra",
            Self::Can => "Lata",
            Self::Gallon => "Galão",
            Self::Bucket => "Balde",
            Self::Meter => "Metro",
            Self::SquareMeter => "m²",
            Self::CubicMeter => "m³",
            Self::Liter => "Litro",
            Self::Kilogram => "Quilo",
            Self::Ton => "Tonelada",
            Self::Hour => "Hora",
            Self::Day => "Diária",
            Self::Service => "Serviço",
        }
    }
}

impl FromStr for PurchaseUnit {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|unit| unit.as_str() == value)
            .ok_or_else(|| DomainError::Invalid {
                field: "unit",
                message: "Escolha uma unidade da lista.".to_string(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_units_are_the_users_list_in_order() {
        let labels: Vec<&str> = PurchaseUnit::ALL.iter().map(|unit| unit.label()).collect();

        assert_eq!(
            labels,
            [
                "Unidade", "Peça", "Par", "Jogo", "Caixa", "Pacote", "Fardo", "Saco", "Rolo",
                "Barra", "Lata", "Galão", "Balde", "Metro", "m²", "m³", "Litro", "Quilo",
                "Tonelada", "Hora", "Diária", "Serviço",
            ]
        );
    }

    #[test]
    fn every_unit_round_trips_through_its_stored_value() {
        for unit in PurchaseUnit::ALL {
            assert_eq!(unit.as_str().parse::<PurchaseUnit>().unwrap(), unit);
        }
    }

    #[test]
    fn a_unit_outside_the_list_is_invalid() {
        assert!(matches!(
            "dozen".parse::<PurchaseUnit>(),
            Err(DomainError::Invalid { field: "unit", .. })
        ));
    }
}
