macro_rules! sub_item {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub(crate) enum $name {
            $($variant,)+
        }

        impl $name {
            #[cfg(test)]
            pub(crate) const ALL: &'static [$name] = &[$(Self::$variant,)+];

            pub(crate) fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            pub(crate) fn parse(value: &str) -> Option<Self> {
                match value {
                    $($text => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

sub_item!(Crop {
    Corn => "corn",
    Popcorn => "popcorn",
    Wheat => "wheat",
    Rice => "rice",
    Sorghum => "sorghum",
    WhiteOat => "white_oat",
    BlackOat => "black_oat",
    Barley => "barley",
    Rye => "rye",
    Triticale => "triticale",
    PearlMillet => "pearl_millet",
    Buckwheat => "buckwheat",
    CanarySeed => "canary_seed",
    Quinoa => "quinoa",
    Soybean => "soybean",
    Sunflower => "sunflower",
    Canola => "canola",
    Peanut => "peanut",
    Sesame => "sesame",
    Flaxseed => "flaxseed",
    Cottonseed => "cottonseed",
    CastorBean => "castor_bean",
    Crambe => "crambe",
    Chia => "chia",
    Bean => "bean",
    Cowpea => "cowpea",
    MungBean => "mung_bean",
    Pea => "pea",
    Lentil => "lentil",
    Chickpea => "chickpea",
    Coffee => "coffee",
    Cocoa => "cocoa",
    Brachiaria => "brachiaria",
    Panicum => "panicum",
    ForageRadish => "forage_radish",
    Crotalaria => "crotalaria",
    Ryegrass => "ryegrass",
    Vetch => "vetch",
    Lupin => "lupin",
    PigeonPea => "pigeon_pea",
    JackBean => "jack_bean",
    VelvetBean => "velvet_bean",
});

sub_item!(FertilizerType {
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

sub_item!(SoilAmendmentType {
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

sub_item!(AgrochemicalType {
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

sub_item!(BiologicalType {
    Inoculant => "inoculant",
    BiologicalControl => "biological_control",
    Macrobiological => "macrobiological",
    Biostimulant => "biostimulant",
    Other => "other",
});

sub_item!(FeedType {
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

sub_item!(VeterinaryType {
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

sub_item!(FuelType {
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

sub_item!(LubricantType {
    EngineOil => "engine_oil",
    HydraulicOil => "hydraulic_oil",
    TransmissionOil => "transmission_oil",
    TwoStrokeOil => "two_stroke_oil",
    Grease => "grease",
    Coolant => "coolant",
    BrakeFluid => "brake_fluid",
    Other => "other",
});

sub_item!(PackagingType {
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

sub_item!(PartType {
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

sub_item!(PpeType {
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

impl FuelType {
    pub(crate) fn unit(&self) -> Option<super::MeasurementUnit> {
        match self {
            Self::DieselS10
            | Self::DieselS500
            | Self::Gasoline
            | Self::AdditizedGasoline
            | Self::Ethanol
            | Self::AviationGasoline
            | Self::Arla32 => Some(super::MeasurementUnit::Liter),
            Self::Lpg | Self::Firewood | Self::WoodChips | Self::WoodPellets | Self::RiceHusk => {
                Some(super::MeasurementUnit::Kilogram)
            }
            Self::Other => None,
        }
    }
}
