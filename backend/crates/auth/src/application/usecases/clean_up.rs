use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::application::usecases::require_system;

const CODE_RETENTION_HOURS: i64 = 24;
const SESSION_RETENTION_DAYS: i64 = 30;

pub struct CleanUpRequest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanUpResponse {
    pub codes: u64,
    pub sessions: u64,
}

pub struct CleanUpUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl CleanUpUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: CleanUpRequest,
    ) -> Result<CleanUpResponse, UseCaseError> {
        require_system(caller)?;

        let now = Utc::now();
        let codes_before = now - Duration::hours(CODE_RETENTION_HOURS);
        let sessions_before = now - Duration::days(SESSION_RETENTION_DAYS);
        let stale = self
            .session_repository
            .count_stale(codes_before, sessions_before)
            .await?;
        if stale.codes == 0 && stale.sessions == 0 {
            return Ok(CleanUpResponse {
                codes: 0,
                sessions: 0,
            });
        }

        let action = ActionPerformed::new(caller, "auth.clean_up", "clean_up", Uuid::now_v7())
            .after(json!({ "login_codes": stale.codes, "sessions": stale.sessions }));
        let deleted = self
            .session_repository
            .clean_up(codes_before, sessions_before, &action)
            .await?;

        Ok(CleanUpResponse {
            codes: deleted.codes,
            sessions: deleted.sessions,
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::DateTime;
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::enterprise::entities::login_code::LoginCode;
    use crate::enterprise::entities::session::Session;

    fn setup() -> (
        Arc<FakeLoginCodeRepository>,
        Arc<FakeSessionRepository>,
        CleanUpUseCase,
    ) {
        let codes = Arc::new(FakeLoginCodeRepository::default());
        let sessions = Arc::new(FakeSessionRepository::new(codes.clone()));
        (codes, sessions.clone(), CleanUpUseCase::new(sessions))
    }

    fn code(created_at: DateTime<Utc>) -> LoginCode {
        LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com".into(),
            "hash".into(),
            created_at,
        )
        .unwrap()
    }

    fn session(created_at: DateTime<Utc>, ended_at: Option<DateTime<Utc>>) -> Session {
        let mut session = Session::new(
            Uuid::now_v7(),
            Uuid::now_v7().to_string(),
            None,
            None,
            created_at,
        )
        .unwrap();
        if let Some(ended_at) = ended_at {
            session.end(ended_at);
        }
        session
    }

    #[tokio::test]
    async fn deletes_old_codes_and_long_finished_sessions() {
        let (codes, sessions, usecase) = setup();
        let now = Utc::now();
        codes.insert(code(now - Duration::hours(25)));
        let recent_code = code(now - Duration::hours(23));
        codes.insert(recent_code.clone());
        let active = session(now - Duration::days(1), None);
        let recently_ended = session(now - Duration::days(40), Some(now - Duration::days(29)));
        let recently_expired = session(now - Duration::days(59), None);
        for kept in [&active, &recently_ended, &recently_expired] {
            sessions.insert(kept.clone());
        }
        sessions.insert(session(
            now - Duration::days(40),
            Some(now - Duration::days(31)),
        ));
        sessions.insert(session(now - Duration::days(61), None));

        let response = usecase
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap();

        assert_eq!(
            response,
            CleanUpResponse {
                codes: 1,
                sessions: 2
            }
        );
        assert_eq!(codes.all(), vec![recent_code]);
        let kept: Vec<Uuid> = sessions.all().iter().map(Session::id).collect();
        assert_eq!(
            kept,
            vec![active.id(), recently_ended.id(), recently_expired.id()]
        );
        let actions = sessions.actions.lock().unwrap();
        assert_eq!(actions[0].action, "auth.clean_up");
        assert_eq!(
            actions[0].after,
            Some(json!({ "login_codes": 1, "sessions": 2 }))
        );
    }

    #[tokio::test]
    async fn writes_nothing_when_there_is_nothing_to_delete() {
        let (_, sessions, usecase) = setup();

        let response = usecase
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap();

        assert_eq!(
            response,
            CleanUpResponse {
                codes: 0,
                sessions: 0
            }
        );
        assert!(sessions.actions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_can_run_it() {
        let (_, _, usecase) = setup();
        let caller = Caller::new(None, CallerKind::User(Uuid::now_v7()));

        assert!(matches!(
            usecase.handle(&caller, CleanUpRequest).await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
