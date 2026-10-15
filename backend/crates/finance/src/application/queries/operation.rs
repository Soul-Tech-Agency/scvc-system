#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    Purchase,
    Sale,
    InputPurchase,
    Freight,
}
