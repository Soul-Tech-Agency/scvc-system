use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, require_person, save};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct SaveDashboardRequest {
    pub(crate) layout: Value,
    pub(crate) version: Option<i32>,
}

pub(crate) struct SaveDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct SaveDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl SaveDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: SaveDashboardRequest,
    ) -> Result<SaveDashboardResponse, UseCaseError> {
        let user_id = require_person(actor)?;

        let saved = save(
            &self.layout_repository,
            actor,
            Scope::Member(user_id),
            &request.layout,
            request.version,
        )
        .await?;

        Ok(SaveDashboardResponse {
            data: DashboardView::of(Some(saved)),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::document::tests::sample;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{
        empty, is_changed, is_forbidden, key, member, saved,
    };
    use crate::enterprise::value_objects::Source;

    fn request(version: Option<i32>) -> SaveDashboardRequest {
        SaveDashboardRequest {
            layout: sample(),
            version,
        }
    }

    #[tokio::test]
    async fn the_first_save_inserts_and_the_next_needs_the_current_version() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let actor = member(company, user);
        let usecase = SaveDashboardUseCase::new(fake.clone());

        let first = usecase.handle(&actor, request(None)).await.unwrap().data;
        let second = usecase.handle(&actor, request(Some(1))).await.unwrap().data;
        let stale = usecase.handle(&actor, request(Some(1))).await;
        let again_new = usecase.handle(&actor, request(None)).await;

        assert_eq!(first.source, Source::Member);
        assert_eq!(first.version, Some(1));
        assert_eq!(second.version, Some(2));
        assert!(is_changed(&stale));
        assert!(is_changed(&again_new));
        assert_eq!(fake.layouts().len(), 1);
        assert_eq!(fake.actions().len(), 2);
    }

    #[tokio::test]
    async fn a_version_without_a_saved_copy_is_a_conflict() {
        let result = SaveDashboardUseCase::new(FakeDashboard::new())
            .handle(&member(Uuid::now_v7(), Uuid::now_v7()), request(Some(3)))
            .await;

        assert!(is_changed(&result));
    }

    #[tokio::test]
    async fn records_the_layout_before_and_after_with_the_user_as_subject() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let previous = fake.add(saved(company, Scope::Member(user), empty()));
        let response = SaveDashboardUseCase::new(fake.clone())
            .handle(&member(company, user), request(Some(1)))
            .await
            .unwrap();

        let action = fake.actions().pop().unwrap();
        assert_eq!(action.action, "dashboard.layout.save");
        assert_eq!(action.entity, "layout");
        assert_eq!(action.entity_id, previous.id());
        assert_eq!(action.company_id, Some(company));
        assert_eq!(
            action.before,
            Some(json!({ "layout": { "schema_version": 1, "cards": [] }, "version": 1 }))
        );
        assert_eq!(
            action.after,
            Some(json!({ "layout": sample(), "version": 2 }))
        );
        assert_eq!(action.subject_ids, vec![user]);
        assert!(action.personal_fields.is_empty());
        assert_eq!(response.data.version, Some(2));
    }

    #[tokio::test]
    async fn a_first_save_has_no_before() {
        let fake = FakeDashboard::new();
        SaveDashboardUseCase::new(fake.clone())
            .handle(&member(Uuid::now_v7(), Uuid::now_v7()), request(None))
            .await
            .unwrap();

        assert_eq!(fake.actions()[0].before, None);
    }

    #[tokio::test]
    async fn an_invalid_layout_writes_nothing() {
        let fake = FakeDashboard::new();
        let mut layout = sample();
        layout["cards"][0]["w"] = json!(20);

        let result = SaveDashboardUseCase::new(fake.clone())
            .handle(
                &member(Uuid::now_v7(), Uuid::now_v7()),
                SaveDashboardRequest {
                    layout,
                    version: None,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "layout",
                ..
            }))
        ));
        assert!(fake.layouts().is_empty());
        assert!(fake.actions().is_empty());
    }

    #[tokio::test]
    async fn each_member_and_each_company_has_its_own_copy() {
        let fake = FakeDashboard::new();
        let (company, other_company, user, colleague) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let usecase = SaveDashboardUseCase::new(fake.clone());

        usecase
            .handle(&member(company, user), request(None))
            .await
            .unwrap();
        let colleague_first = usecase
            .handle(&member(company, colleague), request(None))
            .await;
        let other_company_first = usecase
            .handle(&member(other_company, user), request(None))
            .await;

        assert!(colleague_first.is_ok());
        assert!(other_company_first.is_ok());
        assert_eq!(fake.layouts().len(), 3);
    }

    #[tokio::test]
    async fn an_integration_key_cannot_save() {
        let fake = FakeDashboard::new();
        let result = SaveDashboardUseCase::new(fake.clone())
            .handle(&key(Uuid::now_v7()), request(None))
            .await;

        assert!(is_forbidden(&result, "user"));
        assert!(fake.layouts().is_empty());
    }
}
