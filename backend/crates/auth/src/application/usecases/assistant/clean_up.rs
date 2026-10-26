use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::application::usecases::require_system;

const RETENTION: TimeDelta = TimeDelta::hours(24);

pub struct CleanUpAssistantRequest;

pub struct CleanUpAssistantResponse {
    pub data: i64,
}

pub struct CleanUpAssistantUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl CleanUpAssistantUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: CleanUpAssistantRequest,
    ) -> Result<CleanUpAssistantResponse, UseCaseError> {
        require_system(caller)?;
        let before = Utc::now() - RETENTION;
        let stale = self.assistant_repository.count_stale(before).await?;
        if stale == 0 {
            return Ok(CleanUpAssistantResponse { data: 0 });
        }
        let action = ActionPerformed::new(
            caller,
            "auth.assistant_clean_up",
            "clean_up",
            Uuid::now_v7(),
        )
        .after(json!({ "assistant_rows": stale }));
        self.assistant_repository.clean_up(before, &action).await?;
        Ok(CleanUpAssistantResponse { data: stale })
    }
}

#[cfg(test)]
mod tests {
    use crate::enterprise::entities::assistant_connection::TokenKind;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, token, user_caller};

    #[tokio::test]
    async fn deletes_tokens_expired_over_a_day_ago_and_keeps_the_rest() {
        let connection = connection(Uuid::now_v7(), Uuid::now_v7());
        let (_, live) = token(&connection, TokenKind::Access);
        let (_, mut old) = token(&connection, TokenKind::Refresh);
        old.expires_at = Utc::now() - TimeDelta::days(2);
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![connection],
            vec![live.clone(), old],
        ));

        let deleted = CleanUpAssistantUseCase::new(repository.clone())
            .handle(&Caller::system(None), CleanUpAssistantRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(deleted, 1);
        assert_eq!(repository.tokens(), [live]);
        assert_eq!(repository.actions()[0].action, "auth.assistant_clean_up");
    }

    #[tokio::test]
    async fn nothing_stale_records_nothing() {
        let repository = Arc::new(FakeAssistantRepository::default());

        CleanUpAssistantUseCase::new(repository.clone())
            .handle(&Caller::system(None), CleanUpAssistantRequest)
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
        assert!(
            CleanUpAssistantUseCase::new(repository)
                .handle(&user_caller(Uuid::now_v7()), CleanUpAssistantRequest)
                .await
                .is_err()
        );
    }
}
