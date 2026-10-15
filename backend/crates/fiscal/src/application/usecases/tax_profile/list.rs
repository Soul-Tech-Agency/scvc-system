use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::ensure_defaults;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

pub struct ListTaxProfilesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListTaxProfilesResponse {
    pub data: Vec<CustomerTaxProfile>,
    pub meta: PageMeta,
}

pub struct ListTaxProfilesUseCase {
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl ListTaxProfilesUseCase {
    pub fn new(tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>) -> Self {
        Self {
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTaxProfilesRequest,
    ) -> Result<ListTaxProfilesResponse, UseCaseError> {
        actor.require("tax_profile:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;

        let profiles = self
            .tax_profile_repository
            .list(actor.company_id(), &page)
            .await?;

        Ok(ListTaxProfilesResponse {
            data: profiles.items,
            meta: PageMeta::new(&page, profiles.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::{member, tax_profile};

    fn request() -> ListTaxProfilesRequest {
        ListTaxProfilesRequest {
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn the_first_read_creates_the_three_system_profiles_ordered_by_name() {
        let company_id = Uuid::now_v7();
        let usecase =
            ListTaxProfilesUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::default()));

        let response = usecase
            .handle(&member(company_id, &["tax_profile:read"]), request())
            .await
            .unwrap();

        assert_eq!(
            response
                .data
                .iter()
                .map(CustomerTaxProfile::name)
                .collect::<Vec<_>>(),
            [
                "Empresa contribuinte do ICMS",
                "Não contribuinte",
                "Produtor rural"
            ]
        );
        assert_eq!(response.meta.total, 3);
    }

    #[tokio::test]
    async fn hides_removed_profiles_and_other_companies() {
        let company_id = Uuid::now_v7();
        let mut removed = tax_profile(company_id, "Antigo");
        removed.remove().unwrap();
        let usecase =
            ListTaxProfilesUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                tax_profile(company_id, "Cooperativa"),
                removed,
                tax_profile(Uuid::now_v7(), "De outra"),
            ])));

        let names: Vec<String> = usecase
            .handle(&member(company_id, &["tax_profile:read"]), request())
            .await
            .unwrap()
            .data
            .iter()
            .map(|profile| profile.name().to_string())
            .collect();

        assert_eq!(
            names,
            [
                "Cooperativa",
                "Empresa contribuinte do ICMS",
                "Não contribuinte",
                "Produtor rural"
            ]
        );
    }

    #[tokio::test]
    async fn requires_tax_profile_read() {
        let usecase =
            ListTaxProfilesUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::default()));

        assert!(matches!(
            usecase
                .handle(&member(Uuid::now_v7(), &[]), request())
                .await,
            Err(UseCaseError::Forbidden("tax_profile:read"))
        ));
    }
}
