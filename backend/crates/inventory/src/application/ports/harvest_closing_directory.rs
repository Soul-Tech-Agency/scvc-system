use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

/// ADR 0052 A5: a refused load stored in a closing whose line for its product
/// is "Cobrir com entrada", with the quantity the closing stored for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverSurplusTicket {
    pub closing_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Uuid,
    pub quantity: i64,
}

/// ADR 0052 A7: a closing's line for a product, as the cover entry needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosingCoverLine {
    ClosingNotFound,
    NotCover,
    Cover {
        harvest_id: Uuid,
        negative_quantity: i64,
    },
}

/// ADR 0032 D3.4 and ADR 0052 A5, A7: finance's harvest closings, read by
/// inventory through the composition root (inventory never reads finance's
/// tables).
#[async_trait]
pub trait HarvestClosingDirectory: Send + Sync {
    /// The harvests among `harvest_ids` with a closing in force (not
    /// reopened; partial closings included).
    async fn in_force(
        &self,
        company_id: Uuid,
        harvest_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;

    /// The closing, in force or reopened, whose stored tickets include
    /// `ticket_id` and whose line for that ticket's product is "Cobrir com
    /// entrada"; `None` otherwise.
    async fn cover_surplus_ticket(
        &self,
        company_id: Uuid,
        ticket_id: Uuid,
    ) -> Result<Option<CoverSurplusTicket>, UseCaseError>;

    /// The line of `product_id` in the closing `closing_id` (in force or
    /// reopened) of the company: its harvest and the negative it stored when
    /// its choice is "Cobrir com entrada".
    async fn cover_line(
        &self,
        company_id: Uuid,
        closing_id: Uuid,
        product_id: Uuid,
    ) -> Result<ClosingCoverLine, UseCaseError>;
}
