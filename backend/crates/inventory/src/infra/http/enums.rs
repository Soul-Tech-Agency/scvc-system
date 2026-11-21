use serde::Serialize;
use utoipa::ToSchema;

use crate::enterprise::value_objects as domain;

macro_rules! schema_enum {
    ($name:ident from $domain:ty { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub(crate) enum $name {
            $($variant,)+
        }

        impl From<$domain> for $name {
            fn from(value: $domain) -> Self {
                match value {
                    $(<$domain>::$variant => Self::$variant,)+
                }
            }
        }
    };
}

schema_enum!(Crop from domain::Crop {
    Corn, Popcorn, Wheat, Rice, Sorghum, WhiteOat, BlackOat, Barley, Rye, Triticale,
    PearlMillet, Buckwheat, CanarySeed, Quinoa, Soybean, Sunflower, Canola, Peanut, Sesame,
    Flaxseed, Cottonseed, CastorBean, Crambe, Chia, Bean, Cowpea, MungBean, Pea, Lentil,
    Chickpea, Coffee, Cocoa, Brachiaria, Panicum, ForageRadish, Crotalaria, Ryegrass, Vetch,
    Lupin, PigeonPea, JackBean, VelvetBean,
});

schema_enum!(MeasurementUnit from domain::MeasurementUnit { Kilogram, Liter, Unit });

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProductCategory {
    Grain,
    Seed,
    Fertilizer,
    SoilAmendment,
    Agrochemical,
    Biological,
    AnimalFeed,
    Veterinary,
    Fuel,
    Lubricant,
    Packaging,
    Parts,
    Ppe,
    Other,
}

impl From<&domain::ProductCategory> for ProductCategory {
    fn from(value: &domain::ProductCategory) -> Self {
        use domain::ProductCategory as C;
        match value {
            C::Grain(_) => Self::Grain,
            C::Seed(_) => Self::Seed,
            C::Fertilizer(_) => Self::Fertilizer,
            C::SoilAmendment(_) => Self::SoilAmendment,
            C::Agrochemical(_) => Self::Agrochemical,
            C::Biological(_) => Self::Biological,
            C::AnimalFeed(_) => Self::AnimalFeed,
            C::Veterinary(_) => Self::Veterinary,
            C::Fuel(_) => Self::Fuel,
            C::Lubricant(_) => Self::Lubricant,
            C::Packaging(_) => Self::Packaging,
            C::Parts(_) => Self::Parts,
            C::Ppe(_) => Self::Ppe,
            C::Other => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MovementOrigin {
    Manual,
    Ticket,
    Purchase,
    InputPurchase,
    Reversal,
}

impl From<domain::MovementOrigin> for MovementOrigin {
    fn from(value: domain::MovementOrigin) -> Self {
        use domain::MovementOrigin as O;
        match value {
            O::Manual => Self::Manual,
            O::Ticket(_) => Self::Ticket,
            O::Purchase(_) => Self::Purchase,
            O::InputPurchase(_) => Self::InputPurchase,
            O::Reversal(_) => Self::Reversal,
        }
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn text<T: Serialize>(value: T) -> String {
        serde_json::to_value(value)
            .unwrap()
            .as_str()
            .unwrap()
            .to_string()
    }

    #[test]
    fn serializes_every_value_as_stored() {
        for crop in domain::Crop::ALL {
            assert_eq!(text(Crop::from(*crop)), crop.as_str());
        }
        for unit in [
            domain::MeasurementUnit::Kilogram,
            domain::MeasurementUnit::Liter,
            domain::MeasurementUnit::Unit,
        ] {
            assert_eq!(text(MeasurementUnit::from(unit)), unit.as_str());
        }
        let id = Uuid::now_v7();
        for origin in [
            domain::MovementOrigin::Manual,
            domain::MovementOrigin::Ticket(id),
            domain::MovementOrigin::Purchase(id),
            domain::MovementOrigin::InputPurchase(id),
            domain::MovementOrigin::Reversal(id),
        ] {
            assert_eq!(text(MovementOrigin::from(origin)), origin.as_str());
        }
        let categories = [
            domain::ProductCategory::Grain(domain::Crop::ALL[0]),
            domain::ProductCategory::Seed(domain::Crop::ALL[0]),
            domain::ProductCategory::Fertilizer(domain::FertilizerType::ALL[0]),
            domain::ProductCategory::SoilAmendment(domain::SoilAmendmentType::ALL[0]),
            domain::ProductCategory::Agrochemical(domain::AgrochemicalType::ALL[0]),
            domain::ProductCategory::Biological(domain::BiologicalType::ALL[0]),
            domain::ProductCategory::AnimalFeed(domain::FeedType::ALL[0]),
            domain::ProductCategory::Veterinary(domain::VeterinaryType::ALL[0]),
            domain::ProductCategory::Fuel(domain::FuelType::ALL[0]),
            domain::ProductCategory::Lubricant(domain::LubricantType::ALL[0]),
            domain::ProductCategory::Packaging(domain::PackagingType::ALL[0]),
            domain::ProductCategory::Parts(domain::PartType::ALL[0]),
            domain::ProductCategory::Ppe(domain::PpeType::ALL[0]),
            domain::ProductCategory::Other,
        ];
        for category in &categories {
            assert_eq!(text(ProductCategory::from(category)), category.as_str());
        }
    }
}
