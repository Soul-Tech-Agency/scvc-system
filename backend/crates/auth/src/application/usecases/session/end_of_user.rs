use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::session::Session;

pub struct EndUserSessionsRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct EndUserSessionsResponse {
    pub data: Vec<Session>,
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

        let mut sessions = self
            .session_repository
            .all_active(request.user_id, now)
            .await?;
        if sessions.is_empty() {
            self.session_repository.record_inbox(&request.inbox).await?;
            return Ok(EndUserSessionsResponse { data: sessions });
        }
        for session in &mut sessions {
            session.end(now);
        }
        let ids: Vec<_> = sessions.iter().map(Session::id).collect();

        let action = ActionPerformed::new(caller, "auth.user_removed", "user", request.user_id)
            .after(json!({ "sessions": ids.len() }))
            .subject_ids([request.user_id]);
        let ended = self
            .session_repository
            .end(request.user_id, &ids, now, &action, Some(&request.inbox))
            .await?;

        Ok(EndUserSessionsResponse {
            data: if ended { sessions } else { Vec::new() },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::list::tests::session_of;

    fn request(user_id: Uuid) -> EndUserSessionsRequest {
        EndUserSessionsRequest {
            user_id,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "auth.UserRemoved",
            },
        }
    }

    #[tokio::test]
    async fn ends_every_session_of_the_removed_user() {
        let user_id = Uuid::now_v7();
        let session = session_of(user_id);
        let stranger = session_of(Uuid::now_v7());
        let repository = Arc::new(FakeSessionRepository::with(vec![
            session.clone(),
            stranger.clone(),
        ]));
        let request = request(user_id);
        let inbox = request.inbox;

        let ended = EndUserSessionsUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap()
            .data;

        assert_eq!(ended.len(), 1);
        assert!(
            repository
                .stored(session.id())
                .unwrap()
                .ended_at()
                .is_some()
        );
        assert_eq!(repository.stored(stranger.id()).unwrap().ended_at(), None);
        assert!(repository.inbox_contains(&inbox));
        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.user_removed");
        assert_eq!(action.entity, "user");
        assert_eq!(action.after, Some(json!({ "sessions": 1 })));
    }

    #[tokio::test]
    async fn an_event_delivered_twice_ends_the_sessions_once() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeSessionRepository::with(vec![session_of(user_id)]));
        let first = request(user_id);
        let again = EndUserSessionsRequest {
            user_id,
            inbox: first.inbox,
        };
        let usecase = EndUserSessionsUseCase::new(repository.clone());
        usecase.handle(&Caller::system(None), first).await.unwrap();

        let response = usecase.handle(&Caller::system(None), again).await.unwrap();

        assert!(response.data.is_empty());
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn without_sessions_records_only_the_inbox_entry() {
        let repository = Arc::new(FakeSessionRepository::default());
        let request = request(Uuid::now_v7());
        let inbox = request.inbox;

        EndUserSessionsUseCase::new(repository.clone())
            .handle(&Caller::system(None), request)
            .await
            .unwrap();

        assert!(repository.inbox_contains(&inbox));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_ends_a_users_sessions() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeSessionRepository::with(vec![session_of(user_id)]));

        assert!(matches!(
            EndUserSessionsUseCase::new(repository)
                .handle(
                    &Caller::new(None, CallerKind::User(user_id)),
                    request(user_id)
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
