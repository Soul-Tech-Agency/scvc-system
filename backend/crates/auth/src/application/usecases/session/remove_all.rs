use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::traits::session_repository::SessionRepository;

pub struct RemoveAllSessionsRequest {}

pub struct RemoveAllSessionsResponse {
    pub data: u64,
}

pub struct RemoveAllSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl RemoveAllSessionsUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: RemoveAllSessionsRequest,
    ) -> Result<RemoveAllSessionsResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let now = Utc::now();
        let ended = self.session_repository.count_active(user_id, now).await?;
        let action = ActionPerformed::new(caller, "auth.session.remove_all", "user", user_id)
            .after(json!({ "sessions": ended }))
            .subject_ids([user_id]);

        self.session_repository
            .end_all(user_id, now, &action, None)
            .await?;

        Ok(RemoveAllSessionsResponse { data: ended })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::test_support::{session, user};

    fn setup() -> (Arc<FakeSessionRepository>, RemoveAllSessionsUseCase) {
        let sessions = Arc::new(FakeSessionRepository::new(Arc::new(
            FakeLoginCodeRepository::default(),
        )));
        (sessions.clone(), RemoveAllSessionsUseCase::new(sessions))
    }

    #[tokio::test]
    async fn ends_every_session_of_the_user_only() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        sessions.insert(session(user_id, Utc::now()));
        sessions.insert(session(user_id, Utc::now()));
        let other = session(Uuid::now_v7(), Utc::now());
        sessions.insert(other.clone());

        let response = usecase
            .handle(&user(user_id), RemoveAllSessionsRequest {})
            .await
            .unwrap();

        assert_eq!(response.data, 2);
        for stored in sessions.all() {
            assert_eq!(stored.ended_at().is_some(), stored.user_id() == user_id);
        }
        let actions = sessions.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.session.remove_all");
        assert_eq!(actions[0].after, Some(json!({ "sessions": 2 })));
    }

    #[tokio::test]
    async fn requires_a_user() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    RemoveAllSessionsRequest {}
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }
}
