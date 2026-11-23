use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, current, require_person, reset};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct ResetDashboardRequest;

pub(crate) struct ResetDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct ResetDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl ResetDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: ResetDashboardRequest,
    ) -> Result<ResetDashboardResponse, UseCaseError> {
        let user_id = require_person(actor)?;

        reset(&self.layout_repository, actor, Scope::Member(user_id)).await?;
        let data = current(&self.layout_repository, actor, &[Scope::Company]).await?;

        Ok(ResetDashboardResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{empty, is_forbidden, key, layout, member, saved};
    use crate::enterprise::value_objects::Source;

    #[tokio::test]
    async fn deletes_only_the_member_copy_and_answers_the_default() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let own = fake.add(saved(company, Scope::Member(user), empty()));
        let colleague = fake.add(saved(company, Scope::Member(Uuid::now_v7()), layout()));
        let default = fake.add(saved(company, Scope::Company, layout()));
        let elsewhere = fake.add(saved(Uuid::now_v7(), Scope::Member(user), layout()));

        let response = ResetDashboardUseCase::new(fake.clone())
            .handle(&member(company, user), ResetDashboardRequest)
            .await
            .unwrap();

        assert_eq!(response.data.source, Source::Company);
        assert_eq!(fake.layouts(), vec![colleague, default, elsewhere]);
        let action = fake.actions().pop().unwrap();
        assert_eq!(action.action, "dashboard.layout.reset");
        assert_eq!(action.entity_id, own.id());
        assert_eq!(
            action.before,
            Some(json!({ "layout": { "schema_version": 1, "cards": [] }, "version": 1 }))
        );
        assert_eq!(action.after, None);
        assert_eq!(action.subject_ids, vec![user]);
    }

    #[tokio::test]
    async fn without_a_saved_copy_it_records_nothing() {
        let fake = FakeDashboard::new();

        let response = ResetDashboardUseCase::new(fake.clone())
            .handle(
                &member(Uuid::now_v7(), Uuid::now_v7()),
                ResetDashboardRequest,
            )
            .await
            .unwrap();

        assert_eq!(response.data.source, Source::None);
        assert!(fake.actions().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_reset() {
        let result = ResetDashboardUseCase::new(FakeDashboard::new())
            .handle(&key(Uuid::now_v7()), ResetDashboardRequest)
            .await;

        assert!(is_forbidden(&result, "user"));
    }
}
