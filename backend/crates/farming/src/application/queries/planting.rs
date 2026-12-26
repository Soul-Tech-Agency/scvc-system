use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingSummary {
    pub id: Uuid,
    pub field_id: Uuid,
    pub field_name: String,
    pub property_name: Option<String>,
    pub harvest_id: Uuid,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingCost {
    pub planting_id: Uuid,
    pub field_name: String,
    pub property_name: Option<String>,
    pub planted_area_m2: i64,
    pub applications: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlantingYield {
    pub planting_id: Uuid,
    pub field_name: String,
    pub property_name: Option<String>,
    pub planted_area_m2: i64,
    pub final_grams: i64,
}
