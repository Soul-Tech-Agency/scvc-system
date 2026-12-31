use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineSummary {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
}
