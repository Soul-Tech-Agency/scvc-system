use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::{DataCounts, SessionRepository};
use crate::application::usecases::require_system;

pub struct PurgeUserDataRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct PurgeUserDataResponse {
    pub data: DataCounts,
}

pub struct PurgeUserDataUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl PurgeUserDataUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserDataRequest,
    ) -> Result<PurgeUserDataResponse, UseCaseError> {
        require_system(caller)?;

        let counts = self
            .session_repository
            .count_user_data(request.user_id)
            .await?;
        let action = ActionPerformed::new(caller, "auth.user_purged", "user", request.user_id)
            .after(json!({ "login_codes": counts.codes, "sessions": counts.sessions }))
            .subject_ids([request.user_id]);

        let applied = self
            .session_repository
            .purge_user(request.user_id, &action, &request.inbox)
            .await?;

        Ok(PurgeUserDataResponse {
            data: if applied {
                counts
            } else {
                DataCounts::default()
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::test_support::session;
    use crate::enterprise::entities::login_code::LoginCode;

    fn setup() -> (
        Arc<FakeLoginCodeRepository>,
        Arc<FakeSessionRepository>,
        PurgeUserDataUseCase,
    ) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let sessions = Arc::new(FakeSessionRepository::new(codes.clone()));
        (codes, sessions.clone(), PurgeUserDataUseCase::new(sessions))
    }

    fn code(user_id: Uuid) -> LoginCode {
        LoginCode::new(
            user_id,
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            Utc::now(),
        )
        .unwrap()
    }

    fn request(user_id: Uuid, event_id: Uuid) -> PurgeUserDataRequest {
        PurgeUserDataRequest {
            user_id,
            inbox: InboxEntry {
                event_id,
                subscriber: "auth.UserPurged",
            },
        }
    }

    #[tokio::test]
    async fn deletes_the_users_sessions_and_codes() {
        let (codes, sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        codes.insert(code(user_id));
        codes.insert(code(other));
        sessions.insert(session(user_id, Utc::now()));
        sessions.insert(session(user_id, Utc::now()));
        sessions.insert(session(other, Utc::now()));

        let response = usecase
            .handle(&Caller::system(None), request(user_id, Uuid::now_v7()))
            .await
            .unwrap();

        assert_eq!(
            response.data,
            DataCounts {
                codes: 1,
                sessions: 2
            }
        );
        assert!(codes.all().iter().all(|code| code.user_id() == other));
        assert!(
            sessions
                .all()
                .iter()
                .all(|session| session.user_id() == other)
        );
        let actions = sessions.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.user_purged");
        assert_eq!(actions[0].entity_id, user_id);
        assert_eq!(
            actions[0].after,
            Some(json!({ "login_codes": 1, "sessions": 2 }))
        );
    }

    #[tokio::test]
    async fn ignores_an_event_already_processed() {
        let (codes, sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let event_id = Uuid::now_v7();
        usecase
            .handle(&Caller::system(None), request(user_id, event_id))
            .await
            .unwrap();
        codes.insert(code(user_id));

        usecase
            .handle(&Caller::system(None), request(user_id, event_id))
            .await
            .unwrap();

        assert_eq!(codes.all().len(), 1);
        assert_eq!(sessions.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_can_run_it() {
        let (_, _, usecase) = setup();
        let caller = Caller::new(None, CallerKind::User(Uuid::now_v7()));

        assert!(matches!(
            usecase
                .handle(&caller, request(Uuid::now_v7(), Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
