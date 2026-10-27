use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::company_link_repository::{
    CompanyLinkRepository, CompanyLinkView,
};
use crate::enterprise::entities::company_link::CompanyLink;

fn has_side(view: &CompanyLinkView, company_id: Uuid) -> bool {
    view.link.farm_company_id() == company_id || view.link.grain_merchant_company_id() == company_id
}

#[derive(Default)]
pub struct FakeCompanyLinkRepository {
    links: Mutex<Vec<CompanyLinkView>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeCompanyLinkRepository {
    pub fn with(links: Vec<CompanyLinkView>) -> Self {
        Self {
            links: Mutex::new(links),
            ..Self::default()
        }
    }

    pub fn stored(&self) -> Vec<CompanyLink> {
        self.all().into_iter().map(|view| view.link).collect()
    }

    pub fn views(&self) -> Vec<CompanyLinkView> {
        self.all()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<CompanyLinkView> {
        self.links.lock().unwrap().clone()
    }
}

#[async_trait]
impl CompanyLinkRepository for FakeCompanyLinkRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyLinkView>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|view| view.link.id() == id && has_side(view, company_id)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<CompanyLinkView>, RepositoryError> {
        let mut views: Vec<CompanyLinkView> = self
            .all()
            .into_iter()
            .filter(|view| has_side(view, company_id))
            .collect();
        views.sort_by_key(|view| std::cmp::Reverse((view.link.created_at(), view.link.id())));
        Ok(paginate(views, page))
    }

    async fn exists(
        &self,
        farm_company_id: Uuid,
        grain_merchant_company_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|view| {
            view.link.farm_company_id() == farm_company_id
                && view.link.grain_merchant_company_id() == grain_merchant_company_id
        }))
    }

    async fn register(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut links = self.links.lock().unwrap();
        if links.iter().any(|view| {
            view.link.farm_company_id() == link.farm_company_id()
                && view.link.grain_merchant_company_id() == link.grain_merchant_company_id()
        }) {
            return Err(RepositoryError::Conflict(
                "company_links_pair_key".to_string(),
            ));
        }
        links.push(CompanyLinkView {
            link: link.clone(),
            farm_name: String::new(),
            grain_merchant_name: String::new(),
            partner_name: String::new(),
            partner_removed: false,
        });
        self.actions.lock().unwrap().extend_from_slice(actions);
        Ok(())
    }

    async fn remove(
        &self,
        link: &CompanyLink,
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError> {
        let mut links = self.links.lock().unwrap();
        let before = links.len();
        links.retain(|view| view.link.id() != link.id());
        if links.len() == before {
            return Err(RepositoryError::Conflict("party.company_links".to_string()));
        }
        self.actions.lock().unwrap().extend_from_slice(actions);
        Ok(())
    }
}
