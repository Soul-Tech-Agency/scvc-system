use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::enterprise::value_objects::producer_grain::ProducerGrain;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainBalance {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
}

/// A harvest with a closing in force, to ask what entered it since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedHarvest {
    pub harvest_id: Uuid,
    pub closed_at: DateTime<Utc>,
    /// The tickets the closing itself posts again: already in its figures.
    pub posted_ticket_ids: Vec<Uuid>,
}

#[async_trait]
pub trait StockDirectory: Send + Sync {
    async fn quantity(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
    ) -> Result<i64, UseCaseError>;

    /// What the producer still has to sell: his balance, less the purchases saved (`waiting`, with
    /// their grams) whose grain has not left it yet. Both are read at once, so none counts twice.
    async fn left_to_sell(
        &self,
        grain: &ProducerGrain,
        waiting: &[(Uuid, i64)],
    ) -> Result<i64, UseCaseError>;

    async fn grain_balances(
        &self,
        company_id: Uuid,
        harvest_id: Option<Uuid>,
    ) -> Result<Vec<GrainBalance>, UseCaseError>;

    async fn negative_grain_balances(
        &self,
        company_id: Uuid,
        owner_ids: &[Uuid],
    ) -> Result<Vec<GrainBalance>, UseCaseError>;

    async fn is_reversed(&self, company_id: Uuid, movement_id: Uuid) -> Result<bool, UseCaseError>;

    /// Neither has a sale or a withdrawal here to undo, and the event of its reversal doesn't say
    /// what it reverses.
    async fn is_loss_or_adjustment(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<bool, UseCaseError>;

    /// Of these harvests, the ones whose stock got a movement after the closing (by the moment it
    /// was recorded, of any kind, a reversal included), besides the closing's own sobra and tickets.
    async fn harvests_moved_since(
        &self,
        company_id: Uuid,
        closed: &[ClosedHarvest],
    ) -> Result<HashSet<Uuid>, UseCaseError>;
}
