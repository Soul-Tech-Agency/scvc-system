use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::session::Session;

pub struct RemoveAllSessionsRequest;

pub struct RemoveAllSessionsResponse {
    pub data: Vec<Session>,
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

        let mut sessions = self.session_repository.all_active(user_id, now).await?;
        if sessions.is_empty() {
            return Ok(RemoveAllSessionsResponse { data: sessions });
        }
        for session in &mut sessions {
            session.end(now);
        }
        let ids: Vec<_> = sessions.iter().map(Session::id).collect();

        let action = ActionPerformed::new(caller, "auth.session.remove_all", "user", user_id)
            .after(json!({ "sessions": ids.len() }))
            .subject_ids([user_id]);
        self.session_repository
            .end(user_id, &ids, now, &action, None)
            .await?;

        Ok(RemoveAllSessionsResponse { data: sessions })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::user_caller;
    use crate::application::usecases::session::list::tests::session_of;

    #[tokio::test]
    async fn ends_every_session_of_the_user_including_the_current_one() {
        let user_id = Uuid::now_v7();
        let first = session_of(user_id);
        let second = session_of(user_id);
        let stranger = session_of(Uuid::now_v7());
        let repository = Arc::new(FakeSessionRepository::with(vec![
            first.clone(),
            second.clone(),
            stranger.clone(),
        ]));

        let ended = RemoveAllSessionsUseCase::new(repository.clone())
            .handle(&user_caller(user_id), RemoveAllSessionsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(ended.len(), 2);
        assert!(ended.iter().all(|session| session.ended_at().is_some()));
        assert!(repository.stored(first.id()).unwrap().ended_at().is_some());
        assert!(repository.stored(second.id()).unwrap().ended_at().is_some());
        assert_eq!(repository.stored(stranger.id()).unwrap().ended_at(), None);
    }

    #[tokio::test]
    async fn records_one_action_with_the_count() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeSessionRepository::with(vec![
            session_of(user_id),
            session_of(user_id),
        ]));

        RemoveAllSessionsUseCase::new(repository.clone())
            .handle(&user_caller(user_id), RemoveAllSessionsRequest)
            .await
            .unwrap();

        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.session.remove_all");
        assert_eq!(actions[0].entity_id, user_id);
        assert_eq!(actions[0].after, Some(json!({ "sessions": 2 })));
        assert_eq!(actions[0].subject_ids, [user_id]);
    }

    #[tokio::test]
    async fn without_active_sessions_writes_nothing() {
        let repository = Arc::new(FakeSessionRepository::default());

        let ended = RemoveAllSessionsUseCase::new(repository.clone())
            .handle(&user_caller(Uuid::now_v7()), RemoveAllSessionsRequest)
            .await
            .unwrap()
            .data;

        assert!(ended.is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn needs_a_logged_in_user() {
        let repository = Arc::new(FakeSessionRepository::default());

        assert!(matches!(
            RemoveAllSessionsUseCase::new(repository)
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    RemoveAllSessionsRequest
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn an_integration_or_the_system_cannot_end_the_sessions_of_a_user() {
        let session = session_of(Uuid::now_v7());
        let repository = Arc::new(FakeSessionRepository::with(vec![session.clone()]));

        for kind in [CallerKind::Integration(Uuid::now_v7()), CallerKind::System] {
            assert!(matches!(
                RemoveAllSessionsUseCase::new(repository.clone())
                    .handle(&Caller::new(None, kind), RemoveAllSessionsRequest)
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert_eq!(repository.stored(session.id()), Some(session));
    }
}
