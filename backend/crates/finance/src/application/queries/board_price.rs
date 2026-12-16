use uuid::Uuid;

/// The lousa in effect for a product at a moment (ADR 0046 D3.10, `BoardPriceDirectory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardPriceInEffect {
    pub board_price_id: Uuid,
    pub price_per_sack: i64,
}
