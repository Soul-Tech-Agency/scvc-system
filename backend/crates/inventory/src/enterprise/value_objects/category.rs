use shared_kernel::DomainError;

use super::{
    AgrochemicalType, BiologicalType, Crop, FeedType, FertilizerType, FuelType, LubricantType,
    MeasurementUnit, PackagingType, PartType, PpeType, SoilAmendmentType, VeterinaryType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ProductCategory {
    Grain(Crop),
    Seed(Crop),
    Fertilizer(FertilizerType),
    SoilAmendment(SoilAmendmentType),
    Agrochemical(AgrochemicalType),
    Biological(BiologicalType),
    AnimalFeed(FeedType),
    Veterinary(VeterinaryType),
    Fuel(FuelType),
    Lubricant(LubricantType),
    Packaging(PackagingType),
    Parts(PartType),
    Ppe(PpeType),
    Other,
}

pub(crate) const CATEGORIES: &[&str] = &[
    "grain",
    "seed",
    "fertilizer",
    "soil_amendment",
    "agrochemical",
    "biological",
    "animal_feed",
    "veterinary",
    "fuel",
    "lubricant",
    "packaging",
    "parts",
    "ppe",
    "other",
];

fn invalid_category() -> DomainError {
    DomainError::invalid("category", "Categoria inválida.")
}

fn invalid_subcategory() -> DomainError {
    DomainError::invalid("subcategory", "Sub-item inválido para esta categoria.")
}

fn sub<T>(
    subcategory: Option<&str>,
    parse: fn(&str) -> Option<T>,
    wrap: fn(T) -> ProductCategory,
) -> Result<ProductCategory, DomainError> {
    subcategory
        .and_then(parse)
        .map(wrap)
        .ok_or_else(invalid_subcategory)
}

impl ProductCategory {
    pub(crate) fn parse(category: &str, subcategory: Option<&str>) -> Result<Self, DomainError> {
        match category {
            "grain" => sub(subcategory, Crop::parse, Self::Grain),
            "seed" => sub(subcategory, Crop::parse, Self::Seed),
            "fertilizer" => sub(subcategory, FertilizerType::parse, Self::Fertilizer),
            "soil_amendment" => sub(subcategory, SoilAmendmentType::parse, Self::SoilAmendment),
            "agrochemical" => sub(subcategory, AgrochemicalType::parse, Self::Agrochemical),
            "biological" => sub(subcategory, BiologicalType::parse, Self::Biological),
            "animal_feed" => sub(subcategory, FeedType::parse, Self::AnimalFeed),
            "veterinary" => sub(subcategory, VeterinaryType::parse, Self::Veterinary),
            "fuel" => sub(subcategory, FuelType::parse, Self::Fuel),
            "lubricant" => sub(subcategory, LubricantType::parse, Self::Lubricant),
            "packaging" => sub(subcategory, PackagingType::parse, Self::Packaging),
            "parts" => sub(subcategory, PartType::parse, Self::Parts),
            "ppe" => sub(subcategory, PpeType::parse, Self::Ppe),
            "other" if subcategory.is_none() => Ok(Self::Other),
            "other" => Err(invalid_subcategory()),
            _ => Err(invalid_category()),
        }
    }

    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Grain(_) => "grain",
            Self::Seed(_) => "seed",
            Self::Fertilizer(_) => "fertilizer",
            Self::SoilAmendment(_) => "soil_amendment",
            Self::Agrochemical(_) => "agrochemical",
            Self::Biological(_) => "biological",
            Self::AnimalFeed(_) => "animal_feed",
            Self::Veterinary(_) => "veterinary",
            Self::Fuel(_) => "fuel",
            Self::Lubricant(_) => "lubricant",
            Self::Packaging(_) => "packaging",
            Self::Parts(_) => "parts",
            Self::Ppe(_) => "ppe",
            Self::Other => "other",
        }
    }

    pub(crate) fn subcategory(&self) -> Option<&'static str> {
        match self {
            Self::Grain(crop) | Self::Seed(crop) => Some(crop.as_str()),
            Self::Fertilizer(item) => Some(item.as_str()),
            Self::SoilAmendment(item) => Some(item.as_str()),
            Self::Agrochemical(item) => Some(item.as_str()),
            Self::Biological(item) => Some(item.as_str()),
            Self::AnimalFeed(item) => Some(item.as_str()),
            Self::Veterinary(item) => Some(item.as_str()),
            Self::Fuel(item) => Some(item.as_str()),
            Self::Lubricant(item) => Some(item.as_str()),
            Self::Packaging(item) => Some(item.as_str()),
            Self::Parts(item) => Some(item.as_str()),
            Self::Ppe(item) => Some(item.as_str()),
            Self::Other => None,
        }
    }

    pub(crate) fn is_grain(&self) -> bool {
        matches!(self, Self::Grain(_))
    }

    pub(crate) fn grain_crop(&self) -> Option<Crop> {
        match self {
            Self::Grain(crop) => Some(*crop),
            _ => None,
        }
    }

    pub(crate) fn allows(&self, unit: MeasurementUnit) -> bool {
        match self {
            Self::Grain(_) => unit == MeasurementUnit::Kilogram,
            Self::Seed(_) => matches!(unit, MeasurementUnit::Kilogram | MeasurementUnit::Unit),
            Self::Fuel(fuel) => fuel.unit().is_none_or(|required| required == unit),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_category_and_sub_item() {
        let mut all = vec![ProductCategory::Other];
        all.extend(Crop::ALL.iter().map(|c| ProductCategory::Grain(*c)));
        all.extend(Crop::ALL.iter().map(|c| ProductCategory::Seed(*c)));
        all.extend(
            FertilizerType::ALL
                .iter()
                .map(|c| ProductCategory::Fertilizer(*c)),
        );
        all.extend(
            SoilAmendmentType::ALL
                .iter()
                .map(|c| ProductCategory::SoilAmendment(*c)),
        );
        all.extend(
            AgrochemicalType::ALL
                .iter()
                .map(|c| ProductCategory::Agrochemical(*c)),
        );
        all.extend(
            BiologicalType::ALL
                .iter()
                .map(|c| ProductCategory::Biological(*c)),
        );
        all.extend(
            FeedType::ALL
                .iter()
                .map(|c| ProductCategory::AnimalFeed(*c)),
        );
        all.extend(
            VeterinaryType::ALL
                .iter()
                .map(|c| ProductCategory::Veterinary(*c)),
        );
        all.extend(FuelType::ALL.iter().map(|c| ProductCategory::Fuel(*c)));
        all.extend(
            LubricantType::ALL
                .iter()
                .map(|c| ProductCategory::Lubricant(*c)),
        );
        all.extend(
            PackagingType::ALL
                .iter()
                .map(|c| ProductCategory::Packaging(*c)),
        );
        all.extend(PartType::ALL.iter().map(|c| ProductCategory::Parts(*c)));
        all.extend(PpeType::ALL.iter().map(|c| ProductCategory::Ppe(*c)));

        for category in all {
            assert_eq!(
                ProductCategory::parse(category.as_str(), category.subcategory()).ok(),
                Some(category)
            );
            assert!(CATEGORIES.contains(&category.as_str()));
        }
    }

    #[test]
    fn a_category_with_sub_items_requires_one_of_its_own() {
        assert!(ProductCategory::parse("grain", None).is_err());
        assert!(ProductCategory::parse("grain", Some("urea")).is_err());
        assert!(ProductCategory::parse("fertilizer", Some("corn")).is_err());
        assert!(ProductCategory::parse("other", Some("other")).is_err());
        assert!(ProductCategory::parse("seeds", Some("corn")).is_err());
    }

    #[test]
    fn units_follow_the_category_and_the_fuel() {
        let grain = ProductCategory::Grain(Crop::Soybean);
        assert!(grain.allows(MeasurementUnit::Kilogram));
        assert!(!grain.allows(MeasurementUnit::Liter));
        assert!(ProductCategory::Seed(Crop::Corn).allows(MeasurementUnit::Unit));
        assert!(!ProductCategory::Seed(Crop::Corn).allows(MeasurementUnit::Liter));
        assert!(ProductCategory::Fuel(FuelType::DieselS10).allows(MeasurementUnit::Liter));
        assert!(!ProductCategory::Fuel(FuelType::DieselS10).allows(MeasurementUnit::Kilogram));
        assert!(ProductCategory::Fuel(FuelType::Lpg).allows(MeasurementUnit::Kilogram));
        assert!(ProductCategory::Fuel(FuelType::Other).allows(MeasurementUnit::Unit));
        assert!(ProductCategory::Other.allows(MeasurementUnit::Liter));
    }

    #[test]
    fn only_grain_has_a_harvest_crop() {
        assert_eq!(
            ProductCategory::Grain(Crop::Corn).grain_crop(),
            Some(Crop::Corn)
        );
        assert_eq!(ProductCategory::Seed(Crop::Corn).grain_crop(), None);
    }
}
