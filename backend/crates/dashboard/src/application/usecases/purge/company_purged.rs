use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use super::super::require_system;
use crate::application::repositories::{LayoutRepository, PurgeTarget};

pub(crate) struct PurgeCompanyLayoutsRequest {
    pub(crate) inbox: InboxEntry,
}

pub(crate) struct PurgeCompanyLayoutsResponse {
    pub(crate) data: Option<u64>,
}

pub(crate) struct PurgeCompanyLayoutsUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl PurgeCompanyLayoutsUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyLayoutsRequest,
    ) -> Result<PurgeCompanyLayoutsResponse, UseCaseError> {
        require_system(actor.caller().kind())?;

        let origin = actor.clone();
        let company_id = actor.company_id();
        let data = self
            .layout_repository
            .purge(
                PurgeTarget::Company(company_id),
                &request.inbox,
                Box::new(move |deleted| {
                    ActionPerformed::new(&origin, "dashboard.company_purged", "company", company_id)
                        .after(json!({ "deleted_layouts": deleted }))
                }),
            )
            .await?;

        Ok(PurgeCompanyLayoutsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{is_forbidden, layout, owner, saved};
    use crate::enterprise::value_objects::Scope;

    #[tokio::test]
    async fn deletes_the_company_member_layouts_and_default_once() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        fake.add(saved(company, Scope::Member(user), layout()));
        fake.add(saved(company, Scope::Company, layout()));
        let elsewhere = fake.add(saved(Uuid::now_v7(), Scope::Member(user), layout()));
        let usecase = PurgeCompanyLayoutsUseCase::new(fake.clone());
        let inbox = InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "dashboard.CompanyPurged",
        };
        let system = Actor::system(None, company);

        let first = usecase
            .handle(
                &system,
                PurgeCompanyLayoutsRequest {
                    inbox: inbox.clone(),
                },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(&system, PurgeCompanyLayoutsRequest { inbox })
            .await
            .unwrap();

        assert_eq!(first.data, Some(2));
        assert_eq!(again.data, None);
        assert_eq!(fake.layouts(), vec![elsewhere]);
        let action = &fake.actions()[0];
        assert_eq!(action.action, "dashboard.company_purged");
        assert_eq!(action.entity_id, company);
        assert_eq!(action.after, Some(json!({ "deleted_layouts": 2 })));
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let company = Uuid::now_v7();
        let result = PurgeCompanyLayoutsUseCase::new(FakeDashboard::new())
            .handle(
                &owner(company, Uuid::now_v7()),
                PurgeCompanyLayoutsRequest {
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "dashboard.CompanyPurged",
                    },
                },
            )
            .await;

        assert!(is_forbidden(&result, "system"));
    }
}
