use std::sync::Arc;

use chrono::Utc;
use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::session_repository::SessionRepository;
use crate::enterprise::entities::session::Session;

pub struct ListSessionsRequest {
    pub current_session_id: Option<Uuid>,
    pub page: PageRequest,
}

pub struct ListedSession {
    pub session: Session,
    pub current: bool,
}

pub struct ListSessionsResponse {
    pub data: Vec<ListedSession>,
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

        let page = self
            .session_repository
            .list_active(user_id, Utc::now(), &request.page)
            .await?;
        let data = page
            .items
            .into_iter()
            .map(|session| ListedSession {
                current: Some(session.id()) == request.current_session_id,
                session,
            })
            .collect();

        Ok(ListSessionsResponse {
            data,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::login_code_repository::FakeLoginCodeRepository;
    use crate::application::repositories::fakes::session_repository::FakeSessionRepository;
    use crate::application::usecases::session::test_support::{session, user};

    fn setup() -> (Arc<FakeSessionRepository>, ListSessionsUseCase) {
        let sessions = Arc::new(FakeSessionRepository::new(Arc::new(
            FakeLoginCodeRepository::default(),
        )));
        (sessions.clone(), ListSessionsUseCase::new(sessions))
    }

    fn request(current_session_id: Option<Uuid>) -> ListSessionsRequest {
        ListSessionsRequest {
            current_session_id,
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_only_the_users_active_sessions_and_marks_the_current_one() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        let now = Utc::now();
        let older = session(user_id, now - Duration::hours(1));
        let current = session(user_id, now);
        let mut ended = session(user_id, now);
        ended.end(now);
        let expired = session(user_id, now - Duration::days(31));
        let other = session(Uuid::now_v7(), now);
        for item in [&older, &current, &ended, &expired, &other] {
            sessions.insert(item.clone());
        }

        let response = usecase
            .handle(&user(user_id), request(Some(current.id())))
            .await
            .unwrap();

        let ids: Vec<(Uuid, bool)> = response
            .data
            .iter()
            .map(|item| (item.session.id(), item.current))
            .collect();
        assert_eq!(ids, vec![(current.id(), true), (older.id(), false)]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn paginates() {
        let (sessions, usecase) = setup();
        let user_id = Uuid::now_v7();
        for minutes in 0..3 {
            sessions.insert(session(user_id, Utc::now() - Duration::minutes(minutes)));
        }

        let response = usecase
            .handle(
                &user(user_id),
                ListSessionsRequest {
                    current_session_id: None,
                    page: PageRequest::new(Some(2), Some(2)).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(
            (
                response.meta.page,
                response.meta.per_page,
                response.meta.total
            ),
            (2, 2, 3)
        );
    }

    #[tokio::test]
    async fn requires_a_user() {
        let (_, usecase) = setup();

        assert!(matches!(
            usecase
                .handle(&Caller::new(None, CallerKind::Anonymous), request(None))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
        assert!(matches!(
            usecase
                .handle(
                    &Caller::new(None, CallerKind::Integration(Uuid::now_v7())),
                    request(None)
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
