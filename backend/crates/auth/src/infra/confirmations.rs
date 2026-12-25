use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;

use crate::application::usecases::assistant::claim_confirmed_item::{
    ClaimConfirmedItemRequest, ClaimConfirmedItemUseCase, ConfirmedItem, ItemRun,
};
use crate::application::usecases::assistant::finish_confirmed_item::{
    FinishConfirmedItemRequest, FinishConfirmedItemUseCase,
};
use crate::infra::database::assistant_confirmation_repository::PgAssistantConfirmationRepository;

pub const CONFIRMATION_HEADER: &str = "assistant-confirmation";
pub const CONFIRMATIONS_PATH: &str = "/assistant/confirmations";

fn json(body: &[u8]) -> Option<Value> {
    if body.is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_slice(body).ok()
}

/// Whether the header names a confirmation that exists and is the caller's, expired or not.
pub async fn holds_confirmation(
    pool: &PgPool,
    actor: &Actor,
    header: &str,
) -> Result<bool, UseCaseError> {
    let repository = Arc::new(PgAssistantConfirmationRepository::new(pool.clone()));
    ClaimConfirmedItemUseCase::new(repository)
        .holds(actor, header)
        .await
}

pub async fn claim_confirmed_item(
    pool: &PgPool,
    app_url: &str,
    actor: &Actor,
    header: Option<&str>,
    method: &str,
    path: &str,
    body: &[u8],
) -> Result<ConfirmedItem, UseCaseError> {
    let repository = Arc::new(PgAssistantConfirmationRepository::new(pool.clone()));
    Ok(ClaimConfirmedItemUseCase::new(repository)
        .handle(
            actor,
            ClaimConfirmedItemRequest {
                app_url: app_url.to_string(),
                header: header.map(str::to_string),
                method: method.to_string(),
                path: path.to_string(),
                body: json(body),
            },
        )
        .await?
        .data)
}

pub async fn finish_confirmed_item(
    pool: &PgPool,
    actor: &Actor,
    run: ItemRun,
    status: u16,
    body: &[u8],
) -> Result<(), UseCaseError> {
    let repository = Arc::new(PgAssistantConfirmationRepository::new(pool.clone()));
    FinishConfirmedItemUseCase::new(repository)
        .handle(
            actor,
            FinishConfirmedItemRequest {
                run,
                status,
                response: json(body).unwrap_or(Value::Null),
            },
        )
        .await?;
    Ok(())
}
