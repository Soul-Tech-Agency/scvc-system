import type { ProductUnit } from "@/lib/units";

export type SubcategoryOption = {
  value: string;
  label: string;
  unit?: ProductUnit;
};

export type ProductCategoryOption = {
  value: string;
  label: string;
  typeLabel: string | null;
  units: readonly ProductUnit[];
  subcategories: readonly SubcategoryOption[];
};

export const GRAIN_CATEGORY = "grain";

const ANY_UNIT: readonly ProductUnit[] = ["kilogram", "liter", "unit"];

const OTHER: SubcategoryOption = { value: "other", label: "Outros" };

export const CROPS: readonly SubcategoryOption[] = [
  { value: "corn", label: "Milho" },
  { value: "popcorn", label: "Milho pipoca" },
  { value: "wheat", label: "Trigo" },
  { value: "rice", label: "Arroz" },
  { value: "sorghum", label: "Sorgo" },
  { value: "white_oat", label: "Aveia branca" },
  { value: "black_oat", label: "Aveia preta" },
  { value: "barley", label: "Cevada" },
  { value: "rye", label: "Centeio" },
  { value: "triticale", label: "Triticale" },
  { value: "pearl_millet", label: "Milheto" },
  { value: "buckwheat", label: "Trigo-sarraceno" },
  { value: "canary_seed", label: "Alpiste" },
  { value: "quinoa", label: "Quinoa" },
  { value: "soybean", label: "Soja" },
  { value: "sunflower", label: "Girassol" },
  { value: "canola", label: "Canola" },
  { value: "peanut", label: "Amendoim" },
  { value: "sesame", label: "Gergelim" },
  { value: "flaxseed", label: "Linhaça" },
  { value: "cottonseed", label: "Caroço de algodão" },
  { value: "castor_bean", label: "Mamona" },
  { value: "crambe", label: "Crambe" },
  { value: "chia", label: "Chia" },
  { value: "bean", label: "Feijão" },
  { value: "cowpea", label: "Feijão-caupi" },
  { value: "mung_bean", label: "Feijão-mungo" },
  { value: "pea", label: "Ervilha" },
  { value: "lentil", label: "Lentilha" },
  { value: "chickpea", label: "Grão-de-bico" },
  { value: "coffee", label: "Café" },
  { value: "cocoa", label: "Cacau" },
  { value: "brachiaria", label: "Braquiária" },
  { value: "panicum", label: "Capim Panicum (mombaça, tanzânia)" },
  { value: "forage_radish", label: "Nabo forrageiro" },
  { value: "crotalaria", label: "Crotalária" },
  { value: "ryegrass", label: "Azevém" },
  { value: "vetch", label: "Ervilhaca" },
  { value: "lupin", label: "Tremoço" },
  { value: "pigeon_pea", label: "Feijão-guandu" },
  { value: "jack_bean", label: "Feijão-de-porco" },
  { value: "velvet_bean", label: "Mucuna" },
];

const FERTILIZER_TYPES: readonly SubcategoryOption[] = [
  { value: "urea", label: "Ureia" },
  { value: "ammonium_sulfate", label: "Sulfato de amônio" },
  { value: "ammonium_nitrate", label: "Nitrato de amônio" },
  { value: "calcium_ammonium_nitrate", label: "Nitrato de amônio e cálcio" },
  { value: "calcium_nitrate", label: "Nitrato de cálcio" },
  { value: "uan", label: "UAN (solução de ureia e nitrato de amônio)" },
  { value: "map", label: "MAP (fosfato monoamônico)" },
  { value: "dap", label: "DAP (fosfato diamônico)" },
  { value: "single_superphosphate", label: "Superfosfato simples" },
  { value: "triple_superphosphate", label: "Superfosfato triplo" },
  { value: "reactive_phosphate_rock", label: "Fosfato natural reativo" },
  { value: "thermophosphate", label: "Termofosfato" },
  { value: "potassium_chloride", label: "Cloreto de potássio (KCl)" },
  { value: "potassium_sulfate", label: "Sulfato de potássio" },
  { value: "potassium_nitrate", label: "Nitrato de potássio" },
  { value: "npk_formulated", label: "NPK formulado" },
  { value: "organomineral", label: "Organomineral" },
  { value: "organic", label: "Orgânico (esterco, cama de aviário, composto)" },
  { value: "foliar", label: "Foliar" },
  { value: "micronutrients", label: "Micronutrientes" },
  { value: "elemental_sulfur", label: "Enxofre elementar" },
  { value: "biofertilizer", label: "Biofertilizante" },
  { value: "remineralizer", label: "Remineralizador (pó de rocha)" },
  OTHER,
];

const SOIL_AMENDMENT_TYPES: readonly SubcategoryOption[] = [
  { value: "dolomitic_limestone", label: "Calcário dolomítico" },
  { value: "calcitic_limestone", label: "Calcário calcítico" },
  { value: "magnesian_limestone", label: "Calcário magnesiano" },
  { value: "calcined_limestone", label: "Calcário calcinado" },
  { value: "agricultural_gypsum", label: "Gesso agrícola" },
  { value: "quicklime", label: "Cal virgem" },
  { value: "hydrated_lime", label: "Cal hidratada" },
  { value: "calcium_magnesium_silicate", label: "Silicato de cálcio e magnésio (escória)" },
  OTHER,
];

const AGROCHEMICAL_TYPES: readonly SubcategoryOption[] = [
  { value: "herbicide", label: "Herbicida" },
  { value: "insecticide", label: "Inseticida" },
  { value: "fungicide", label: "Fungicida" },
  { value: "acaricide", label: "Acaricida" },
  { value: "nematicide", label: "Nematicida" },
  { value: "bactericide", label: "Bactericida" },
  { value: "formicide", label: "Formicida" },
  { value: "termiticide", label: "Cupinicida" },
  { value: "molluscicide", label: "Moluscicida" },
  { value: "rodenticide", label: "Raticida" },
  { value: "fumigant", label: "Fumigante (expurgo de grãos)" },
  { value: "desiccant", label: "Dessecante" },
  { value: "defoliant", label: "Desfolhante" },
  { value: "growth_regulator", label: "Regulador de crescimento" },
  { value: "seed_treatment", label: "Tratamento de sementes" },
  { value: "adjuvant", label: "Adjuvante" },
  { value: "pheromone", label: "Feromônio" },
  OTHER,
];

const BIOLOGICAL_TYPES: readonly SubcategoryOption[] = [
  { value: "inoculant", label: "Inoculante" },
  { value: "biological_control", label: "Controle biológico (fungos, bactérias, vírus)" },
  { value: "macrobiological", label: "Macrobiológico (insetos e ácaros benéficos)" },
  { value: "biostimulant", label: "Bioestimulante" },
  OTHER,
];

const FEED_TYPES: readonly SubcategoryOption[] = [
  { value: "feed", label: "Ração" },
  { value: "concentrate", label: "Concentrado" },
  { value: "premix", label: "Núcleo (premix)" },
  { value: "mineral_salt", label: "Sal mineral" },
  { value: "protein_supplement", label: "Suplemento proteico (proteinado)" },
  { value: "energy_supplement", label: "Suplemento energético" },
  { value: "feed_additive", label: "Aditivos e vitaminas" },
  { value: "silage", label: "Silagem" },
  { value: "hay", label: "Feno" },
  { value: "soybean_meal", label: "Farelo de soja" },
  { value: "wheat_bran", label: "Farelo de trigo" },
  { value: "soybean_hulls", label: "Casca de soja" },
  { value: "ddg", label: "DDG / DDGS" },
  { value: "cottonseed_cake", label: "Torta de algodão" },
  { value: "corn_gluten", label: "Glúten de milho" },
  { value: "cracked_corn", label: "Quirera de milho" },
  OTHER,
];

const VETERINARY_TYPES: readonly SubcategoryOption[] = [
  { value: "vaccine", label: "Vacinas" },
  { value: "dewormer", label: "Vermífugos" },
  { value: "antibiotic", label: "Antibióticos" },
  { value: "ectoparasiticide", label: "Carrapaticidas e ectoparasiticidas" },
  { value: "anti_inflammatory", label: "Anti-inflamatórios" },
  { value: "hormone", label: "Hormônios (reprodução e IATF)" },
  { value: "vitamin", label: "Vitaminas" },
  {
    value: "veterinary_supplies",
    label: "Material veterinário (seringas, agulhas, aplicadores)",
  },
  OTHER,
];

const FUEL_TYPES: readonly SubcategoryOption[] = [
  { value: "diesel_s10", label: "Diesel S10", unit: "liter" },
  { value: "diesel_s500", label: "Diesel S500", unit: "liter" },
  { value: "gasoline", label: "Gasolina comum", unit: "liter" },
  { value: "additized_gasoline", label: "Gasolina aditivada", unit: "liter" },
  { value: "ethanol", label: "Etanol", unit: "liter" },
  { value: "aviation_gasoline", label: "Gasolina de aviação", unit: "liter" },
  { value: "arla32", label: "ARLA 32", unit: "liter" },
  { value: "lpg", label: "GLP (gás)", unit: "kilogram" },
  { value: "firewood", label: "Lenha", unit: "kilogram" },
  { value: "wood_chips", label: "Cavaco de madeira", unit: "kilogram" },
  { value: "wood_pellets", label: "Pellet de madeira", unit: "kilogram" },
  { value: "rice_husk", label: "Casca de arroz", unit: "kilogram" },
  OTHER,
];

const LUBRICANT_TYPES: readonly SubcategoryOption[] = [
  { value: "engine_oil", label: "Óleo de motor" },
  { value: "hydraulic_oil", label: "Óleo hidráulico" },
  { value: "transmission_oil", label: "Óleo de transmissão e engrenagens" },
  { value: "two_stroke_oil", label: "Óleo 2 tempos" },
  { value: "grease", label: "Graxa" },
  { value: "coolant", label: "Aditivo de arrefecimento" },
  { value: "brake_fluid", label: "Fluido de freio" },
  OTHER,
];

const PACKAGING_TYPES: readonly SubcategoryOption[] = [
  { value: "bag", label: "Sacaria" },
  { value: "big_bag", label: "Big bag" },
  { value: "silo_bag", label: "Silo bolsa" },
  { value: "tarp", label: "Lona" },
  { value: "stretch_film", label: "Filme stretch" },
  { value: "twine", label: "Barbante e linha de costura" },
  { value: "pallet", label: "Palete" },
  { value: "drum", label: "Bombona e tambor" },
  { value: "label", label: "Etiquetas" },
  OTHER,
];

const PART_TYPES: readonly SubcategoryOption[] = [
  { value: "filter", label: "Filtros" },
  { value: "tire", label: "Pneus" },
  { value: "belt", label: "Correias" },
  { value: "bearing", label: "Rolamentos" },
  { value: "chain", label: "Correntes" },
  { value: "elevator_bucket", label: "Canecas de elevador" },
  { value: "fastener", label: "Parafusos e fixadores" },
  { value: "hose", label: "Mangueiras" },
  { value: "battery", label: "Baterias" },
  { value: "blade", label: "Facas e lâminas" },
  { value: "seal", label: "Retentores e vedações" },
  { value: "electric_motor", label: "Motores elétricos" },
  { value: "electrical_material", label: "Material elétrico" },
  { value: "sensor", label: "Sensores e termometria" },
  { value: "tool", label: "Ferramentas" },
  OTHER,
];

const PPE_TYPES: readonly SubcategoryOption[] = [
  { value: "gloves", label: "Luvas" },
  { value: "respirator", label: "Máscaras e respiradores" },
  { value: "goggles", label: "Óculos de proteção" },
  { value: "boots", label: "Botas" },
  { value: "helmet", label: "Capacete" },
  { value: "protective_clothing", label: "Vestimenta de proteção" },
  { value: "hearing_protection", label: "Protetor auricular" },
  { value: "safety_harness", label: "Cinto e talabarte para trabalho em altura" },
  OTHER,
];

export const PRODUCT_CATEGORIES: readonly ProductCategoryOption[] = [
  { value: GRAIN_CATEGORY, label: "Grãos", typeLabel: "Cultura", units: ["kilogram"], subcategories: CROPS },
  { value: "seed", label: "Sementes", typeLabel: "Cultura", units: ["kilogram", "unit"], subcategories: CROPS },
  { value: "fertilizer", label: "Fertilizantes", typeLabel: "Tipo", units: ANY_UNIT, subcategories: FERTILIZER_TYPES },
  { value: "soil_amendment", label: "Corretivos de solo", typeLabel: "Tipo", units: ANY_UNIT, subcategories: SOIL_AMENDMENT_TYPES },
  { value: "agrochemical", label: "Defensivos agrícolas", typeLabel: "Tipo", units: ANY_UNIT, subcategories: AGROCHEMICAL_TYPES },
  { value: "biological", label: "Biológicos e inoculantes", typeLabel: "Tipo", units: ANY_UNIT, subcategories: BIOLOGICAL_TYPES },
  { value: "animal_feed", label: "Rações e nutrição animal", typeLabel: "Tipo", units: ANY_UNIT, subcategories: FEED_TYPES },
  { value: "veterinary", label: "Saúde animal", typeLabel: "Tipo", units: ANY_UNIT, subcategories: VETERINARY_TYPES },
  { value: "fuel", label: "Combustíveis", typeLabel: "Combustível", units: ANY_UNIT, subcategories: FUEL_TYPES },
  { value: "lubricant", label: "Lubrificantes", typeLabel: "Tipo", units: ANY_UNIT, subcategories: LUBRICANT_TYPES },
  { value: "packaging", label: "Embalagens", typeLabel: "Tipo", units: ANY_UNIT, subcategories: PACKAGING_TYPES },
  { value: "parts", label: "Peças e manutenção", typeLabel: "Tipo", units: ANY_UNIT, subcategories: PART_TYPES },
  { value: "ppe", label: "EPI", typeLabel: "Tipo", units: ANY_UNIT, subcategories: PPE_TYPES },
  { value: "other", label: "Outros", typeLabel: null, units: ANY_UNIT, subcategories: [] },
];

export function productCategory(code: string): ProductCategoryOption | null {
  return PRODUCT_CATEGORIES.find((category) => category.value === code) ?? null;
}

export function productSubcategory(
  categoryCode: string,
  code: string,
): SubcategoryOption | null {
  return (
    productCategory(categoryCode)?.subcategories.find((option) => option.value === code) ?? null
  );
}

export function categoryLabel(code: string): string {
  return productCategory(code)?.label ?? code;
}

export function subcategoryLabel(categoryCode: string, code: string): string {
  return productSubcategory(categoryCode, code)?.label ?? code;
}

export function cropLabel(code: string): string {
  return CROPS.find((crop) => crop.value === code)?.label ?? code;
}

export function isGrain(categoryCode: string | null | undefined): boolean {
  return categoryCode === GRAIN_CATEGORY;
}

export function allowedUnits(
  categoryCode: string,
  subcategoryCode: string | null,
): readonly ProductUnit[] {
  const category = productCategory(categoryCode);
  if (!category) return [];
  const unit = subcategoryCode
    ? productSubcategory(categoryCode, subcategoryCode)?.unit
    : undefined;
  return unit ? [unit] : category.units;
}

export function productCategoryText(
  categoryCode: string | null | undefined,
  subcategoryCode: string | null | undefined,
): string | null {
  if (!categoryCode) return null;
  const category = categoryLabel(categoryCode);
  return subcategoryCode ? `${category} · ${subcategoryLabel(categoryCode, subcategoryCode)}` : category;
}
