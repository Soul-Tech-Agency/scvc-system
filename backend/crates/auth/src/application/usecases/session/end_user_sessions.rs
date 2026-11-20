use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::require_system;

pub struct EndUserSessionsRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct EndUserSessionsResponse {
    pub data: u64,
}

pub struct EndUserSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl EndUserSessionsUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: EndUserSessionsRequest,
    ) -> Result<EndUserSessionsResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let ended = self
            .session_repository
            .count_active(request.user_id, now)
            .await?;
        let action = ActionPerformed::new(caller, "auth.user_removed", "user", request.user_id)
            .after(json!({ "sessions": ended }))
            .subject_ids([request.user_id]);

        let applied = self
            .session_repository
            .end_all(request.user_id, now, &action, Some(&request.inbox))
            .await?;

        Ok(EndUserSessionsResponse {
            data: if applied { ended } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::test_support::session;

    fn setup() -> (Arc<FakeSessionRepository>, EndUserSessionsUseCase) {
        let sessions = Arc::new(FakeSessionRepository::new(Arc::new(
            FakeLoginCodeRepository::default(),
        )));
        (sessions.clone(), EndUserSessionsUseCase::new(sessions))
    }

    fn request(user_id: Uuid, event_id: Uuid) -> EndUserSessionsRequest {
        EndUserSessionsRequest {
            user_id,
            inbox: InboxEntry {
                event_id,
                subscriber: "auth.UserRemoved",
            },
        }
    }

    #[tokio::test]
    async fn ends_all_sessions_of_the_removed_user() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        sessions.insert(session(user_id, Utc::now()));
        sessions.insert(session(Uuid::now_v7(), Utc::now()));

        let response = usecase
            .handle(&Caller::system(None), request(user_id, Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(response.data, 1);
        for stored in sessions.all() {
            assert_eq!(stored.ended_at().is_some(), stored.user_id() == user_id);
        }
        let actions = sessions.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.user_removed");
        assert_eq!(actions[0].subject_ids, vec![user_id]);
    }

    #[tokio::test]
    async fn ignores_an_event_already_processed() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        usecase
            .handle(&Caller::system(None), request(user_id, event_id))
            .await
            .unwrap();
        sessions.insert(session(user_id, Utc::now()));

        let response = usecase
            .handle(&Caller::system(None), request(user_id, event_id))
            .await
            .unwrap();

        assert_eq!(response.data, 0);
        assert!(sessions.all()[0].ended_at().is_none());
        assert_eq!(sessions.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_can_run_it() {
        let (_, usecase) = setup();
        let caller = Caller::new(None, CallerKind::User(Uuid::now_v7()));

        assert!(matches!(
            usecase
                .handle(&caller, request(Uuid::now_v7(), Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
