use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::super::require_system;
use crate::application::repositories::{LayoutRepository, PurgeTarget};

pub(crate) struct PurgeUserLayoutsRequest {
    pub(crate) user_id: Uuid,
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct PurgeUserLayoutsResponse {
    pub(crate) data: Option<u64>,
}

pub(crate) struct PurgeUserLayoutsUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl PurgeUserLayoutsUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserLayoutsRequest,
    ) -> Result<PurgeUserLayoutsResponse, UseCaseError> {
        require_system(caller.kind())?;

        let origin = caller.clone();
        let user_id = request.user_id;
        let data = self
            .layout_repository
            .purge(
                PurgeTarget::User(user_id),
                &request.inbox,
                Box::new(move |deleted| {
                    ActionPerformed::new(&origin, "dashboard.user_purged", "user", user_id)
                        .after(json!({ "deleted_layouts": deleted }))
                        .subject_ids([user_id])
                }),
            )
            .await?;

        Ok(PurgeUserLayoutsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{layout, saved};
    use crate::enterprise::value_objects::Scope;

    #[tokio::test]
    async fn deletes_every_layout_of_the_user_in_every_company_once() {
        let fake = FakeDashboard::new();
        let (user, other) = (Uuid::now_v7(), Uuid::now_v7());
        let company = Uuid::now_v7();
        fake.add(saved(company, Scope::Member(user), layout()));
        fake.add(saved(Uuid::now_v7(), Scope::Member(user), layout()));
        let kept = fake.add(saved(company, Scope::Member(other), layout()));
        let default = fake.add(saved(company, Scope::Company, layout()));
        let usecase = PurgeUserLayoutsUseCase::new(fake.clone());
        let inbox = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "dashboard.UserPurged",
        };
        let request = || PurgeUserLayoutsRequest {
            user_id: user,
            inbox: inbox.clone(),
        };

        let first = usecase
            .handle(&Caller::system(None), request())
            .await
            .unwrap();
        let again = usecase
            .handle(&Caller::system(None), request())
            .await
            .unwrap();

        assert_eq!(first.data, Some(2));
        assert_eq!(again.data, None);
        assert_eq!(fake.layouts(), vec![kept, default]);
        let action = &fake.actions()[0];
        assert_eq!(action.action, "dashboard.user_purged");
        assert_eq!(action.company_id, None);
        assert_eq!(action.after, Some(json!({ "deleted_layouts": 2 })));
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let caller = Caller::new(None, shared_kernel::CallerKind::User(Uuid::now_v7()));
        let result = PurgeUserLayoutsUseCase::new(FakeDashboard::new())
            .handle(
                &caller,
                PurgeUserLayoutsRequest {
                    user_id: Uuid::now_v7(),
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "dashboard.UserPurged",
                    },
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
    }
}
