#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    Purchase,
    Sale,
    InputPurchase,
    Freight,
    /// A manual title (fiscal's `operation = 'title'`, ADR 0018 Decision 7).
    Title,
}
