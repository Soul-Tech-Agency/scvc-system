use shared_kernel::value_objects::{MovementKind, TransferPurpose};

use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;
use crate::enterprise::value_objects::movement::origin::OriginKind;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;
use crate::enterprise::value_objects::product::sub_items::{
    AgrochemicalType, BiologicalType, FeedType, FertilizerType, FuelType, LubricantType,
    PackagingType, PartType, PpeType, SoilAmendmentType, VeterinaryType,
};

const OTHERS: &str = "Outros";

pub fn category(category: ProductCategory) -> &'static str {
    match category {
        ProductCategory::Grain(_) => "Grãos",
        ProductCategory::Seed(_) => "Sementes",
        ProductCategory::Fertilizer(_) => "Fertilizantes",
        ProductCategory::SoilAmendment(_) => "Corretivos de solo",
        ProductCategory::Agrochemical(_) => "Defensivos agrícolas",
        ProductCategory::Biological(_) => "Biológicos e inoculantes",
        ProductCategory::AnimalFeed(_) => "Rações e nutrição animal",
        ProductCategory::Veterinary(_) => "Saúde animal",
        ProductCategory::Fuel(_) => "Combustíveis",
        ProductCategory::Lubricant(_) => "Lubrificantes",
        ProductCategory::Packaging(_) => "Embalagens",
        ProductCategory::Parts(_) => "Peças e manutenção",
        ProductCategory::Ppe(_) => "EPI",
        ProductCategory::Other => OTHERS,
    }
}

pub fn sub_item(category: ProductCategory) -> Option<&'static str> {
    Some(match category {
        ProductCategory::Grain(value) | ProductCategory::Seed(value) => crop(value),
        ProductCategory::Fertilizer(value) => fertilizer(value),
        ProductCategory::SoilAmendment(value) => soil_amendment(value),
        ProductCategory::Agrochemical(value) => agrochemical(value),
        ProductCategory::Biological(value) => biological(value),
        ProductCategory::AnimalFeed(value) => feed(value),
        ProductCategory::Veterinary(value) => veterinary(value),
        ProductCategory::Fuel(value) => fuel(value),
        ProductCategory::Lubricant(value) => lubricant(value),
        ProductCategory::Packaging(value) => packaging(value),
        ProductCategory::Parts(value) => part(value),
        ProductCategory::Ppe(value) => ppe(value),
        ProductCategory::Other => return None,
    })
}

pub fn unit(unit: MeasurementUnit) -> &'static str {
    match unit {
        MeasurementUnit::Kilogram => "kg",
        MeasurementUnit::Liter => "L",
        MeasurementUnit::Unit => "un",
    }
}

pub fn kind(kind: MovementKind) -> &'static str {
    match kind {
        MovementKind::Entry => "Entrada",
        MovementKind::Exit => "Saída",
        MovementKind::Transfer => "Transferência",
        MovementKind::Adjustment => "Ajuste",
        MovementKind::Loss => "Perda",
        MovementKind::Reversal => "Estorno",
    }
}

pub fn origin(origin: OriginKind) -> &'static str {
    match origin {
        OriginKind::Manual => "Manual",
        OriginKind::Ticket => "Ticket",
        OriginKind::Purchase => "Compra",
        OriginKind::InputPurchase => "Compra de insumo",
        OriginKind::HarvestClosing => "Fechamento de safra",
        OriginKind::FieldApplication => "Aplicação na lavoura",
        OriginKind::Reversal => "Estorno",
        OriginKind::GrainDebtAction => "Dívida de grão",
        OriginKind::TicketResidue => "Resíduo da limpeza",
    }
}

pub fn purpose(purpose: TransferPurpose) -> &'static str {
    match purpose {
        TransferPurpose::Purchase => "Compra",
        TransferPurpose::Sale => "Venda",
        TransferPurpose::Correction => "Correção",
        TransferPurpose::DebtWaived => "Dívida de grão não cobrada",
    }
}

pub fn grain_debt_action(kind: GrainDebtActionKind) -> &'static str {
    match kind {
        GrainDebtActionKind::Charge => "Cobrada",
        GrainDebtActionKind::Waive => "Não cobrada",
        GrainDebtActionKind::Offset => "Quitada com grão",
    }
}

pub fn season(season: HarvestSeason) -> &'static str {
    match season {
        HarvestSeason::First => "1ª safra (verão)",
        HarvestSeason::Second => "2ª safra (safrinha)",
        HarvestSeason::Third => "3ª safra (inverno)",
    }
}

pub fn crop(crop: Crop) -> &'static str {
    match crop {
        Crop::Corn => "Milho",
        Crop::Popcorn => "Milho pipoca",
        Crop::Wheat => "Trigo",
        Crop::Rice => "Arroz",
        Crop::Sorghum => "Sorgo",
        Crop::WhiteOat => "Aveia branca",
        Crop::BlackOat => "Aveia preta",
        Crop::Barley => "Cevada",
        Crop::Rye => "Centeio",
        Crop::Triticale => "Triticale",
        Crop::PearlMillet => "Milheto",
        Crop::Buckwheat => "Trigo-sarraceno",
        Crop::CanarySeed => "Alpiste",
        Crop::Quinoa => "Quinoa",
        Crop::Soybean => "Soja",
        Crop::Sunflower => "Girassol",
        Crop::Canola => "Canola",
        Crop::Peanut => "Amendoim",
        Crop::Sesame => "Gergelim",
        Crop::Flaxseed => "Linhaça",
        Crop::Cottonseed => "Caroço de algodão",
        Crop::CastorBean => "Mamona",
        Crop::Crambe => "Crambe",
        Crop::Chia => "Chia",
        Crop::Bean => "Feijão",
        Crop::Cowpea => "Feijão-caupi",
        Crop::MungBean => "Feijão-mungo",
        Crop::Pea => "Ervilha",
        Crop::Lentil => "Lentilha",
        Crop::Chickpea => "Grão-de-bico",
        Crop::Coffee => "Café",
        Crop::Cocoa => "Cacau",
        Crop::Brachiaria => "Braquiária",
        Crop::Panicum => "Capim Panicum (mombaça, tanzânia)",
        Crop::ForageRadish => "Nabo forrageiro",
        Crop::Crotalaria => "Crotalária",
        Crop::Ryegrass => "Azevém",
        Crop::Vetch => "Ervilhaca",
        Crop::Lupin => "Tremoço",
        Crop::PigeonPea => "Feijão-guandu",
        Crop::JackBean => "Feijão-de-porco",
        Crop::VelvetBean => "Mucuna",
    }
}

fn fertilizer(value: FertilizerType) -> &'static str {
    match value {
        FertilizerType::Urea => "Ureia",
        FertilizerType::AmmoniumSulfate => "Sulfato de amônio",
        FertilizerType::AmmoniumNitrate => "Nitrato de amônio",
        FertilizerType::CalciumAmmoniumNitrate => "Nitrato de amônio e cálcio",
        FertilizerType::CalciumNitrate => "Nitrato de cálcio",
        FertilizerType::Uan => "UAN (solução de ureia e nitrato de amônio)",
        FertilizerType::Map => "MAP (fosfato monoamônico)",
        FertilizerType::Dap => "DAP (fosfato diamônico)",
        FertilizerType::SingleSuperphosphate => "Superfosfato simples",
        FertilizerType::TripleSuperphosphate => "Superfosfato triplo",
        FertilizerType::ReactivePhosphateRock => "Fosfato natural reativo",
        FertilizerType::Thermophosphate => "Termofosfato",
        FertilizerType::PotassiumChloride => "Cloreto de potássio (KCl)",
        FertilizerType::PotassiumSulfate => "Sulfato de potássio",
        FertilizerType::PotassiumNitrate => "Nitrato de potássio",
        FertilizerType::NpkFormulated => "NPK formulado",
        FertilizerType::Organomineral => "Organomineral",
        FertilizerType::Organic => "Orgânico (esterco, cama de aviário, composto)",
        FertilizerType::Foliar => "Foliar",
        FertilizerType::Micronutrients => "Micronutrientes",
        FertilizerType::ElementalSulfur => "Enxofre elementar",
        FertilizerType::Biofertilizer => "Biofertilizante",
        FertilizerType::Remineralizer => "Remineralizador (pó de rocha)",
        FertilizerType::Other => OTHERS,
    }
}

fn soil_amendment(value: SoilAmendmentType) -> &'static str {
    match value {
        SoilAmendmentType::DolomiticLimestone => "Calcário dolomítico",
        SoilAmendmentType::CalciticLimestone => "Calcário calcítico",
        SoilAmendmentType::MagnesianLimestone => "Calcário magnesiano",
        SoilAmendmentType::CalcinedLimestone => "Calcário calcinado",
        SoilAmendmentType::AgriculturalGypsum => "Gesso agrícola",
        SoilAmendmentType::Quicklime => "Cal virgem",
        SoilAmendmentType::HydratedLime => "Cal hidratada",
        SoilAmendmentType::CalciumMagnesiumSilicate => "Silicato de cálcio e magnésio (escória)",
        SoilAmendmentType::Other => OTHERS,
    }
}

fn agrochemical(value: AgrochemicalType) -> &'static str {
    match value {
        AgrochemicalType::Herbicide => "Herbicida",
        AgrochemicalType::Insecticide => "Inseticida",
        AgrochemicalType::Fungicide => "Fungicida",
        AgrochemicalType::Acaricide => "Acaricida",
        AgrochemicalType::Nematicide => "Nematicida",
        AgrochemicalType::Bactericide => "Bactericida",
        AgrochemicalType::Formicide => "Formicida",
        AgrochemicalType::Termiticide => "Cupinicida",
        AgrochemicalType::Molluscicide => "Moluscicida",
        AgrochemicalType::Rodenticide => "Raticida",
        AgrochemicalType::Fumigant => "Fumigante (expurgo de grãos)",
        AgrochemicalType::Desiccant => "Dessecante",
        AgrochemicalType::Defoliant => "Desfolhante",
        AgrochemicalType::GrowthRegulator => "Regulador de crescimento",
        AgrochemicalType::SeedTreatment => "Tratamento de sementes",
        AgrochemicalType::Adjuvant => "Adjuvante",
        AgrochemicalType::Pheromone => "Feromônio",
        AgrochemicalType::Other => OTHERS,
    }
}

fn biological(value: BiologicalType) -> &'static str {
    match value {
        BiologicalType::Inoculant => "Inoculante",
        BiologicalType::BiologicalControl => "Controle biológico (fungos, bactérias, vírus)",
        BiologicalType::Macrobiological => "Macrobiológico (insetos e ácaros benéficos)",
        BiologicalType::Biostimulant => "Bioestimulante",
        BiologicalType::Other => OTHERS,
    }
}

fn feed(value: FeedType) -> &'static str {
    match value {
        FeedType::Feed => "Ração",
        FeedType::Concentrate => "Concentrado",
        FeedType::Premix => "Núcleo (premix)",
        FeedType::MineralSalt => "Sal mineral",
        FeedType::ProteinSupplement => "Suplemento proteico (proteinado)",
        FeedType::EnergySupplement => "Suplemento energético",
        FeedType::FeedAdditive => "Aditivos e vitaminas",
        FeedType::Silage => "Silagem",
        FeedType::Hay => "Feno",
        FeedType::SoybeanMeal => "Farelo de soja",
        FeedType::WheatBran => "Farelo de trigo",
        FeedType::SoybeanHulls => "Casca de soja",
        FeedType::Ddg => "DDG / DDGS",
        FeedType::CottonseedCake => "Torta de algodão",
        FeedType::CornGluten => "Glúten de milho",
        FeedType::CrackedCorn => "Quirera de milho",
        FeedType::Other => OTHERS,
    }
}

fn veterinary(value: VeterinaryType) -> &'static str {
    match value {
        VeterinaryType::Vaccine => "Vacinas",
        VeterinaryType::Dewormer => "Vermífugos",
        VeterinaryType::Antibiotic => "Antibióticos",
        VeterinaryType::Ectoparasiticide => "Carrapaticidas e ectoparasiticidas",
        VeterinaryType::AntiInflammatory => "Anti-inflamatórios",
        VeterinaryType::Hormone => "Hormônios (reprodução e IATF)",
        VeterinaryType::Vitamin => "Vitaminas",
        VeterinaryType::VeterinarySupplies => {
            "Material veterinário (seringas, agulhas, aplicadores)"
        }
        VeterinaryType::Other => OTHERS,
    }
}

fn fuel(value: FuelType) -> &'static str {
    match value {
        FuelType::DieselS10 => "Diesel S10",
        FuelType::DieselS500 => "Diesel S500",
        FuelType::Gasoline => "Gasolina comum",
        FuelType::AdditizedGasoline => "Gasolina aditivada",
        FuelType::Ethanol => "Etanol",
        FuelType::AviationGasoline => "Gasolina de aviação",
        FuelType::Arla32 => "ARLA 32",
        FuelType::Lpg => "GLP (gás)",
        FuelType::Firewood => "Lenha",
        FuelType::WoodChips => "Cavaco de madeira",
        FuelType::WoodPellets => "Pellet de madeira",
        FuelType::RiceHusk => "Casca de arroz",
        FuelType::Other => OTHERS,
    }
}

fn lubricant(value: LubricantType) -> &'static str {
    match value {
        LubricantType::EngineOil => "Óleo de motor",
        LubricantType::HydraulicOil => "Óleo hidráulico",
        LubricantType::TransmissionOil => "Óleo de transmissão e engrenagens",
        LubricantType::TwoStrokeOil => "Óleo 2 tempos",
        LubricantType::Grease => "Graxa",
        LubricantType::Coolant => "Aditivo de arrefecimento",
        LubricantType::BrakeFluid => "Fluido de freio",
        LubricantType::Other => OTHERS,
    }
}

fn packaging(value: PackagingType) -> &'static str {
    match value {
        PackagingType::Bag => "Sacaria",
        PackagingType::BigBag => "Big bag",
        PackagingType::SiloBag => "Silo bolsa",
        PackagingType::Tarp => "Lona",
        PackagingType::StretchFilm => "Filme stretch",
        PackagingType::Twine => "Barbante e linha de costura",
        PackagingType::Pallet => "Palete",
        PackagingType::Drum => "Bombona e tambor",
        PackagingType::Label => "Etiquetas",
        PackagingType::Other => OTHERS,
    }
}

fn part(value: PartType) -> &'static str {
    match value {
        PartType::Filter => "Filtros",
        PartType::Tire => "Pneus",
        PartType::Belt => "Correias",
        PartType::Bearing => "Rolamentos",
        PartType::Chain => "Correntes",
        PartType::ElevatorBucket => "Canecas de elevador",
        PartType::Fastener => "Parafusos e fixadores",
        PartType::Hose => "Mangueiras",
        PartType::Battery => "Baterias",
        PartType::Blade => "Facas e lâminas",
        PartType::Seal => "Retentores e vedações",
        PartType::ElectricMotor => "Motores elétricos",
        PartType::ElectricalMaterial => "Material elétrico",
        PartType::Sensor => "Sensores e termometria",
        PartType::Tool => "Ferramentas",
        PartType::Other => OTHERS,
    }
}

fn ppe(value: PpeType) -> &'static str {
    match value {
        PpeType::Gloves => "Luvas",
        PpeType::Respirator => "Máscaras e respiradores",
        PpeType::Goggles => "Óculos de proteção",
        PpeType::Boots => "Botas",
        PpeType::Helmet => "Capacete",
        PpeType::ProtectiveClothing => "Vestimenta de proteção",
        PpeType::HearingProtection => "Protetor auricular",
        PpeType::SafetyHarness => "Cinto e talabarte para trabalho em altura",
        PpeType::Other => OTHERS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_each_category_and_sub_item_as_users_read_them() {
        assert_eq!(
            [
                ProductCategory::Grain(Crop::Soybean),
                ProductCategory::Seed(Crop::Panicum),
                ProductCategory::Fuel(FuelType::DieselS10),
                ProductCategory::Parts(PartType::Fastener),
                ProductCategory::Ppe(PpeType::Other),
                ProductCategory::Other,
            ]
            .map(|value| (category(value), sub_item(value))),
            [
                ("Grãos", Some("Soja")),
                ("Sementes", Some("Capim Panicum (mombaça, tanzânia)")),
                ("Combustíveis", Some("Diesel S10")),
                ("Peças e manutenção", Some("Parafusos e fixadores")),
                ("EPI", Some("Outros")),
                ("Outros", None),
            ]
        );
    }

    #[test]
    fn every_category_but_other_names_its_sub_item() {
        for value in ProductCategory::all() {
            let word = sub_item(value);
            assert_eq!(word.is_none(), value == ProductCategory::Other, "{value:?}");
            assert!(word.is_none_or(|word| !word.is_empty()), "{value:?}");
        }
    }

    #[test]
    fn names_every_category_and_sub_item_as_the_module_docs_list_them() {
        let categories = include_str!("../../../../docs/products-and-harvests.md");
        let sub_items = include_str!("../../../../docs/product-categories.md");

        for value in ProductCategory::all() {
            let stored = value.category();
            assert!(
                categories.contains(&format!("| `{stored}` | {} |", category(value))),
                "{stored}"
            );
            if let (Some(stored), Some(label)) = (value.subcategory(), sub_item(value)) {
                assert!(
                    sub_items.contains(&format!("| `{stored}` | {label} |")),
                    "{stored}"
                );
            }
        }
        for value in Crop::ALL {
            assert!(
                sub_items.contains(&format!("| `{}` | {} |", value.as_str(), crop(*value))),
                "{value:?}"
            );
        }
    }

    #[test]
    fn never_writes_a_stored_code_or_a_formula_start_as_a_label() {
        let mut seen: std::collections::HashMap<&str, std::collections::HashSet<&str>> =
            std::collections::HashMap::new();
        for value in ProductCategory::all() {
            let mut labels = vec![(value.category(), category(value))];
            if let (Some(stored), Some(label)) = (value.subcategory(), sub_item(value)) {
                labels.push((stored, label));
                assert!(
                    seen.entry(value.category()).or_default().insert(label),
                    "{value:?} repeats {label}"
                );
            }
            for (stored, label) in labels {
                assert_ne!(label, stored, "{value:?}");
                assert!(!label.contains('_'), "{label}");
                assert!(
                    label.chars().next().is_some_and(char::is_uppercase),
                    "{label}"
                );
                assert!(
                    !label.starts_with(['=', '+', '-', '@', '\t', '\r']),
                    "{label}"
                );
            }
        }
        let crops: std::collections::HashSet<&str> =
            Crop::ALL.iter().map(|value| crop(*value)).collect();
        assert_eq!(crops.len(), Crop::ALL.len());
    }

    #[test]
    fn names_each_unit_by_the_symbol_the_screens_show() {
        assert_eq!(
            MeasurementUnit::ALL
                .iter()
                .copied()
                .map(unit)
                .collect::<Vec<_>>(),
            ["kg", "L", "un"]
        );
    }

    #[test]
    fn names_each_movement_kind_as_users_read_it() {
        assert_eq!(
            MovementKind::ALL
                .iter()
                .copied()
                .map(kind)
                .collect::<Vec<_>>(),
            [
                "Entrada",
                "Saída",
                "Transferência",
                "Ajuste",
                "Perda",
                "Estorno"
            ]
        );
    }

    #[test]
    fn names_each_origin_as_users_read_it() {
        assert_eq!(
            OriginKind::ALL
                .iter()
                .copied()
                .map(origin)
                .collect::<Vec<_>>(),
            [
                "Manual",
                "Ticket",
                "Compra",
                "Compra de insumo",
                "Fechamento de safra",
                "Aplicação na lavoura",
                "Estorno",
                "Dívida de grão",
                "Resíduo da limpeza"
            ]
        );
    }

    #[test]
    fn names_each_transfer_purpose_as_users_read_it() {
        assert_eq!(
            TransferPurpose::ALL
                .iter()
                .copied()
                .map(purpose)
                .collect::<Vec<_>>(),
            ["Compra", "Venda", "Correção", "Dívida de grão não cobrada"]
        );
    }
}
