use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategorySummary {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryExpense {
    pub category_id: Uuid,
    pub amount: i64,
}
