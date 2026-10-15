use shared_kernel::DomainError;

use super::measurement_unit::MeasurementUnit;
use super::sub_items::{
    AgrochemicalType, BiologicalType, FeedType, FertilizerType, FuelType, LubricantType,
    PackagingType, PartType, PpeType, SoilAmendmentType, VeterinaryType, invalid_sub_item,
};
use crate::enterprise::value_objects::crop::Crop;

pub const CATEGORIES: &[&str] = &[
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProductCategory {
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

fn sub_item<T>(value: Option<&str>, parse: fn(&str) -> Option<T>) -> Result<T, DomainError> {
    let value = value.ok_or_else(|| DomainError::Invalid {
        field: "subcategory",
        message: "Informe o tipo do produto.".to_string(),
    })?;
    parse(value).ok_or_else(invalid_sub_item)
}

impl ProductCategory {
    pub fn new(category: &str, subcategory: Option<&str>) -> Result<Self, DomainError> {
        let subcategory = subcategory.filter(|value| !value.is_empty());
        Ok(match category {
            "grain" => ProductCategory::Grain(sub_item(subcategory, Crop::from_text)?),
            "seed" => ProductCategory::Seed(sub_item(subcategory, Crop::from_text)?),
            "fertilizer" => {
                ProductCategory::Fertilizer(sub_item(subcategory, FertilizerType::from_text)?)
            }
            "soil_amendment" => {
                ProductCategory::SoilAmendment(sub_item(subcategory, SoilAmendmentType::from_text)?)
            }
            "agrochemical" => {
                ProductCategory::Agrochemical(sub_item(subcategory, AgrochemicalType::from_text)?)
            }
            "biological" => {
                ProductCategory::Biological(sub_item(subcategory, BiologicalType::from_text)?)
            }
            "animal_feed" => {
                ProductCategory::AnimalFeed(sub_item(subcategory, FeedType::from_text)?)
            }
            "veterinary" => {
                ProductCategory::Veterinary(sub_item(subcategory, VeterinaryType::from_text)?)
            }
            "fuel" => ProductCategory::Fuel(sub_item(subcategory, FuelType::from_text)?),
            "lubricant" => {
                ProductCategory::Lubricant(sub_item(subcategory, LubricantType::from_text)?)
            }
            "packaging" => {
                ProductCategory::Packaging(sub_item(subcategory, PackagingType::from_text)?)
            }
            "parts" => ProductCategory::Parts(sub_item(subcategory, PartType::from_text)?),
            "ppe" => ProductCategory::Ppe(sub_item(subcategory, PpeType::from_text)?),
            "other" => {
                if subcategory.is_some() {
                    return Err(DomainError::Invalid {
                        field: "subcategory",
                        message: "A categoria Outros não tem tipo.".to_string(),
                    });
                }
                ProductCategory::Other
            }
            _ => {
                return Err(DomainError::Invalid {
                    field: "category",
                    message: "Categoria inválida.".to_string(),
                });
            }
        })
    }

    pub fn is_category(value: &str) -> bool {
        CATEGORIES.contains(&value)
    }

    pub fn is_sub_item(value: &str) -> bool {
        CATEGORIES
            .iter()
            .any(|category| ProductCategory::new(category, Some(value)).is_ok())
    }

    pub fn category(&self) -> &'static str {
        match self {
            ProductCategory::Grain(_) => "grain",
            ProductCategory::Seed(_) => "seed",
            ProductCategory::Fertilizer(_) => "fertilizer",
            ProductCategory::SoilAmendment(_) => "soil_amendment",
            ProductCategory::Agrochemical(_) => "agrochemical",
            ProductCategory::Biological(_) => "biological",
            ProductCategory::AnimalFeed(_) => "animal_feed",
            ProductCategory::Veterinary(_) => "veterinary",
            ProductCategory::Fuel(_) => "fuel",
            ProductCategory::Lubricant(_) => "lubricant",
            ProductCategory::Packaging(_) => "packaging",
            ProductCategory::Parts(_) => "parts",
            ProductCategory::Ppe(_) => "ppe",
            ProductCategory::Other => "other",
        }
    }

    pub fn subcategory(&self) -> Option<&'static str> {
        match self {
            ProductCategory::Grain(crop) | ProductCategory::Seed(crop) => Some(crop.as_str()),
            ProductCategory::Fertilizer(item) => Some(item.as_str()),
            ProductCategory::SoilAmendment(item) => Some(item.as_str()),
            ProductCategory::Agrochemical(item) => Some(item.as_str()),
            ProductCategory::Biological(item) => Some(item.as_str()),
            ProductCategory::AnimalFeed(item) => Some(item.as_str()),
            ProductCategory::Veterinary(item) => Some(item.as_str()),
            ProductCategory::Fuel(item) => Some(item.as_str()),
            ProductCategory::Lubricant(item) => Some(item.as_str()),
            ProductCategory::Packaging(item) => Some(item.as_str()),
            ProductCategory::Parts(item) => Some(item.as_str()),
            ProductCategory::Ppe(item) => Some(item.as_str()),
            ProductCategory::Other => None,
        }
    }

    pub fn is_grain(&self) -> bool {
        matches!(self, ProductCategory::Grain(_))
    }

    pub fn grain_crop(&self) -> Option<Crop> {
        match self {
            ProductCategory::Grain(crop) => Some(*crop),
            _ => None,
        }
    }

    pub fn allows(&self, unit: MeasurementUnit) -> bool {
        match self {
            ProductCategory::Grain(_) => unit == MeasurementUnit::Kilogram,
            ProductCategory::Seed(_) => {
                matches!(unit, MeasurementUnit::Kilogram | MeasurementUnit::Unit)
            }
            ProductCategory::Fuel(fuel) => fuel.unit().is_none_or(|allowed| allowed == unit),
            _ => true,
        }
    }

    #[cfg(test)]
    pub fn all() -> Vec<ProductCategory> {
        let mut all = Vec::new();
        all.extend(Crop::ALL.iter().map(|crop| ProductCategory::Grain(*crop)));
        all.extend(Crop::ALL.iter().map(|crop| ProductCategory::Seed(*crop)));
        all.extend(
            FertilizerType::ALL
                .iter()
                .map(|item| ProductCategory::Fertilizer(*item)),
        );
        all.extend(
            SoilAmendmentType::ALL
                .iter()
                .map(|item| ProductCategory::SoilAmendment(*item)),
        );
        all.extend(
            AgrochemicalType::ALL
                .iter()
                .map(|item| ProductCategory::Agrochemical(*item)),
        );
        all.extend(
            BiologicalType::ALL
                .iter()
                .map(|item| ProductCategory::Biological(*item)),
        );
        all.extend(
            FeedType::ALL
                .iter()
                .map(|item| ProductCategory::AnimalFeed(*item)),
        );
        all.extend(
            VeterinaryType::ALL
                .iter()
                .map(|item| ProductCategory::Veterinary(*item)),
        );
        all.extend(
            FuelType::ALL
                .iter()
                .map(|item| ProductCategory::Fuel(*item)),
        );
        all.extend(
            LubricantType::ALL
                .iter()
                .map(|item| ProductCategory::Lubricant(*item)),
        );
        all.extend(
            PackagingType::ALL
                .iter()
                .map(|item| ProductCategory::Packaging(*item)),
        );
        all.extend(
            PartType::ALL
                .iter()
                .map(|item| ProductCategory::Parts(*item)),
        );
        all.extend(PpeType::ALL.iter().map(|item| ProductCategory::Ppe(*item)));
        all.push(ProductCategory::Other);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of(result: Result<ProductCategory, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn every_pair_round_trips_through_its_stored_values() {
        let all = ProductCategory::all();

        assert_eq!(
            all.len(),
            42 * 2 + 24 + 9 + 18 + 5 + 17 + 9 + 13 + 8 + 10 + 16 + 9 + 1
        );
        for category in all {
            assert_eq!(
                ProductCategory::new(category.category(), category.subcategory()).unwrap(),
                category
            );
        }
    }

    #[test]
    fn every_category_but_other_requires_a_sub_item() {
        for category in CATEGORIES.iter().filter(|category| **category != "other") {
            assert_eq!(
                field_of(ProductCategory::new(category, None)),
                "subcategory"
            );
            assert_eq!(
                field_of(ProductCategory::new(category, Some(""))),
                "subcategory"
            );
        }
    }

    #[test]
    fn other_takes_no_sub_item() {
        assert_eq!(
            ProductCategory::new("other", None).unwrap(),
            ProductCategory::Other
        );
        assert_eq!(
            field_of(ProductCategory::new("other", Some("other"))),
            "subcategory"
        );
    }

    #[test]
    fn a_sub_item_of_another_category_is_refused() {
        assert_eq!(
            field_of(ProductCategory::new("grain", Some("urea"))),
            "subcategory"
        );
        assert_eq!(
            field_of(ProductCategory::new("fuel", Some("soybean"))),
            "subcategory"
        );
    }

    #[test]
    fn an_unknown_category_is_refused_on_the_category_field() {
        assert_eq!(
            field_of(ProductCategory::new("graos", Some("corn"))),
            "category"
        );
    }

    #[test]
    fn grain_is_kept_only_in_kilograms() {
        let grain = ProductCategory::Grain(Crop::Soybean);

        assert!(grain.allows(MeasurementUnit::Kilogram));
        assert!(!grain.allows(MeasurementUnit::Liter));
        assert!(!grain.allows(MeasurementUnit::Unit));
    }

    #[test]
    fn seed_is_kept_in_kilograms_or_units() {
        let seed = ProductCategory::Seed(Crop::Corn);

        assert!(seed.allows(MeasurementUnit::Kilogram));
        assert!(seed.allows(MeasurementUnit::Unit));
        assert!(!seed.allows(MeasurementUnit::Liter));
    }

    #[test]
    fn a_fuel_sets_the_unit_and_other_fuel_allows_any() {
        assert!(ProductCategory::Fuel(FuelType::DieselS10).allows(MeasurementUnit::Liter));
        assert!(!ProductCategory::Fuel(FuelType::DieselS10).allows(MeasurementUnit::Kilogram));
        assert!(ProductCategory::Fuel(FuelType::Lpg).allows(MeasurementUnit::Kilogram));
        assert!(!ProductCategory::Fuel(FuelType::Lpg).allows(MeasurementUnit::Liter));
        assert!(ProductCategory::Fuel(FuelType::Other).allows(MeasurementUnit::Unit));
    }

    #[test]
    fn the_other_categories_allow_any_unit() {
        for unit in MeasurementUnit::ALL {
            assert!(ProductCategory::Fertilizer(FertilizerType::Urea).allows(*unit));
            assert!(ProductCategory::Other.allows(*unit));
        }
    }

    #[test]
    fn only_grain_has_a_crop_for_harvests() {
        assert_eq!(
            ProductCategory::Grain(Crop::Soybean).grain_crop(),
            Some(Crop::Soybean)
        );
        assert_eq!(ProductCategory::Seed(Crop::Soybean).grain_crop(), None);
        assert!(ProductCategory::Grain(Crop::Corn).is_grain());
        assert!(!ProductCategory::Seed(Crop::Corn).is_grain());
    }

    #[test]
    fn knows_the_categories_and_sub_items() {
        assert!(ProductCategory::is_category("animal_feed"));
        assert!(!ProductCategory::is_category("feed"));
        assert!(ProductCategory::is_sub_item("feed"));
        assert!(ProductCategory::is_sub_item("other"));
        assert!(!ProductCategory::is_sub_item("diesel"));
    }
}
