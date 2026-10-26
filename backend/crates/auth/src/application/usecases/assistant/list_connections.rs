use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_connection::AssistantConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectionView {
    #[default]
    Own,
    Company,
}

pub struct ListConnectionsRequest {
    pub view: ConnectionView,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListConnectionsResponse {
    pub data: Vec<AssistantConnection>,
    pub meta: PageMeta,
}

pub struct ListConnectionsUseCase {
    assistant_repository: Arc<dyn AssistantRepository>,
}

impl ListConnectionsUseCase {
    pub fn new(assistant_repository: Arc<dyn AssistantRepository>) -> Self {
        Self {
            assistant_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListConnectionsRequest,
    ) -> Result<ListConnectionsResponse, UseCaseError> {
        let user_id = match request.view {
            ConnectionView::Own => Some(actor.caller().require_user()?),
            ConnectionView::Company => {
                actor.require_owner()?;
                None
            }
        };
        let page = PageRequest::new(request.page, request.per_page)?;
        let found = self
            .assistant_repository
            .list_connections(actor.company_id(), user_id, &page)
            .await?;

        Ok(ListConnectionsResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{TimeDelta, Utc};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::assistant_repository::FakeAssistantRepository;
    use crate::application::usecases::fixtures::{connection, integration, restricted};

    fn member(user_id: Uuid, company_id: Uuid, owner: bool) -> Actor {
        Actor::user(None, user_id, company_id, owner, BTreeSet::new())
    }

    fn request(view: ConnectionView) -> ListConnectionsRequest {
        ListConnectionsRequest {
            view,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn a_member_sees_only_his_active_connections_last_used_first() {
        let (ana, beto, company_id) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let never = connection(ana, company_id);
        let used = AssistantConnection {
            last_used_at: Some(Utc::now() - TimeDelta::hours(1)),
            ..connection(ana, company_id)
        };
        let revoked = AssistantConnection {
            revoked_at: Some(Utc::now()),
            ..connection(ana, company_id)
        };
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![
                never.clone(),
                used.clone(),
                revoked,
                connection(beto, company_id),
                connection(ana, Uuid::now_v7()),
            ],
            vec![],
        ));

        let response = ListConnectionsUseCase::new(repository)
            .handle(
                &member(ana, company_id, false),
                request(ConnectionView::Own),
            )
            .await
            .unwrap();

        assert_eq!(response.data, [used, never]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn the_owner_sees_every_members_connection() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeAssistantRepository::with(
            vec![],
            vec![
                connection(Uuid::now_v7(), company_id),
                connection(Uuid::now_v7(), company_id),
                connection(Uuid::now_v7(), Uuid::now_v7()),
            ],
            vec![],
        ));

        let response = ListConnectionsUseCase::new(repository)
            .handle(
                &member(Uuid::now_v7(), company_id, true),
                request(ConnectionView::Company),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 2);
    }

    #[tokio::test]
    async fn only_the_owner_sees_the_company_view_and_keys_have_no_own_view() {
        let usecase = ListConnectionsUseCase::new(Arc::new(FakeAssistantRepository::default()));
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(
                    &restricted(company_id, &[]),
                    request(ConnectionView::Company)
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(&integration(company_id, &[]), request(ConnectionView::Own))
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
