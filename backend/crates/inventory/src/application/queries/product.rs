use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductSummary {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub unit: String,
    /// What one bag or big bag of a seed weighs, when it was said.
    pub package_grams: Option<i64>,
}

/// A product that an older record names: it may have been removed since then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedProduct {
    pub product: ProductSummary,
    pub removed: bool,
}
