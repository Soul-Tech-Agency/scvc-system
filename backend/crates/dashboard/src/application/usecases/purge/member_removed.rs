use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::super::require_system;
use crate::application::repositories::{LayoutRepository, PurgeTarget};

pub(crate) struct RemoveMemberLayoutRequest {
    pub(crate) user_id: Uuid,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct RemoveMemberLayoutResponse {
    pub(crate) data: Option<u64>,
}

pub(crate) struct RemoveMemberLayoutUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl RemoveMemberLayoutUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RemoveMemberLayoutRequest,
    ) -> Result<RemoveMemberLayoutResponse, UseCaseError> {
        require_system(actor.caller().kind())?;

        let origin = actor.clone();
        let user_id = request.user_id;
        let data = self
            .layout_repository
            .purge(
                PurgeTarget::Member {
                    company_id: actor.company_id(),
                    user_id,
                    up_to: request.occurred_at,
                },
                &request.inbox,
                Box::new(move |deleted| {
                    ActionPerformed::new(&origin, "dashboard.member_removed", "member", user_id)
                        .after(json!({ "deleted_layouts": deleted }))
                        .subject_ids([user_id])
                }),
            )
            .await?;

        Ok(RemoveMemberLayoutResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{is_forbidden, layout, member, saved};
    use crate::enterprise::entities::SavedLayout;
    use crate::enterprise::value_objects::Scope;

    fn request(
        user_id: Uuid,
        occurred_at: DateTime<Utc>,
        event_id: Uuid,
    ) -> RemoveMemberLayoutRequest {
        RemoveMemberLayoutRequest {
            user_id,
            occurred_at,
            inbox: InboxEntry {
                event_id,
                subscriber: "dashboard.MemberRemoved",
            },
        }
    }

    #[tokio::test]
    async fn deletes_the_member_layout_of_that_company_once() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        fake.add(saved(company, Scope::Member(user), layout()));
        let colleague = fake.add(saved(company, Scope::Member(Uuid::now_v7()), layout()));
        let default = fake.add(saved(company, Scope::Company, layout()));
        let elsewhere = fake.add(saved(Uuid::now_v7(), Scope::Member(user), layout()));
        let usecase = RemoveMemberLayoutUseCase::new(fake.clone());
        let event_id = Uuid::now_v7();
        let system = Actor::system(None, company);

        let first = usecase
            .handle(&system, request(user, Utc::now(), event_id))
            .await
            .unwrap();
        let again = usecase
            .handle(&system, request(user, Utc::now(), event_id))
            .await
            .unwrap();

        assert_eq!(first.data, Some(1));
        assert_eq!(again.data, None);
        assert_eq!(fake.layouts(), vec![colleague, default, elsewhere]);
        let actions = fake.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "dashboard.member_removed");
        assert_eq!(actions[0].entity_id, user);
        assert_eq!(actions[0].after, Some(json!({ "deleted_layouts": 1 })));
        assert_eq!(actions[0].subject_ids, vec![user]);
    }

    #[tokio::test]
    async fn a_late_event_keeps_a_layout_saved_after_it() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let now = Utc::now();
        let readmitted = fake.add(SavedLayout::new(
            company,
            Scope::Member(user),
            layout(),
            now,
        ));

        let response = RemoveMemberLayoutUseCase::new(fake.clone())
            .handle(
                &Actor::system(None, company),
                request(user, now - Duration::minutes(1), Uuid::now_v7()),
            )
            .await
            .unwrap();

        assert_eq!(response.data, Some(0));
        assert_eq!(fake.layouts(), vec![readmitted]);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let company = Uuid::now_v7();
        let result = RemoveMemberLayoutUseCase::new(FakeDashboard::new())
            .handle(
                &member(company, Uuid::now_v7()),
                request(Uuid::now_v7(), Utc::now(), Uuid::now_v7()),
            )
            .await;

        assert!(is_forbidden(&result, "system"));
    }
}
