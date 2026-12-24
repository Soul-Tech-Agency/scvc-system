use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;

const CLOCK_MARGIN: TimeDelta = TimeDelta::seconds(5);

pub struct DeleteMemberDashboardRequest {
    pub user_id: Uuid,
    pub removed_at: DateTime<Utc>,
    pub inbox: InboxEntry,
}

pub struct DeleteMemberDashboardResponse {
    pub data: bool,
}

pub struct DeleteMemberDashboardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl DeleteMemberDashboardUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeleteMemberDashboardRequest,
    ) -> Result<DeleteMemberDashboardResponse, UseCaseError> {
        require_system(actor.caller())?;

        let ended = self
            .dashboard_repository
            .find_created_until(
                actor.company_id(),
                request.user_id,
                request.removed_at + CLOCK_MARGIN,
            )
            .await?;
        let Some(ended) = ended else {
            self.dashboard_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(DeleteMemberDashboardResponse { data: false });
        };

        let cards = ended.layout["cards"].as_array().map_or(0, Vec::len);
        let action =
            ActionPerformed::new(actor, "dashboard.dashboard.delete", "dashboard", ended.id)
                .before(ended.layout.clone())
                .personal_fields((0..cards).map(|index| format!("/cards/{index}/title")))
                .subject_ids([ended.id, request.user_id]);
        let deleted = self
            .dashboard_repository
            .delete(&ended, &action, &request.inbox)
            .await?;

        Ok(DeleteMemberDashboardResponse { data: deleted })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::dashboard_repository::FakeDashboardRepository;
    use crate::application::usecases::fixtures::{card, layout, metric};
    use crate::enterprise::entities::dashboard::Dashboard;

    fn request(user_id: Uuid, removed_at: DateTime<Utc>) -> DeleteMemberDashboardRequest {
        DeleteMemberDashboardRequest {
            user_id,
            removed_at,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "dashboard.test",
            },
        }
    }

    fn dashboard(company_id: Uuid, user_id: Uuid) -> Dashboard {
        let cash = || card(metric("finance.account_balance", json!({})));
        Dashboard::new(company_id, user_id, layout(&[cash(), cash()]))
    }

    #[tokio::test]
    async fn deletes_the_members_dashboard_and_audits_it_with_its_titles_as_personal() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let (company_id, user_id, removed_at) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
        let stored = dashboard(company_id, user_id);
        repository.store_created_at(stored.clone(), removed_at - TimeDelta::days(1));

        let response = DeleteMemberDashboardUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, company_id),
                request(user_id, removed_at),
            )
            .await
            .unwrap();

        assert!(response.data);
        assert_eq!(repository.find(company_id, user_id).await.unwrap(), None);
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "dashboard.dashboard.delete");
        assert_eq!(actions[0].actor, CallerKind::System);
        assert_eq!(actions[0].company_id, Some(company_id));
        assert_eq!(actions[0].entity_id, stored.id());
        assert_eq!(actions[0].subject_ids, [stored.id(), user_id]);
        assert_eq!(
            actions[0].personal_fields,
            ["/cards/0/title", "/cards/1/title"]
        );
        let before = actions[0].before.as_ref().unwrap();
        assert_eq!(before["cards"][1]["title"], "Card de teste");
        assert_eq!(actions[0].after, None);
    }

    #[tokio::test]
    async fn the_margin_is_five_seconds_after_the_removal() {
        for (seconds, deleted) in [(-60, true), (0, true), (5, true), (6, false)] {
            let repository = Arc::new(FakeDashboardRepository::default());
            let (company_id, user_id, removed_at) = (Uuid::now_v7(), Uuid::now_v7(), Utc::now());
            repository.store_created_at(
                dashboard(company_id, user_id),
                removed_at + TimeDelta::seconds(seconds),
            );

            let response = DeleteMemberDashboardUseCase::new(repository.clone())
                .handle(
                    &Actor::system(None, company_id),
                    request(user_id, removed_at),
                )
                .await
                .unwrap();

            assert_eq!(response.data, deleted, "{seconds}");
            assert_eq!(repository.actions().len(), usize::from(deleted));
        }
    }

    #[tokio::test]
    async fn only_the_system_deletes() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let id = Uuid::now_v7();

        let refused = DeleteMemberDashboardUseCase::new(repository)
            .handle(
                &Actor::user(None, id, id, true, Default::default()),
                request(id, Utc::now()),
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("system"))));
    }
}
