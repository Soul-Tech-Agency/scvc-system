use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, require_person, save};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct SaveCompanyDashboardRequest {
    pub(crate) layout: Value,
    pub(crate) version: Option<i32>,
}

pub(crate) struct SaveCompanyDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct SaveCompanyDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl SaveCompanyDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: SaveCompanyDashboardRequest,
    ) -> Result<SaveCompanyDashboardResponse, UseCaseError> {
        require_person(actor)?;
        actor.require_owner()?;

        let saved = save(
            &self.layout_repository,
            actor,
            Scope::Company,
            &request.layout,
            request.version,
        )
        .await?;

        Ok(SaveCompanyDashboardResponse {
            data: DashboardView::of(Some(saved)),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::document::tests::sample;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{
        is_changed, is_forbidden, key, layout, member, owner, saved,
    };
    use crate::enterprise::value_objects::Source;

    fn request(version: Option<i32>) -> SaveCompanyDashboardRequest {
        SaveCompanyDashboardRequest {
            layout: sample(),
            version,
        }
    }

    #[tokio::test]
    async fn the_owner_saves_the_default_with_the_version_rule() {
        let fake = FakeDashboard::new();
        let company = Uuid::now_v7();
        let actor = owner(company, Uuid::now_v7());
        let own = fake.add(saved(
            company,
            Scope::Member(actor.user_id().unwrap()),
            layout(),
        ));
        let usecase = SaveCompanyDashboardUseCase::new(fake.clone());

        let first = usecase.handle(&actor, request(None)).await.unwrap().data;
        let stale = usecase.handle(&actor, request(None)).await;
        let second = usecase.handle(&actor, request(Some(1))).await.unwrap().data;

        assert_eq!(first.source, Source::Company);
        assert!(is_changed(&stale));
        assert_eq!(second.version, Some(2));
        assert!(fake.layouts().contains(&own));
        let action = fake.actions().pop().unwrap();
        assert_eq!(action.action, "dashboard.company_layout.save");
        assert_eq!(action.entity, "company_layout");
        assert!(action.subject_ids.is_empty());
        assert_eq!(
            action.after,
            Some(json!({ "layout": sample(), "version": 2 }))
        );
    }

    #[tokio::test]
    async fn a_restricted_member_or_a_key_cannot_save_it() {
        let fake = FakeDashboard::new();
        let company = Uuid::now_v7();
        let usecase = SaveCompanyDashboardUseCase::new(fake.clone());

        let restricted = usecase
            .handle(&member(company, Uuid::now_v7()), request(None))
            .await;
        let integration = usecase.handle(&key(company), request(None)).await;

        assert!(is_forbidden(&restricted, "owner"));
        assert!(is_forbidden(&integration, "user"));
        assert!(fake.layouts().is_empty());
    }
}
