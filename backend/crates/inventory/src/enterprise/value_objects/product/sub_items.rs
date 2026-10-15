use super::measurement_unit::MeasurementUnit;

const MESSAGE: &str = "Tipo inválido para esta categoria.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FertilizerType {
    Urea,
    AmmoniumSulfate,
    AmmoniumNitrate,
    CalciumAmmoniumNitrate,
    CalciumNitrate,
    Uan,
    Map,
    Dap,
    SingleSuperphosphate,
    TripleSuperphosphate,
    ReactivePhosphateRock,
    Thermophosphate,
    PotassiumChloride,
    PotassiumSulfate,
    PotassiumNitrate,
    NpkFormulated,
    Organomineral,
    Organic,
    Foliar,
    Micronutrients,
    ElementalSulfur,
    Biofertilizer,
    Remineralizer,
    Other,
}

text_enum!(FertilizerType, "subcategory", "Tipo inválido para esta categoria.", {
    Urea => "urea",
    AmmoniumSulfate => "ammonium_sulfate",
    AmmoniumNitrate => "ammonium_nitrate",
    CalciumAmmoniumNitrate => "calcium_ammonium_nitrate",
    CalciumNitrate => "calcium_nitrate",
    Uan => "uan",
    Map => "map",
    Dap => "dap",
    SingleSuperphosphate => "single_superphosphate",
    TripleSuperphosphate => "triple_superphosphate",
    ReactivePhosphateRock => "reactive_phosphate_rock",
    Thermophosphate => "thermophosphate",
    PotassiumChloride => "potassium_chloride",
    PotassiumSulfate => "potassium_sulfate",
    PotassiumNitrate => "potassium_nitrate",
    NpkFormulated => "npk_formulated",
    Organomineral => "organomineral",
    Organic => "organic",
    Foliar => "foliar",
    Micronutrients => "micronutrients",
    ElementalSulfur => "elemental_sulfur",
    Biofertilizer => "biofertilizer",
    Remineralizer => "remineralizer",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoilAmendmentType {
    DolomiticLimestone,
    CalciticLimestone,
    MagnesianLimestone,
    CalcinedLimestone,
    AgriculturalGypsum,
    Quicklime,
    HydratedLime,
    CalciumMagnesiumSilicate,
    Other,
}

text_enum!(SoilAmendmentType, "subcategory", "Tipo inválido para esta categoria.", {
    DolomiticLimestone => "dolomitic_limestone",
    CalciticLimestone => "calcitic_limestone",
    MagnesianLimestone => "magnesian_limestone",
    CalcinedLimestone => "calcined_limestone",
    AgriculturalGypsum => "agricultural_gypsum",
    Quicklime => "quicklime",
    HydratedLime => "hydrated_lime",
    CalciumMagnesiumSilicate => "calcium_magnesium_silicate",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgrochemicalType {
    Herbicide,
    Insecticide,
    Fungicide,
    Acaricide,
    Nematicide,
    Bactericide,
    Formicide,
    Termiticide,
    Molluscicide,
    Rodenticide,
    Fumigant,
    Desiccant,
    Defoliant,
    GrowthRegulator,
    SeedTreatment,
    Adjuvant,
    Pheromone,
    Other,
}

text_enum!(AgrochemicalType, "subcategory", "Tipo inválido para esta categoria.", {
    Herbicide => "herbicide",
    Insecticide => "insecticide",
    Fungicide => "fungicide",
    Acaricide => "acaricide",
    Nematicide => "nematicide",
    Bactericide => "bactericide",
    Formicide => "formicide",
    Termiticide => "termiticide",
    Molluscicide => "molluscicide",
    Rodenticide => "rodenticide",
    Fumigant => "fumigant",
    Desiccant => "desiccant",
    Defoliant => "defoliant",
    GrowthRegulator => "growth_regulator",
    SeedTreatment => "seed_treatment",
    Adjuvant => "adjuvant",
    Pheromone => "pheromone",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BiologicalType {
    Inoculant,
    BiologicalControl,
    Macrobiological,
    Biostimulant,
    Other,
}

text_enum!(BiologicalType, "subcategory", "Tipo inválido para esta categoria.", {
    Inoculant => "inoculant",
    BiologicalControl => "biological_control",
    Macrobiological => "macrobiological",
    Biostimulant => "biostimulant",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeedType {
    Feed,
    Concentrate,
    Premix,
    MineralSalt,
    ProteinSupplement,
    EnergySupplement,
    FeedAdditive,
    Silage,
    Hay,
    SoybeanMeal,
    WheatBran,
    SoybeanHulls,
    Ddg,
    CottonseedCake,
    CornGluten,
    CrackedCorn,
    Other,
}

text_enum!(FeedType, "subcategory", "Tipo inválido para esta categoria.", {
    Feed => "feed",
    Concentrate => "concentrate",
    Premix => "premix",
    MineralSalt => "mineral_salt",
    ProteinSupplement => "protein_supplement",
    EnergySupplement => "energy_supplement",
    FeedAdditive => "feed_additive",
    Silage => "silage",
    Hay => "hay",
    SoybeanMeal => "soybean_meal",
    WheatBran => "wheat_bran",
    SoybeanHulls => "soybean_hulls",
    Ddg => "ddg",
    CottonseedCake => "cottonseed_cake",
    CornGluten => "corn_gluten",
    CrackedCorn => "cracked_corn",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VeterinaryType {
    Vaccine,
    Dewormer,
    Antibiotic,
    Ectoparasiticide,
    AntiInflammatory,
    Hormone,
    Vitamin,
    VeterinarySupplies,
    Other,
}

text_enum!(VeterinaryType, "subcategory", "Tipo inválido para esta categoria.", {
    Vaccine => "vaccine",
    Dewormer => "dewormer",
    Antibiotic => "antibiotic",
    Ectoparasiticide => "ectoparasiticide",
    AntiInflammatory => "anti_inflammatory",
    Hormone => "hormone",
    Vitamin => "vitamin",
    VeterinarySupplies => "veterinary_supplies",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FuelType {
    DieselS10,
    DieselS500,
    Gasoline,
    AdditizedGasoline,
    Ethanol,
    AviationGasoline,
    Arla32,
    Lpg,
    Firewood,
    WoodChips,
    WoodPellets,
    RiceHusk,
    Other,
}

text_enum!(FuelType, "subcategory", "Tipo inválido para esta categoria.", {
    DieselS10 => "diesel_s10",
    DieselS500 => "diesel_s500",
    Gasoline => "gasoline",
    AdditizedGasoline => "additized_gasoline",
    Ethanol => "ethanol",
    AviationGasoline => "aviation_gasoline",
    Arla32 => "arla32",
    Lpg => "lpg",
    Firewood => "firewood",
    WoodChips => "wood_chips",
    WoodPellets => "wood_pellets",
    RiceHusk => "rice_husk",
    Other => "other",
});

impl FuelType {
    pub fn unit(&self) -> Option<MeasurementUnit> {
        match self {
            FuelType::DieselS10
            | FuelType::DieselS500
            | FuelType::Gasoline
            | FuelType::AdditizedGasoline
            | FuelType::Ethanol
            | FuelType::AviationGasoline
            | FuelType::Arla32 => Some(MeasurementUnit::Liter),
            FuelType::Lpg
            | FuelType::Firewood
            | FuelType::WoodChips
            | FuelType::WoodPellets
            | FuelType::RiceHusk => Some(MeasurementUnit::Kilogram),
            FuelType::Other => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LubricantType {
    EngineOil,
    HydraulicOil,
    TransmissionOil,
    TwoStrokeOil,
    Grease,
    Coolant,
    BrakeFluid,
    Other,
}

text_enum!(LubricantType, "subcategory", "Tipo inválido para esta categoria.", {
    EngineOil => "engine_oil",
    HydraulicOil => "hydraulic_oil",
    TransmissionOil => "transmission_oil",
    TwoStrokeOil => "two_stroke_oil",
    Grease => "grease",
    Coolant => "coolant",
    BrakeFluid => "brake_fluid",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PackagingType {
    Bag,
    BigBag,
    SiloBag,
    Tarp,
    StretchFilm,
    Twine,
    Pallet,
    Drum,
    Label,
    Other,
}

text_enum!(PackagingType, "subcategory", "Tipo inválido para esta categoria.", {
    Bag => "bag",
    BigBag => "big_bag",
    SiloBag => "silo_bag",
    Tarp => "tarp",
    StretchFilm => "stretch_film",
    Twine => "twine",
    Pallet => "pallet",
    Drum => "drum",
    Label => "label",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartType {
    Filter,
    Tire,
    Belt,
    Bearing,
    Chain,
    ElevatorBucket,
    Fastener,
    Hose,
    Battery,
    Blade,
    Seal,
    ElectricMotor,
    ElectricalMaterial,
    Sensor,
    Tool,
    Other,
}

text_enum!(PartType, "subcategory", "Tipo inválido para esta categoria.", {
    Filter => "filter",
    Tire => "tire",
    Belt => "belt",
    Bearing => "bearing",
    Chain => "chain",
    ElevatorBucket => "elevator_bucket",
    Fastener => "fastener",
    Hose => "hose",
    Battery => "battery",
    Blade => "blade",
    Seal => "seal",
    ElectricMotor => "electric_motor",
    ElectricalMaterial => "electrical_material",
    Sensor => "sensor",
    Tool => "tool",
    Other => "other",
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PpeType {
    Gloves,
    Respirator,
    Goggles,
    Boots,
    Helmet,
    ProtectiveClothing,
    HearingProtection,
    SafetyHarness,
    Other,
}

text_enum!(PpeType, "subcategory", "Tipo inválido para esta categoria.", {
    Gloves => "gloves",
    Respirator => "respirator",
    Goggles => "goggles",
    Boots => "boots",
    Helmet => "helmet",
    ProtectiveClothing => "protective_clothing",
    HearingProtection => "hearing_protection",
    SafetyHarness => "safety_harness",
    Other => "other",
});

pub fn invalid_sub_item() -> shared_kernel::DomainError {
    shared_kernel::DomainError::Invalid {
        field: "subcategory",
        message: MESSAGE.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_list_but_crop_ends_with_other() {
        assert_eq!(FertilizerType::ALL.last(), Some(&FertilizerType::Other));
        assert_eq!(
            SoilAmendmentType::ALL.last(),
            Some(&SoilAmendmentType::Other)
        );
        assert_eq!(AgrochemicalType::ALL.last(), Some(&AgrochemicalType::Other));
        assert_eq!(BiologicalType::ALL.last(), Some(&BiologicalType::Other));
        assert_eq!(FeedType::ALL.last(), Some(&FeedType::Other));
        assert_eq!(VeterinaryType::ALL.last(), Some(&VeterinaryType::Other));
        assert_eq!(FuelType::ALL.last(), Some(&FuelType::Other));
        assert_eq!(LubricantType::ALL.last(), Some(&LubricantType::Other));
        assert_eq!(PackagingType::ALL.last(), Some(&PackagingType::Other));
        assert_eq!(PartType::ALL.last(), Some(&PartType::Other));
        assert_eq!(PpeType::ALL.last(), Some(&PpeType::Other));
    }

    #[test]
    fn the_lists_have_the_sizes_of_the_doc() {
        assert_eq!(FertilizerType::ALL.len(), 24);
        assert_eq!(SoilAmendmentType::ALL.len(), 9);
        assert_eq!(AgrochemicalType::ALL.len(), 18);
        assert_eq!(BiologicalType::ALL.len(), 5);
        assert_eq!(FeedType::ALL.len(), 17);
        assert_eq!(VeterinaryType::ALL.len(), 9);
        assert_eq!(FuelType::ALL.len(), 13);
        assert_eq!(LubricantType::ALL.len(), 8);
        assert_eq!(PackagingType::ALL.len(), 10);
        assert_eq!(PartType::ALL.len(), 16);
        assert_eq!(PpeType::ALL.len(), 9);
    }

    #[test]
    fn each_fuel_sets_its_unit_except_other() {
        assert_eq!(FuelType::DieselS10.unit(), Some(MeasurementUnit::Liter));
        assert_eq!(FuelType::Arla32.unit(), Some(MeasurementUnit::Liter));
        assert_eq!(FuelType::Lpg.unit(), Some(MeasurementUnit::Kilogram));
        assert_eq!(FuelType::RiceHusk.unit(), Some(MeasurementUnit::Kilogram));
        assert_eq!(FuelType::Other.unit(), None);
    }

    const DOC: &str = include_str!("../../../../docs/product-categories.md");

    fn doc_rows(section: &str) -> Vec<Vec<String>> {
        let heading = format!("## {section}");
        let body = DOC
            .split("\n## ")
            .map(|part| format!("## {}", part.trim_start_matches("## ")))
            .find(|part| part.lines().next() == Some(heading.as_str()))
            .unwrap_or_else(|| panic!("no section {section} in the doc"));
        body.lines()
            .filter(|line| line.starts_with("| `"))
            .map(|line| {
                line.trim_matches('|')
                    .split('|')
                    .map(|cell| cell.trim().trim_matches('`').to_string())
                    .collect()
            })
            .collect()
    }

    fn stored_in_the_doc(section: &str) -> Vec<String> {
        doc_rows(section)
            .into_iter()
            .map(|row| row[1].clone())
            .collect()
    }

    fn stored_in_the_code<T: Copy>(all: &[T], as_str: fn(&T) -> &'static str) -> Vec<String> {
        all.iter().map(|item| as_str(item).to_string()).collect()
    }

    #[test]
    fn every_list_stores_exactly_the_values_of_the_doc_in_the_same_order() {
        use crate::enterprise::value_objects::crop::Crop;

        assert_eq!(
            stored_in_the_code(Crop::ALL, |item| item.as_str()),
            stored_in_the_doc("Crop")
        );
        assert_eq!(
            stored_in_the_code(FertilizerType::ALL, |item| item.as_str()),
            stored_in_the_doc("FertilizerType")
        );
        assert_eq!(
            stored_in_the_code(SoilAmendmentType::ALL, |item| item.as_str()),
            stored_in_the_doc("SoilAmendmentType")
        );
        assert_eq!(
            stored_in_the_code(AgrochemicalType::ALL, |item| item.as_str()),
            stored_in_the_doc("AgrochemicalType")
        );
        assert_eq!(
            stored_in_the_code(BiologicalType::ALL, |item| item.as_str()),
            stored_in_the_doc("BiologicalType")
        );
        assert_eq!(
            stored_in_the_code(FeedType::ALL, |item| item.as_str()),
            stored_in_the_doc("FeedType")
        );
        assert_eq!(
            stored_in_the_code(VeterinaryType::ALL, |item| item.as_str()),
            stored_in_the_doc("VeterinaryType")
        );
        assert_eq!(
            stored_in_the_code(FuelType::ALL, |item| item.as_str()),
            stored_in_the_doc("FuelType")
        );
        assert_eq!(
            stored_in_the_code(LubricantType::ALL, |item| item.as_str()),
            stored_in_the_doc("LubricantType")
        );
        assert_eq!(
            stored_in_the_code(PackagingType::ALL, |item| item.as_str()),
            stored_in_the_doc("PackagingType")
        );
        assert_eq!(
            stored_in_the_code(PartType::ALL, |item| item.as_str()),
            stored_in_the_doc("PartType")
        );
        assert_eq!(
            stored_in_the_code(PpeType::ALL, |item| item.as_str()),
            stored_in_the_doc("PpeType")
        );
    }

    #[test]
    fn every_fuel_has_the_unit_of_the_doc() {
        for (item, row) in FuelType::ALL.iter().zip(doc_rows("FuelType")) {
            let unit = item.unit().map(|unit| match unit {
                MeasurementUnit::Liter => "Liter",
                MeasurementUnit::Kilogram => "Kilogram",
                MeasurementUnit::Unit => "Unit",
            });
            assert_eq!(unit.unwrap_or("any"), row[3], "{}", row[1]);
        }
    }
}
