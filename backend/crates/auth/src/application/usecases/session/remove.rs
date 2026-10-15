use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, session_json};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::session::Session;

pub struct RemoveSessionRequest {
    pub id: Uuid,
}

pub struct RemoveSessionResponse {
    pub data: Session,
}

pub struct RemoveSessionUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl RemoveSessionUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: RemoveSessionRequest,
    ) -> Result<RemoveSessionResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let now = Utc::now();

        let mut session = self
            .session_repository
            .find_active(user_id, request.id, now)
            .await?
            .filter(|session| session.is_active(now))
            .ok_or(UseCaseError::NotFound("session"))?;
        let before = session_json(&session);
        session.end(now);

        let action = ActionPerformed::new(caller, "auth.session.remove", "session", session.id())
            .before(before)
            .after(session_json(&session))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user_id]);
        self.session_repository.save(&session, &action).await?;

        Ok(RemoveSessionResponse { data: session })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::user_caller;
    use crate::application::usecases::session::list::tests::{expired_session_of, session_of};

    #[tokio::test]
    async fn ends_one_session_of_the_user() {
        let user_id = Uuid::now_v7();
        let session = session_of(user_id);
        let other = session_of(user_id);
        let repository = Arc::new(FakeSessionRepository::with(vec![
            session.clone(),
            other.clone(),
        ]));

        let ended = RemoveSessionUseCase::new(repository.clone())
            .handle(
                &user_caller(user_id),
                RemoveSessionRequest { id: session.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(ended.ended_at().is_some());
        assert_eq!(repository.stored(session.id()), Some(ended));
        assert_eq!(repository.stored(other.id()).unwrap().ended_at(), None);
    }

    #[tokio::test]
    async fn audits_before_and_after_with_the_personal_fields() {
        let user_id = Uuid::now_v7();
        let session = session_of(user_id);
        let repository = Arc::new(FakeSessionRepository::with(vec![session.clone()]));

        RemoveSessionUseCase::new(repository.clone())
            .handle(
                &user_caller(user_id),
                RemoveSessionRequest { id: session.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.action, "auth.session.remove");
        assert!(action.before.as_ref().unwrap()["ended_at"].is_null());
        assert!(action.after.as_ref().unwrap()["ended_at"].is_string());
        assert_eq!(action.personal_fields, ["/ip", "/user_agent"]);
        assert_eq!(action.subject_ids, [user_id]);
    }

    #[tokio::test]
    async fn a_session_of_another_user_is_not_found() {
        let session = session_of(Uuid::now_v7());
        let repository = Arc::new(FakeSessionRepository::with(vec![session.clone()]));

        assert!(matches!(
            RemoveSessionUseCase::new(repository.clone())
                .handle(
                    &user_caller(Uuid::now_v7()),
                    RemoveSessionRequest { id: session.id() }
                )
                .await,
            Err(UseCaseError::NotFound("session"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_ended_or_expired_session_is_not_found() {
        let user_id = Uuid::now_v7();
        let mut ended = session_of(user_id);
        ended.end(Utc::now());
        let expired = expired_session_of(user_id);
        let repository = Arc::new(FakeSessionRepository::with(vec![
            ended.clone(),
            expired.clone(),
        ]));

        for id in [ended.id(), expired.id()] {
            assert!(matches!(
                RemoveSessionUseCase::new(repository.clone())
                    .handle(&user_caller(user_id), RemoveSessionRequest { id })
                    .await,
                Err(UseCaseError::NotFound("session"))
            ));
        }
    }

    #[tokio::test]
    async fn needs_a_logged_in_user() {
        let repository = Arc::new(FakeSessionRepository::default());

        assert!(matches!(
            RemoveSessionUseCase::new(repository)
                .handle(
                    &Caller::new(None, CallerKind::Anonymous),
                    RemoveSessionRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn an_integration_or_the_system_cannot_end_a_session() {
        let user_id = Uuid::now_v7();
        let session = session_of(user_id);
        let repository = Arc::new(FakeSessionRepository::with(vec![session.clone()]));

        for kind in [CallerKind::Integration(Uuid::now_v7()), CallerKind::System] {
            assert!(matches!(
                RemoveSessionUseCase::new(repository.clone())
                    .handle(
                        &Caller::new(None, kind),
                        RemoveSessionRequest { id: session.id() }
                    )
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert_eq!(repository.stored(session.id()), Some(session));
        assert!(repository.actions().is_empty());
    }
}
