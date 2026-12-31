use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::credential_repository::{
    CredentialCount, CredentialRepository, StaleBefore,
};
use crate::enterprise::entities::login_code::FAILED_TRY_LIMIT;

const LOGIN_CODE_RETENTION: TimeDelta = TimeDelta::hours(24);
const SESSION_RETENTION: TimeDelta = TimeDelta::days(30);
const LOGIN_ACTIVITY_RETENTION: TimeDelta = TimeDelta::hours(24);

pub struct CleanUpRequest;

pub struct CleanUpResponse {
    pub data: CredentialCount,
}

pub struct CleanUpUseCase {
    credential_repository: Arc<dyn CredentialRepository>,
}

impl CleanUpUseCase {
    pub fn new(credential_repository: Arc<dyn CredentialRepository>) -> Self {
        Self {
            credential_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: CleanUpRequest,
    ) -> Result<CleanUpResponse, UseCaseError> {
        require_system(caller)?;
        let now = Utc::now();
        let before = StaleBefore {
            login_codes: now - LOGIN_CODE_RETENTION,
            login_code_attempts: now - FAILED_TRY_LIMIT.window,
            sessions: now - SESSION_RETENTION,
            login_activity: now - LOGIN_ACTIVITY_RETENTION,
        };

        let stale = self.credential_repository.count_stale(&before).await?;
        if stale.is_zero() {
            return Ok(CleanUpResponse { data: stale });
        }

        let action = ActionPerformed::new(caller, "auth.clean_up", "clean_up", Uuid::now_v7())
            .after(json!({
                "sessions": stale.sessions,
                "login_codes": stale.login_codes,
                "login_code_attempts": stale.login_code_attempts,
                "login_activity": stale.login_activity,
                "login_notices": stale.login_notices,
            }));
        self.credential_repository
            .clean_up(&before, &action)
            .await?;

        Ok(CleanUpResponse { data: stale })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;
    use shared_kernel::value_objects::{Channel, LoginCodePurpose};

    use super::*;
    use crate::application::repositories::fakes::credential_repository::FakeCredentialRepository;
    use crate::application::repositories::fakes::login_activity_repository::{
        FakeLoginActivityRepository, LoginNotice,
    };
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::login_try;
    use crate::enterprise::entities::login_code::{LoginCode, LoginCodeRecord};
    use crate::enterprise::entities::session::{Session, SessionRecord};
    use crate::enterprise::value_objects::secret::SecretHash;

    fn code_created_hours_ago(hours: i64) -> LoginCode {
        let created_at = Utc::now() - TimeDelta::hours(hours);
        LoginCode::restore(LoginCodeRecord {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            purpose: LoginCodePurpose::Login,
            purge_request_id: None,
            channel: Channel::Email,
            destination: "ana@example.com".to_string(),
            code_hash: "hash".to_string(),
            attempts: 0,
            expires_at: created_at + TimeDelta::minutes(10),
            used_at: None,
            created_at,
        })
        .unwrap()
    }

    fn session(created_days_ago: i64, ended_days_ago: Option<i64>) -> Session {
        let now = Utc::now();
        let created_at = now - TimeDelta::days(created_days_ago);
        Session::restore(SessionRecord {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            token_hash: SecretHash::of(&Uuid::now_v7().to_string()),
            device_hash: None,
            ip: None,
            user_agent: None,
            created_at,
            expires_at: created_at + TimeDelta::days(30),
            ended_at: ended_days_ago.map(|days| now - TimeDelta::days(days)),
        })
        .unwrap()
    }

    struct Setup {
        codes: Arc<FakeLoginCodeRepository>,
        sessions: Arc<FakeSessionRepository>,
        credentials: Arc<FakeCredentialRepository>,
    }

    fn setup(codes: Vec<LoginCode>, sessions: Vec<Session>) -> Setup {
        let codes = Arc::new(FakeLoginCodeRepository::with(codes));
        let sessions = Arc::new(FakeSessionRepository::with(sessions));
        let credentials = Arc::new(FakeCredentialRepository::new(
            sessions.clone(),
            codes.clone(),
        ));
        Setup {
            codes,
            sessions,
            credentials,
        }
    }

    #[tokio::test]
    async fn deletes_codes_older_than_24_hours() {
        let old = code_created_hours_ago(25);
        let recent = code_created_hours_ago(23);
        let setup = setup(vec![old, recent.clone()], vec![]);

        let cleaned = CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(cleaned.login_codes, 1);
        assert_eq!(setup.codes.all(), vec![recent]);
    }

    #[tokio::test]
    async fn deletes_code_tries_older_than_24_hours() {
        let user_id = Uuid::now_v7();
        let setup = setup(vec![], vec![]);
        let now = Utc::now();
        setup.codes.add_failed_tries(
            user_id,
            2,
            now - TimeDelta::hours(24) - TimeDelta::minutes(1),
        );
        setup
            .codes
            .add_failed_tries(user_id, 1, now - TimeDelta::hours(23));

        let cleaned = CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(cleaned.login_code_attempts, 2);
        let left = setup.codes.tries();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].at, now - TimeDelta::hours(23));
    }

    #[tokio::test]
    async fn a_try_outlives_its_deleted_code_and_the_action_counts_only_what_was_deleted() {
        let old = code_created_hours_ago(25);
        let setup = setup(vec![old.clone()], vec![]);
        let now = Utc::now();
        setup.codes.add_failed_tries(
            old.user_id(),
            1,
            now - TimeDelta::hours(24) - TimeDelta::minutes(1),
        );
        setup.codes.add_failed_tries(
            old.user_id(),
            1,
            now - TimeDelta::hours(24) + TimeDelta::minutes(5),
        );

        CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap();

        assert!(setup.codes.all().is_empty());
        assert_eq!(setup.codes.tries().len(), 1);
        assert_eq!(
            setup.credentials.actions()[0].after,
            Some(json!({
                "sessions": 0,
                "login_codes": 1,
                "login_code_attempts": 1,
                "login_activity": 0,
                "login_notices": 0,
            }))
        );
    }

    #[tokio::test]
    async fn deletes_login_tries_and_warnings_older_than_24_hours_and_counts_them() {
        let user_id = Uuid::now_v7();
        let hours_ago = |hours: i64| shared_kernel::now() - TimeDelta::hours(hours);
        let recent = login_try(user_id, hours_ago(23));
        let recent_notice = LoginNotice {
            user_id: Uuid::now_v7(),
            notified_at: hours_ago(23),
        };
        let activity = Arc::new(FakeLoginActivityRepository::with(
            vec![
                login_try(user_id, hours_ago(25)),
                login_try(Uuid::now_v7(), hours_ago(25)),
                recent.clone(),
            ],
            vec![
                LoginNotice {
                    user_id,
                    notified_at: hours_ago(25),
                },
                recent_notice,
            ],
        ));
        let credentials =
            Arc::new(FakeCredentialRepository::default().with_activity(activity.clone()));

        let cleaned = CleanUpUseCase::new(credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap()
            .data;

        assert_eq!((cleaned.login_activity, cleaned.login_notices), (2, 1));
        assert_eq!(activity.all(), vec![recent]);
        assert_eq!(activity.notices(), vec![recent_notice]);
        assert_eq!(
            credentials.actions()[0].after,
            Some(json!({
                "sessions": 0,
                "login_codes": 0,
                "login_code_attempts": 0,
                "login_activity": 2,
                "login_notices": 1,
            }))
        );
    }

    #[tokio::test]
    async fn deletes_sessions_ended_or_expired_more_than_30_days_ago() {
        let ended_long_ago = session(40, Some(31));
        let ended_recently = session(40, Some(29));
        let expired_long_ago = session(61, None);
        let expired_recently = session(59, None);
        let active = session(1, None);
        let setup = setup(
            vec![],
            vec![
                ended_long_ago,
                ended_recently.clone(),
                expired_long_ago,
                expired_recently.clone(),
                active.clone(),
            ],
        );

        let cleaned = CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(cleaned.sessions, 2);
        let left: Vec<Uuid> = setup.sessions.all().iter().map(Session::id).collect();
        assert_eq!(
            left,
            vec![ended_recently.id(), expired_recently.id(), active.id()]
        );
    }

    #[tokio::test]
    async fn records_one_action_with_the_counts() {
        let setup = setup(vec![code_created_hours_ago(30)], vec![session(61, None)]);

        CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap();

        let actions = setup.credentials.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "auth.clean_up");
        assert_eq!(
            actions[0].after,
            Some(json!({
                "sessions": 1,
                "login_codes": 1,
                "login_code_attempts": 0,
                "login_activity": 0,
                "login_notices": 0,
            }))
        );
    }

    #[tokio::test]
    async fn with_nothing_to_delete_writes_nothing() {
        let setup = setup(vec![code_created_hours_ago(1)], vec![session(1, None)]);

        let cleaned = CleanUpUseCase::new(setup.credentials.clone())
            .handle(&Caller::system(None), CleanUpRequest)
            .await
            .unwrap()
            .data;

        assert!(cleaned.is_zero());
        assert!(setup.credentials.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_cleans_up() {
        let setup = setup(vec![code_created_hours_ago(30)], vec![]);

        assert!(matches!(
            CleanUpUseCase::new(setup.credentials.clone())
                .handle(
                    &Caller::new(None, CallerKind::User(Uuid::now_v7())),
                    CleanUpRequest
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
        assert_eq!(setup.codes.all().len(), 1);
    }
}
