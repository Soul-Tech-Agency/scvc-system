SET LOCAL lock_timeout = '5s';

CREATE TABLE inventory.products (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL,
  normalized_name TEXT NOT NULL,
  category        TEXT NOT NULL,
  subcategory     TEXT,
  unit            TEXT NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT products_category_subcategory_check CHECK (
    (category = 'grain' AND subcategory IS NOT NULL AND subcategory IN ('corn', 'popcorn', 'wheat', 'rice', 'sorghum', 'white_oat', 'black_oat', 'barley', 'rye', 'triticale', 'pearl_millet', 'buckwheat', 'canary_seed', 'quinoa', 'soybean', 'sunflower', 'canola', 'peanut', 'sesame', 'flaxseed', 'cottonseed', 'castor_bean', 'crambe', 'chia', 'bean', 'cowpea', 'mung_bean', 'pea', 'lentil', 'chickpea', 'coffee', 'cocoa', 'brachiaria', 'panicum', 'forage_radish', 'crotalaria', 'ryegrass', 'vetch', 'lupin', 'pigeon_pea', 'jack_bean', 'velvet_bean'))
    OR
    (category = 'seed' AND subcategory IS NOT NULL AND subcategory IN ('corn', 'popcorn', 'wheat', 'rice', 'sorghum', 'white_oat', 'black_oat', 'barley', 'rye', 'triticale', 'pearl_millet', 'buckwheat', 'canary_seed', 'quinoa', 'soybean', 'sunflower', 'canola', 'peanut', 'sesame', 'flaxseed', 'cottonseed', 'castor_bean', 'crambe', 'chia', 'bean', 'cowpea', 'mung_bean', 'pea', 'lentil', 'chickpea', 'coffee', 'cocoa', 'brachiaria', 'panicum', 'forage_radish', 'crotalaria', 'ryegrass', 'vetch', 'lupin', 'pigeon_pea', 'jack_bean', 'velvet_bean'))
    OR
    (category = 'fertilizer' AND subcategory IS NOT NULL AND subcategory IN ('urea', 'ammonium_sulfate', 'ammonium_nitrate', 'calcium_ammonium_nitrate', 'calcium_nitrate', 'uan', 'map', 'dap', 'single_superphosphate', 'triple_superphosphate', 'reactive_phosphate_rock', 'thermophosphate', 'potassium_chloride', 'potassium_sulfate', 'potassium_nitrate', 'npk_formulated', 'organomineral', 'organic', 'foliar', 'micronutrients', 'elemental_sulfur', 'biofertilizer', 'remineralizer', 'other'))
    OR
    (category = 'soil_amendment' AND subcategory IS NOT NULL AND subcategory IN ('dolomitic_limestone', 'calcitic_limestone', 'magnesian_limestone', 'calcined_limestone', 'agricultural_gypsum', 'quicklime', 'hydrated_lime', 'calcium_magnesium_silicate', 'other'))
    OR
    (category = 'agrochemical' AND subcategory IS NOT NULL AND subcategory IN ('herbicide', 'insecticide', 'fungicide', 'acaricide', 'nematicide', 'bactericide', 'formicide', 'termiticide', 'molluscicide', 'rodenticide', 'fumigant', 'desiccant', 'defoliant', 'growth_regulator', 'seed_treatment', 'adjuvant', 'pheromone', 'other'))
    OR
    (category = 'biological' AND subcategory IS NOT NULL AND subcategory IN ('inoculant', 'biological_control', 'macrobiological', 'biostimulant', 'other'))
    OR
    (category = 'animal_feed' AND subcategory IS NOT NULL AND subcategory IN ('feed', 'concentrate', 'premix', 'mineral_salt', 'protein_supplement', 'energy_supplement', 'feed_additive', 'silage', 'hay', 'soybean_meal', 'wheat_bran', 'soybean_hulls', 'ddg', 'cottonseed_cake', 'corn_gluten', 'cracked_corn', 'other'))
    OR
    (category = 'veterinary' AND subcategory IS NOT NULL AND subcategory IN ('vaccine', 'dewormer', 'antibiotic', 'ectoparasiticide', 'anti_inflammatory', 'hormone', 'vitamin', 'veterinary_supplies', 'other'))
    OR
    (category = 'fuel' AND subcategory IS NOT NULL AND subcategory IN ('diesel_s10', 'diesel_s500', 'gasoline', 'additized_gasoline', 'ethanol', 'aviation_gasoline', 'arla32', 'lpg', 'firewood', 'wood_chips', 'wood_pellets', 'rice_husk', 'other'))
    OR
    (category = 'lubricant' AND subcategory IS NOT NULL AND subcategory IN ('engine_oil', 'hydraulic_oil', 'transmission_oil', 'two_stroke_oil', 'grease', 'coolant', 'brake_fluid', 'other'))
    OR
    (category = 'packaging' AND subcategory IS NOT NULL AND subcategory IN ('bag', 'big_bag', 'silo_bag', 'tarp', 'stretch_film', 'twine', 'pallet', 'drum', 'label', 'other'))
    OR
    (category = 'parts' AND subcategory IS NOT NULL AND subcategory IN ('filter', 'tire', 'belt', 'bearing', 'chain', 'elevator_bucket', 'fastener', 'hose', 'battery', 'blade', 'seal', 'electric_motor', 'electrical_material', 'sensor', 'tool', 'other'))
    OR
    (category = 'ppe' AND subcategory IS NOT NULL AND subcategory IN ('gloves', 'respirator', 'goggles', 'boots', 'helmet', 'protective_clothing', 'hearing_protection', 'safety_harness', 'other'))
    OR
    (category = 'other' AND subcategory IS NULL)
  ),
  CONSTRAINT products_unit_check CHECK (
    unit IN ('kilogram', 'liter', 'unit')
    AND (category <> 'grain' OR unit = 'kilogram')
    AND (category <> 'seed' OR unit IN ('kilogram', 'unit'))
    AND (category <> 'fuel' OR subcategory NOT IN ('diesel_s10', 'diesel_s500', 'gasoline', 'additized_gasoline', 'ethanol', 'aviation_gasoline', 'arla32') OR unit = 'liter')
    AND (category <> 'fuel' OR subcategory NOT IN ('lpg', 'firewood', 'wood_chips', 'wood_pellets', 'rice_husk') OR unit = 'kilogram')
  ),
  CONSTRAINT products_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX products_company_name_key ON inventory.products (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX products_company_created_idx ON inventory.products (company_id, created_at DESC, id DESC);

CREATE TABLE inventory.harvests (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  crop       TEXT NOT NULL,
  starts_on  DATE NOT NULL,
  ends_on    DATE NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT harvests_crop_check CHECK (crop IN ('corn', 'popcorn', 'wheat', 'rice', 'sorghum', 'white_oat', 'black_oat', 'barley', 'rye', 'triticale', 'pearl_millet', 'buckwheat', 'canary_seed', 'quinoa', 'soybean', 'sunflower', 'canola', 'peanut', 'sesame', 'flaxseed', 'cottonseed', 'castor_bean', 'crambe', 'chia', 'bean', 'cowpea', 'mung_bean', 'pea', 'lentil', 'chickpea', 'coffee', 'cocoa', 'brachiaria', 'panicum', 'forage_radish', 'crotalaria', 'ryegrass', 'vetch', 'lupin', 'pigeon_pea', 'jack_bean', 'velvet_bean')),
  CONSTRAINT harvests_period_check CHECK (ends_on >= starts_on),
  CONSTRAINT harvests_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX harvests_company_name_key ON inventory.harvests (company_id, name) WHERE deleted_at IS NULL;
CREATE INDEX harvests_company_crop_idx ON inventory.harvests (company_id, crop, starts_on);
CREATE INDEX harvests_company_starts_idx ON inventory.harvests (company_id, starts_on DESC, id DESC);

CREATE TABLE inventory.movements (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  kind               TEXT NOT NULL,
  origin             TEXT NOT NULL,
  origin_id          UUID,
  transfer_purpose   TEXT,
  reason             TEXT,
  counterparty_id    UUID,
  used_in_harvest_id UUID,
  occurred_at        TIMESTAMPTZ NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  CONSTRAINT movements_kind_check CHECK (kind IN ('entry', 'exit', 'transfer', 'adjustment', 'loss', 'reversal')),
  CONSTRAINT movements_origin_check CHECK (
    (origin = 'manual' AND origin_id IS NULL AND kind <> 'reversal')
    OR (origin = 'ticket' AND origin_id IS NOT NULL AND kind IN ('entry', 'exit'))
    OR (origin = 'purchase' AND origin_id IS NOT NULL AND kind = 'transfer' AND transfer_purpose = 'purchase')
    OR (origin = 'input_purchase' AND origin_id IS NOT NULL AND kind = 'entry')
    OR (origin = 'reversal' AND origin_id IS NOT NULL AND kind = 'reversal')
  ),
  CONSTRAINT movements_transfer_purpose_check CHECK (
    transfer_purpose IS NULL OR (kind = 'transfer' AND transfer_purpose IN ('purchase', 'sale', 'correction'))
  ),
  CONSTRAINT movements_reason_check CHECK (kind NOT IN ('adjustment', 'loss') OR reason IS NOT NULL),
  CONSTRAINT movements_counterparty_check CHECK (counterparty_id IS NULL OR kind = 'exit'),
  CONSTRAINT movements_used_in_harvest_check CHECK (used_in_harvest_id IS NULL OR kind IN ('exit', 'loss')),
  CONSTRAINT movements_used_in_harvest_fkey FOREIGN KEY (company_id, used_in_harvest_id) REFERENCES inventory.harvests (company_id, id)
);

CREATE UNIQUE INDEX movements_purchase_key ON inventory.movements (origin_id) WHERE origin = 'purchase';
CREATE UNIQUE INDEX movements_reversal_key ON inventory.movements (origin_id) WHERE origin = 'reversal';
CREATE INDEX movements_company_occurred_idx ON inventory.movements (company_id, occurred_at);
CREATE INDEX movements_origin_idx ON inventory.movements (origin, origin_id);
CREATE INDEX movements_used_in_harvest_idx ON inventory.movements (used_in_harvest_id) WHERE used_in_harvest_id IS NOT NULL;

CREATE TABLE inventory.movement_lines (
  movement_id UUID NOT NULL REFERENCES inventory.movements (id),
  line        SMALLINT NOT NULL,
  company_id  UUID NOT NULL,
  product_id  UUID NOT NULL,
  owner_id    UUID,
  harvest_id  UUID,
  quantity    BIGINT NOT NULL,
  cost        BIGINT NOT NULL,
  occurred_at TIMESTAMPTZ NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (movement_id, line),
  CONSTRAINT movement_lines_line_check CHECK (line IN (1, 2)),
  CONSTRAINT movement_lines_quantity_check CHECK (quantity <> 0),
  CONSTRAINT movement_lines_cost_sign_check CHECK (cost = 0 OR sign(cost) = sign(quantity)),
  CONSTRAINT movement_lines_product_fkey FOREIGN KEY (company_id, product_id) REFERENCES inventory.products (company_id, id),
  CONSTRAINT movement_lines_harvest_fkey FOREIGN KEY (company_id, harvest_id) REFERENCES inventory.harvests (company_id, id)
);

CREATE INDEX movement_lines_company_created_idx ON inventory.movement_lines (company_id, created_at DESC, movement_id DESC);
CREATE INDEX movement_lines_company_product_idx ON inventory.movement_lines (company_id, product_id);
CREATE INDEX movement_lines_owner_idx ON inventory.movement_lines (owner_id);
CREATE INDEX movement_lines_harvest_idx ON inventory.movement_lines (harvest_id);

CREATE TABLE inventory.stock_balances (
  company_id UUID NOT NULL,
  product_id UUID NOT NULL,
  owner_id   UUID,
  harvest_id UUID,
  quantity   BIGINT NOT NULL,
  value      BIGINT NOT NULL,
  CONSTRAINT stock_balances_key UNIQUE NULLS NOT DISTINCT (company_id, product_id, owner_id, harvest_id),
  CONSTRAINT stock_balances_quantity_check CHECK (quantity >= 0),
  CONSTRAINT stock_balances_value_check CHECK (value >= 0),
  CONSTRAINT stock_balances_product_fkey FOREIGN KEY (company_id, product_id) REFERENCES inventory.products (company_id, id),
  CONSTRAINT stock_balances_harvest_fkey FOREIGN KEY (company_id, harvest_id) REFERENCES inventory.harvests (company_id, id)
);

CREATE INDEX stock_balances_harvest_idx ON inventory.stock_balances (harvest_id);

CREATE TABLE inventory.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
