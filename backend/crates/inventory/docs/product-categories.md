# Product sub-items

Sub-item lists of `ProductCategory`. The categories, their allowed units, and the rules are in `docs/products-and-harvests.md`.

- Every list is fixed in code. Adding a sub-item means adding a variant and a migration that updates the `CHECK` constraint on `inventory.products`.
- Every list except `Crop` ends with `Other`, so a product never gets stuck for lack of a sub-item.
- "Stored as" is the value of `subcategory` in the API and in the database.

## Crop

Used by the `Grain` and `Seed` categories.

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Corn` | `corn` | Milho |
| `Popcorn` | `popcorn` | Milho pipoca |
| `Wheat` | `wheat` | Trigo |
| `Rice` | `rice` | Arroz |
| `Sorghum` | `sorghum` | Sorgo |
| `WhiteOat` | `white_oat` | Aveia branca |
| `BlackOat` | `black_oat` | Aveia preta |
| `Barley` | `barley` | Cevada |
| `Rye` | `rye` | Centeio |
| `Triticale` | `triticale` | Triticale |
| `PearlMillet` | `pearl_millet` | Milheto |
| `Buckwheat` | `buckwheat` | Trigo-sarraceno |
| `CanarySeed` | `canary_seed` | Alpiste |
| `Quinoa` | `quinoa` | Quinoa |
| `Soybean` | `soybean` | Soja |
| `Sunflower` | `sunflower` | Girassol |
| `Canola` | `canola` | Canola |
| `Peanut` | `peanut` | Amendoim |
| `Sesame` | `sesame` | Gergelim |
| `Flaxseed` | `flaxseed` | Linhaça |
| `Cottonseed` | `cottonseed` | Caroço de algodão |
| `CastorBean` | `castor_bean` | Mamona |
| `Crambe` | `crambe` | Crambe |
| `Chia` | `chia` | Chia |
| `Bean` | `bean` | Feijão |
| `Cowpea` | `cowpea` | Feijão-caupi |
| `MungBean` | `mung_bean` | Feijão-mungo |
| `Pea` | `pea` | Ervilha |
| `Lentil` | `lentil` | Lentilha |
| `Chickpea` | `chickpea` | Grão-de-bico |
| `Coffee` | `coffee` | Café |
| `Cocoa` | `cocoa` | Cacau |
| `Brachiaria` | `brachiaria` | Braquiária |
| `Panicum` | `panicum` | Capim Panicum (mombaça, tanzânia) |
| `ForageRadish` | `forage_radish` | Nabo forrageiro |
| `Crotalaria` | `crotalaria` | Crotalária |
| `Ryegrass` | `ryegrass` | Azevém |
| `Vetch` | `vetch` | Ervilhaca |
| `Lupin` | `lupin` | Tremoço |
| `PigeonPea` | `pigeon_pea` | Feijão-guandu |
| `JackBean` | `jack_bean` | Feijão-de-porco |
| `VelvetBean` | `velvet_bean` | Mucuna |

## FertilizerType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Urea` | `urea` | Ureia |
| `AmmoniumSulfate` | `ammonium_sulfate` | Sulfato de amônio |
| `AmmoniumNitrate` | `ammonium_nitrate` | Nitrato de amônio |
| `CalciumAmmoniumNitrate` | `calcium_ammonium_nitrate` | Nitrato de amônio e cálcio |
| `CalciumNitrate` | `calcium_nitrate` | Nitrato de cálcio |
| `Uan` | `uan` | UAN (solução de ureia e nitrato de amônio) |
| `Map` | `map` | MAP (fosfato monoamônico) |
| `Dap` | `dap` | DAP (fosfato diamônico) |
| `SingleSuperphosphate` | `single_superphosphate` | Superfosfato simples |
| `TripleSuperphosphate` | `triple_superphosphate` | Superfosfato triplo |
| `ReactivePhosphateRock` | `reactive_phosphate_rock` | Fosfato natural reativo |
| `Thermophosphate` | `thermophosphate` | Termofosfato |
| `PotassiumChloride` | `potassium_chloride` | Cloreto de potássio (KCl) |
| `PotassiumSulfate` | `potassium_sulfate` | Sulfato de potássio |
| `PotassiumNitrate` | `potassium_nitrate` | Nitrato de potássio |
| `NpkFormulated` | `npk_formulated` | NPK formulado |
| `Organomineral` | `organomineral` | Organomineral |
| `Organic` | `organic` | Orgânico (esterco, cama de aviário, composto) |
| `Foliar` | `foliar` | Foliar |
| `Micronutrients` | `micronutrients` | Micronutrientes |
| `ElementalSulfur` | `elemental_sulfur` | Enxofre elementar |
| `Biofertilizer` | `biofertilizer` | Biofertilizante |
| `Remineralizer` | `remineralizer` | Remineralizador (pó de rocha) |
| `Other` | `other` | Outros |

## SoilAmendmentType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `DolomiticLimestone` | `dolomitic_limestone` | Calcário dolomítico |
| `CalciticLimestone` | `calcitic_limestone` | Calcário calcítico |
| `MagnesianLimestone` | `magnesian_limestone` | Calcário magnesiano |
| `CalcinedLimestone` | `calcined_limestone` | Calcário calcinado |
| `AgriculturalGypsum` | `agricultural_gypsum` | Gesso agrícola |
| `Quicklime` | `quicklime` | Cal virgem |
| `HydratedLime` | `hydrated_lime` | Cal hidratada |
| `CalciumMagnesiumSilicate` | `calcium_magnesium_silicate` | Silicato de cálcio e magnésio (escória) |
| `Other` | `other` | Outros |

## AgrochemicalType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Herbicide` | `herbicide` | Herbicida |
| `Insecticide` | `insecticide` | Inseticida |
| `Fungicide` | `fungicide` | Fungicida |
| `Acaricide` | `acaricide` | Acaricida |
| `Nematicide` | `nematicide` | Nematicida |
| `Bactericide` | `bactericide` | Bactericida |
| `Formicide` | `formicide` | Formicida |
| `Termiticide` | `termiticide` | Cupinicida |
| `Molluscicide` | `molluscicide` | Moluscicida |
| `Rodenticide` | `rodenticide` | Raticida |
| `Fumigant` | `fumigant` | Fumigante (expurgo de grãos) |
| `Desiccant` | `desiccant` | Dessecante |
| `Defoliant` | `defoliant` | Desfolhante |
| `GrowthRegulator` | `growth_regulator` | Regulador de crescimento |
| `SeedTreatment` | `seed_treatment` | Tratamento de sementes |
| `Adjuvant` | `adjuvant` | Adjuvante |
| `Pheromone` | `pheromone` | Feromônio |
| `Other` | `other` | Outros |

## BiologicalType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Inoculant` | `inoculant` | Inoculante |
| `BiologicalControl` | `biological_control` | Controle biológico (fungos, bactérias, vírus) |
| `Macrobiological` | `macrobiological` | Macrobiológico (insetos e ácaros benéficos) |
| `Biostimulant` | `biostimulant` | Bioestimulante |
| `Other` | `other` | Outros |

## FeedType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Feed` | `feed` | Ração |
| `Concentrate` | `concentrate` | Concentrado |
| `Premix` | `premix` | Núcleo (premix) |
| `MineralSalt` | `mineral_salt` | Sal mineral |
| `ProteinSupplement` | `protein_supplement` | Suplemento proteico (proteinado) |
| `EnergySupplement` | `energy_supplement` | Suplemento energético |
| `FeedAdditive` | `feed_additive` | Aditivos e vitaminas |
| `Silage` | `silage` | Silagem |
| `Hay` | `hay` | Feno |
| `SoybeanMeal` | `soybean_meal` | Farelo de soja |
| `WheatBran` | `wheat_bran` | Farelo de trigo |
| `SoybeanHulls` | `soybean_hulls` | Casca de soja |
| `Ddg` | `ddg` | DDG / DDGS |
| `CottonseedCake` | `cottonseed_cake` | Torta de algodão |
| `CornGluten` | `corn_gluten` | Glúten de milho |
| `CrackedCorn` | `cracked_corn` | Quirera de milho |
| `Other` | `other` | Outros |

## VeterinaryType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Vaccine` | `vaccine` | Vacinas |
| `Dewormer` | `dewormer` | Vermífugos |
| `Antibiotic` | `antibiotic` | Antibióticos |
| `Ectoparasiticide` | `ectoparasiticide` | Carrapaticidas e ectoparasiticidas |
| `AntiInflammatory` | `anti_inflammatory` | Anti-inflamatórios |
| `Hormone` | `hormone` | Hormônios (reprodução e IATF) |
| `Vitamin` | `vitamin` | Vitaminas |
| `VeterinarySupplies` | `veterinary_supplies` | Material veterinário (seringas, agulhas, aplicadores) |
| `Other` | `other` | Outros |

## FuelType

Each fuel sets the product's unit.

| Variant | Stored as | Business term (pt-BR) | Unit |
|---|---|---|---|
| `DieselS10` | `diesel_s10` | Diesel S10 | `Liter` |
| `DieselS500` | `diesel_s500` | Diesel S500 | `Liter` |
| `Gasoline` | `gasoline` | Gasolina comum | `Liter` |
| `AdditizedGasoline` | `additized_gasoline` | Gasolina aditivada | `Liter` |
| `Ethanol` | `ethanol` | Etanol | `Liter` |
| `AviationGasoline` | `aviation_gasoline` | Gasolina de aviação | `Liter` |
| `Arla32` | `arla32` | ARLA 32 | `Liter` |
| `Lpg` | `lpg` | GLP (gás) | `Kilogram` |
| `Firewood` | `firewood` | Lenha | `Kilogram` |
| `WoodChips` | `wood_chips` | Cavaco de madeira | `Kilogram` |
| `WoodPellets` | `wood_pellets` | Pellet de madeira | `Kilogram` |
| `RiceHusk` | `rice_husk` | Casca de arroz | `Kilogram` |
| `Other` | `other` | Outros | any |

## LubricantType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `EngineOil` | `engine_oil` | Óleo de motor |
| `HydraulicOil` | `hydraulic_oil` | Óleo hidráulico |
| `TransmissionOil` | `transmission_oil` | Óleo de transmissão e engrenagens |
| `TwoStrokeOil` | `two_stroke_oil` | Óleo 2 tempos |
| `Grease` | `grease` | Graxa |
| `Coolant` | `coolant` | Aditivo de arrefecimento |
| `BrakeFluid` | `brake_fluid` | Fluido de freio |
| `Other` | `other` | Outros |

## PackagingType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Bag` | `bag` | Sacaria |
| `BigBag` | `big_bag` | Big bag |
| `SiloBag` | `silo_bag` | Silo bolsa |
| `Tarp` | `tarp` | Lona |
| `StretchFilm` | `stretch_film` | Filme stretch |
| `Twine` | `twine` | Barbante e linha de costura |
| `Pallet` | `pallet` | Palete |
| `Drum` | `drum` | Bombona e tambor |
| `Label` | `label` | Etiquetas |
| `Other` | `other` | Outros |

## PartType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Filter` | `filter` | Filtros |
| `Tire` | `tire` | Pneus |
| `Belt` | `belt` | Correias |
| `Bearing` | `bearing` | Rolamentos |
| `Chain` | `chain` | Correntes |
| `ElevatorBucket` | `elevator_bucket` | Canecas de elevador |
| `Fastener` | `fastener` | Parafusos e fixadores |
| `Hose` | `hose` | Mangueiras |
| `Battery` | `battery` | Baterias |
| `Blade` | `blade` | Facas e lâminas |
| `Seal` | `seal` | Retentores e vedações |
| `ElectricMotor` | `electric_motor` | Motores elétricos |
| `ElectricalMaterial` | `electrical_material` | Material elétrico |
| `Sensor` | `sensor` | Sensores e termometria |
| `Tool` | `tool` | Ferramentas |
| `Other` | `other` | Outros |

## PpeType

| Variant | Stored as | Business term (pt-BR) |
|---|---|---|
| `Gloves` | `gloves` | Luvas |
| `Respirator` | `respirator` | Máscaras e respiradores |
| `Goggles` | `goggles` | Óculos de proteção |
| `Boots` | `boots` | Botas |
| `Helmet` | `helmet` | Capacete |
| `ProtectiveClothing` | `protective_clothing` | Vestimenta de proteção |
| `HearingProtection` | `hearing_protection` | Protetor auricular |
| `SafetyHarness` | `safety_harness` | Cinto e talabarte para trabalho em altura |
| `Other` | `other` | Outros |
