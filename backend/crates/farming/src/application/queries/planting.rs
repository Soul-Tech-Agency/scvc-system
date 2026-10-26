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
