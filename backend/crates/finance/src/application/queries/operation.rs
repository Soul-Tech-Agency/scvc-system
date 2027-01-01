#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    Purchase,
    Sale,
    InputPurchase,
    Freight,
    /// A manual title (fiscal's `operation = 'title'`, ADR 0018 Decision 7).
    Title,
}

impl OperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            OperationKind::Purchase => "purchase",
            OperationKind::Sale => "sale",
            OperationKind::InputPurchase => "input_purchase",
            OperationKind::Freight => "freight",
            OperationKind::Title => "title",
        }
    }
}
