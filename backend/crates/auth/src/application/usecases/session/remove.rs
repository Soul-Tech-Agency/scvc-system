use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, session_json};
use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::session::Session;

pub struct RemoveSessionRequest {
    pub id: Option<Uuid>,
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
        let id = request.id.ok_or(UseCaseError::Unauthenticated)?;

        let now = Utc::now();
        let mut session = self
            .session_repository
            .find_active(user_id, id, now)
            .await?
            .ok_or(UseCaseError::NotFound("session"))?;
        let before = session_json(&session);
        session.end(now);
        let action = ActionPerformed::new(caller, "auth.session.remove", "session", session.id())
            .before(before)
            .after(session_json(&session))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([user_id]);

        self.session_repository.end(&session, &action).await?;

        Ok(RemoveSessionResponse { data: session })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::test_support::{session, user};

    fn setup() -> (Arc<FakeSessionRepository>, RemoveSessionUseCase) {
        let sessions = Arc::new(FakeSessionRepository::new(Arc::new(
            FakeLoginCodeRepository::default(),
        )));
        (sessions.clone(), RemoveSessionUseCase::new(sessions))
    }

    #[tokio::test]
    async fn ends_one_of_the_users_sessions() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let target = session(user_id, Utc::now());
        let other = session(user_id, Utc::now());
        sessions.insert(target.clone());
        sessions.insert(other.clone());

        let response = usecase
            .handle(
                &user(user_id),
                RemoveSessionRequest {
                    id: Some(target.id()),
                },
            )
            .await
            .unwrap();

        assert!(response.data.ended_at().is_some());
        let stored = sessions.all();
        assert!(
            stored
                .iter()
                .find(|s| s.id() == target.id())
                .unwrap()
                .ended_at()
                .is_some()
        );
        assert!(
            stored
                .iter()
                .find(|s| s.id() == other.id())
                .unwrap()
                .ended_at()
                .is_none()
        );
        let actions = sessions.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.session.remove");
        assert_eq!(actions[0].subject_ids, vec![user_id]);
        assert_eq!(actions[0].personal_fields.len(), 2);
    }

    #[tokio::test]
    async fn cannot_end_another_users_session() {
        let (sessions, usecase) = setup();
        let target = session(Uuid::now_v7(), Utc::now());
        sessions.insert(target.clone());

        assert!(matches!(
            usecase
                .handle(
                    &user(Uuid::now_v7()),
                    RemoveSessionRequest {
                        id: Some(target.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("session"))
        ));
        assert!(sessions.all()[0].ended_at().is_none());
    }

    #[tokio::test]
    async fn an_ended_session_is_not_found() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let mut target = session(user_id, Utc::now());
        target.end(Utc::now());
        sessions.insert(target.clone());

        assert!(matches!(
            usecase
                .handle(
                    &user(user_id),
                    RemoveSessionRequest {
                        id: Some(target.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("session"))
        ));
    }

    #[tokio::test]
    async fn without_a_current_session_is_unauthenticated() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(&user(Uuid::now_v7()), RemoveSessionRequest { id: None })
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn an_integration_key_is_forbidden() {
        let (_, usecase) = setup();
        let caller = Caller::new(None, CallerKind::Integration(Uuid::now_v7()));

        assert!(matches!(
            usecase
                .handle(&caller, RemoveSessionRequest { id: None })
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
