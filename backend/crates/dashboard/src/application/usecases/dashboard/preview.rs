use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError, now};
use tokio::time::Instant;
use uuid::Uuid;

use super::product_rules::{self, product_ids};
use super::reference_rules;
use super::values::distinct_leaves;
use super::{member, open_reader, wrong_kind};
use crate::application::evaluation::card_value::CardValue;
use crate::application::evaluation::evaluator::{evaluate, has_several_values, without_permission};
use crate::application::evaluation::needs::check_source_calls;
use crate::application::evaluation::reader::SourceReader;
use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::{Card, Slot};
use crate::enterprise::entities::references::{Board, References};
use crate::enterprise::value_objects::card_field::{PREVIEW, PREVIEW_USES, USES};
use crate::enterprise::value_objects::formula::invalid;

pub enum PreviewedCard {
    /// `uses` has the unsaved cards its formula needs, directly or not. They win over the stored
    /// ones.
    Unsaved {
        card: Box<Card>,
        uses: Vec<Card>,
    },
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
        let (id, unsaved, board) = match request.card {
            PreviewedCard::Unsaved { card, uses } => {
                let mut board = if card.uses_cards() {
                    self.stored_board(actor, user_id).await?
                } else {
                    Board::new()
                };
                let id = card.id();
                let unsaved = add_unsaved(&mut board, *card, uses)?;
                (id, unsaved, board)
            }
            PreviewedCard::Stored(id) => {
                let board = self.stored_board(actor, user_id).await?;
                match board.get(&id) {
                    Some(Slot::Readable(_)) => {}
                    Some(Slot::Chart(_)) => return Err(wrong_kind("card_id").into()),
                    Some(Slot::Unsupported(_)) | None => {
                        return Err(UseCaseError::NotFound("dashboard_card"));
                    }
                }
                (id, HashSet::new(), board)
            }
        };
        let structure = References::new(&board, &|_| false);
        if let Some(hidden) = without_permission(actor, &structure, id) {
            return Ok(PreviewCardResponse { data: hidden });
        }
        let started = Instant::now();
        let mut reader = open_reader(&self.sources, actor, now()).await?;
        check_unsaved(&mut reader, actor, &board, &unsaved, id).await?;
        let value = evaluate(&mut reader, actor, request.company_kind, &[id], &board)
            .await
            .pop()
            .ok_or_else(|| {
                RepositoryError::Unexpected("a previewed card has no value".to_string().into())
            })?;
        self.timings
            .record_numbers(1, distinct_leaves(&[id], &board), started.elapsed());
        Ok(PreviewCardResponse { data: value })
    }

    async fn stored_board(&self, actor: &Actor, user_id: Uuid) -> Result<Board, UseCaseError> {
        Ok(self
            .dashboard_repository
            .find(actor.company_id(), user_id)
            .await?
            .map(|dashboard| dashboard.layout().board())
            .unwrap_or_default())
    }
}

/// Puts the unsaved cards on the board and answers their ids.
pub(super) fn add_unsaved(
    board: &mut Board,
    card: Card,
    uses: Vec<Card>,
) -> Result<HashSet<Uuid>, DomainError> {
    let mut unsaved = HashSet::new();
    for card in uses.into_iter().chain([card]) {
        if !unsaved.insert(card.id()) {
            return Err(invalid(USES, "Dois cards têm o mesmo identificador."));
        }
        board.insert(card.id(), Slot::Readable(card));
    }
    Ok(unsaved)
}

/// Refuses what a save of the unsaved cards that `id` needs would refuse.
pub(super) async fn check_unsaved(
    reader: &mut SourceReader,
    actor: &Actor,
    board: &Board,
    unsaved: &HashSet<Uuid>,
    id: Uuid,
) -> Result<(), DomainError> {
    if unsaved.is_empty() {
        return Ok(());
    }
    let needed = References::new(board, &|_| false).reached(id);
    reader
        .load_products(product_ids(needed.iter().copied()))
        .await;
    let Ok(products) = reader.products() else {
        return Ok(());
    };
    for card in needed.iter().filter(|card| unsaved.contains(&card.id())) {
        let field = if card.id() == id {
            PREVIEW
        } else {
            PREVIEW_USES
        };
        product_rules::check(actor, card, field, products)?;
    }
    let references = References::new(board, &|card| has_several_values(card, products));
    reference_rules::check_one(&references, id, PREVIEW, products, true)?;
    check_source_calls(&references.resolve(id).ok(), products)
}
