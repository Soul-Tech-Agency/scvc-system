use std::sync::Arc;

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, RepositoryError, UseCaseError, now};
use tokio::time::Instant;
use uuid::Uuid;

use super::product_rules::{self, product_ids};
use super::values::distinct_leaves;
use super::{member, open_reader, wrong_kind};
use crate::application::evaluation::card_value::CardValue;
use crate::application::evaluation::evaluator::{evaluate, without_permission};
use crate::application::evaluation::needs::check_source_calls;
use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::{Card, Slot};
use crate::enterprise::value_objects::card_field::PREVIEW;

pub enum PreviewedCard {
    Unsaved(Box<Card>),
    Stored(Uuid),
}

pub struct PreviewCardRequest {
    pub company_kind: CompanyKind,
    pub card: PreviewedCard,
}

pub struct PreviewCardResponse {
    pub data: CardValue,
}

pub struct PreviewCardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
    sources: Arc<dyn EvaluationSources>,
    timings: Arc<EvaluationTimings>,
}

impl PreviewCardUseCase {
    pub fn new(
        dashboard_repository: Arc<dyn DashboardRepository>,
        sources: Arc<dyn EvaluationSources>,
        timings: Arc<EvaluationTimings>,
    ) -> Self {
        Self {
            dashboard_repository,
            sources,
            timings,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewCardRequest,
    ) -> Result<PreviewCardResponse, UseCaseError> {
        let user_id = member(actor)?;
        let (card, unsaved) = match request.card {
            PreviewedCard::Unsaved(card) => (*card, true),
            PreviewedCard::Stored(id) => (self.stored_card(actor, user_id, id).await?, false),
        };
        if let Some(hidden) = without_permission(actor, &card) {
            return Ok(PreviewCardResponse { data: hidden });
        }
        let started = Instant::now();
        let mut reader = open_reader(&self.sources, actor, now()).await?;
        let cards = std::slice::from_ref(&card);
        if unsaved {
            reader.load_products(product_ids(cards)).await;
            if let Ok(products) = reader.products() {
                product_rules::check(actor, &card, PREVIEW, products)?;
                check_source_calls(cards, products)?;
            }
        }
        let value = evaluate(&mut reader, actor, request.company_kind, cards)
            .await
            .pop()
            .ok_or_else(|| {
                RepositoryError::Unexpected("a previewed card has no value".to_string().into())
            })?;
        self.timings
            .record_numbers(1, distinct_leaves(cards), started.elapsed());
        Ok(PreviewCardResponse { data: value })
    }

    async fn stored_card(
        &self,
        actor: &Actor,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<Card, UseCaseError> {
        let stored = self
            .dashboard_repository
            .find(actor.company_id(), user_id)
            .await?;
        match stored.as_ref().and_then(|stored| stored.layout().slot(id)) {
            Some(Slot::Readable(card)) => Ok(card.clone()),
            Some(Slot::Chart(_)) => Err(wrong_kind("card_id").into()),
            Some(Slot::Unsupported(_)) | None => Err(UseCaseError::NotFound("dashboard_card")),
        }
    }
}
