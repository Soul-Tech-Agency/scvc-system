use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{audit_both_sides, link_json};
use crate::application::repositories::traits::company_link_repository::{
    CompanyLinkRepository, CompanyLinkView,
};

pub struct RemoveCompanyLinkRequest {
    pub id: Uuid,
}

pub struct RemoveCompanyLinkResponse {
    pub data: CompanyLinkView,
}

pub struct RemoveCompanyLinkUseCase {
    company_link_repository: Arc<dyn CompanyLinkRepository>,
}

impl RemoveCompanyLinkUseCase {
    pub fn new(company_link_repository: Arc<dyn CompanyLinkRepository>) -> Self {
        Self {
            company_link_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCompanyLinkRequest,
    ) -> Result<RemoveCompanyLinkResponse, UseCaseError> {
        actor.caller().require_user()?;
        actor.require_owner()?;

        let view = self
            .company_link_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("company_link"))?;

        let action = ActionPerformed::new(
            actor,
            "party.company_link.remove",
            "company_link",
            view.link.id(),
        )
        .before(link_json(&view.link));
        self.company_link_repository
            .remove(&view.link, &audit_both_sides(actor, action, &view.link))
            .await?;

        Ok(RemoveCompanyLinkResponse { data: view })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::company_link_repository::FakeCompanyLinkRepository;
    use crate::application::usecases::company_link::{sides, view};
    use crate::application::usecases::fixtures::{company_owned_by, owner_of, restricted_in};

    #[tokio::test]
    async fn ac6_the_owner_of_either_side_removes_the_link_and_it_is_audited_in_both() {
        let sides = sides();
        for company in [&sides.farm, &sides.merchant] {
            let link = view(&sides);
            let links = Arc::new(FakeCompanyLinkRepository::with(vec![link.clone()]));

            let removed = RemoveCompanyLinkUseCase::new(links.clone())
                .handle(
                    &owner_of(company, Uuid::now_v7()),
                    RemoveCompanyLinkRequest { id: link.link.id() },
                )
                .await
                .unwrap()
                .data;

            assert_eq!(removed, link);
            assert!(links.stored().is_empty());
            let actions = links.actions();
            assert_eq!(actions.len(), 2);
            assert_eq!(actions[0].company_id, Some(company.id()));
            assert!(
                actions
                    .iter()
                    .all(|a| a.action == "party.company_link.remove")
            );
            let merchant_record = actions
                .iter()
                .find(|a| a.company_id == Some(sides.merchant.id()))
                .unwrap();
            assert_eq!(merchant_record.subject_ids, [link.link.partner_id()]);
            let farm_record = actions
                .iter()
                .find(|a| a.company_id == Some(sides.farm.id()))
                .unwrap();
            assert!(farm_record.subject_ids.is_empty());
            assert!(farm_record.before.is_some());
        }
    }

    #[tokio::test]
    async fn only_an_owner_removes() {
        let sides = sides();
        let link = view(&sides);
        let links = Arc::new(FakeCompanyLinkRepository::with(vec![link.clone()]));
        let usecase = RemoveCompanyLinkUseCase::new(links.clone());
        let key = Actor::integration(None, Uuid::now_v7(), sides.farm.id(), Default::default());

        for actor in [
            restricted_in(&sides.farm, Uuid::now_v7(), &["partner:delete"]),
            key,
        ] {
            assert!(matches!(
                usecase
                    .handle(&actor, RemoveCompanyLinkRequest { id: link.link.id() })
                    .await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        assert_eq!(links.stored().len(), 1);
    }

    #[tokio::test]
    async fn a_link_of_other_companies_is_not_found() {
        let sides = sides();
        let link = view(&sides);
        let links = Arc::new(FakeCompanyLinkRepository::with(vec![link.clone()]));
        let other = company_owned_by(Uuid::now_v7());

        assert!(matches!(
            RemoveCompanyLinkUseCase::new(links.clone())
                .handle(
                    &owner_of(&other, Uuid::now_v7()),
                    RemoveCompanyLinkRequest { id: link.link.id() },
                )
                .await,
            Err(UseCaseError::NotFound("company_link"))
        ));
        assert_eq!(links.stored().len(), 1);
    }
}
