use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::session::Session;

pub struct ListSessionsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListSessionsResponse {
    pub data: Vec<Session>,
    pub meta: PageMeta,
}

pub struct ListSessionsUseCase {
    session_repository: Arc<dyn SessionRepository>,
}

impl ListSessionsUseCase {
    pub fn new(session_repository: Arc<dyn SessionRepository>) -> Self {
        Self { session_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ListSessionsRequest,
    ) -> Result<ListSessionsResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let sessions = self
            .session_repository
            .list_active(user_id, Utc::now(), &page)
            .await?;

        Ok(ListSessionsResponse {
            data: sessions.items,
            meta: PageMeta::new(&page, sessions.total),
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::TimeDelta;
    use shared_kernel::{CallerKind, DomainError};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::fixtures::user_caller;
    use crate::enterprise::entities::session::SessionRecord;
    use crate::enterprise::value_objects::secret::SecretHash;

    pub fn session_of(user_id: Uuid) -> Session {
        Session::new(
            user_id,
            SecretHash::of(&Uuid::now_v7().to_string()),
            Some("203.0.113.7"),
            Some("Mozilla/5.0"),
        )
        .unwrap()
    }

    pub fn expired_session_of(user_id: Uuid) -> Session {
        let session = session_of(user_id);
        let created_at = session.created_at() - TimeDelta::days(31);
        Session::restore(SessionRecord {
            id: session.id(),
            user_id,
            token_hash: session.token_hash().clone(),
            device_hash: None,
            ip: None,
            user_agent: None,
            created_at,
            expires_at: created_at + TimeDelta::days(30),
            ended_at: None,
        })
        .unwrap()
    }

    fn request() -> ListSessionsRequest {
        ListSessionsRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn lists_only_the_active_sessions_of_the_user_newest_first() {
        let user_id = Uuid::now_v7();
        let older = session_of(user_id);
        let newer = session_of(user_id);
        let mut ended = session_of(user_id);
        ended.end(Utc::now());
        let repository = Arc::new(FakeSessionRepository::with(vec![
            older.clone(),
            newer.clone(),
            ended,
            expired_session_of(user_id),
            session_of(Uuid::now_v7()),
        ]));

        let response = ListSessionsUseCase::new(repository)
            .handle(&user_caller(user_id), request())
            .await
            .unwrap();

        assert_eq!(response.data, vec![newer, older]);
        assert_eq!(response.meta.total, 2);
        assert_eq!(response.meta.page, 1);
        assert_eq!(response.meta.per_page, 20);
    }

    #[tokio::test]
    async fn paginates() {
        let user_id = Uuid::now_v7();
        let sessions: Vec<Session> = (0..3).map(|_| session_of(user_id)).collect();
        let repository = Arc::new(FakeSessionRepository::with(sessions.clone()));

        let response = ListSessionsUseCase::new(repository)
            .handle(
                &user_caller(user_id),
                ListSessionsRequest {
                    page: Some(2),
                    per_page: Some(2),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, vec![sessions[0].clone()]);
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn rejects_an_invalid_page() {
        let repository = Arc::new(FakeSessionRepository::default());

        assert!(matches!(
            ListSessionsUseCase::new(repository)
                .handle(
                    &user_caller(Uuid::now_v7()),
                    ListSessionsRequest {
                        page: Some(0),
                        per_page: None
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid { .. }))
        ));
    }

    #[tokio::test]
    async fn needs_a_logged_in_user() {
        let repository = Arc::new(FakeSessionRepository::default());
        let usecase = ListSessionsUseCase::new(repository);

        assert!(matches!(
            usecase
                .handle(&Caller::new(None, CallerKind::Anonymous), request())
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
        assert!(matches!(
            usecase
                .handle(
                    &Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
                    request()
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
