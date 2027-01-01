use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{PartnerProfile, partners, resolve};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::application::usecases::tax_profile::ensure_defaults;
use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

pub struct ListPartnerTaxProfilesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub profile_id: Option<Uuid>,
}

pub struct ListPartnerTaxProfilesResponse {
    pub data: Vec<PartnerProfile>,
    pub meta: PageMeta,
}

pub struct ListPartnerTaxProfilesUseCase {
    partner_tax_profile_repository: Arc<dyn PartnerTaxProfileRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl ListPartnerTaxProfilesUseCase {
    pub fn new(
        partner_tax_profile_repository: Arc<dyn PartnerTaxProfileRepository>,
        tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            partner_tax_profile_repository,
            tax_profile_repository,
            partner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPartnerTaxProfilesRequest,
    ) -> Result<ListPartnerTaxProfilesResponse, UseCaseError> {
        actor.require("partner_tax_profile:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;

        let set = self
            .partner_tax_profile_repository
            .list(actor.company_id(), request.profile_id, &page)
            .await?;
        let mut details = partners(
            self.partner_directory.as_ref(),
            actor.company_id(),
            set.items
                .iter()
                .map(PartnerTaxProfile::partner_id)
                .collect(),
        )
        .await?;
        let entries = set
            .items
            .iter()
            .map(|profile| {
                (
                    profile.partner_id(),
                    details.remove(&profile.partner_id()),
                    Some(*profile),
                )
            })
            .collect();
        let data = resolve(
            self.tax_profile_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            entries,
        )
        .await?;

        Ok(ListPartnerTaxProfilesResponse {
            data,
            meta: PageMeta::new(&page, set.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::partner_tax_profile_repository::FakePartnerTaxProfileRepository;
    use crate::application::usecases::fixtures::{BUYER_CNPJ, member, partner, tax_profile};
    use crate::application::usecases::partner_tax_profile::ProfileSource;

    #[tokio::test]
    async fn lists_the_partners_with_a_profile_set_filtered_by_profile_with_their_data() {
        let company_id = Uuid::now_v7();
        let cooperative = tax_profile(company_id, "Cooperativa");
        let exporter = tax_profile(company_id, "Exportadora");
        let (first, second, gone) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let usecase = ListPartnerTaxProfilesUseCase::new(
            Arc::new(FakePartnerTaxProfileRepository::with(vec![
                PartnerTaxProfile::new(company_id, first, cooperative.id()),
                PartnerTaxProfile::new(company_id, second, exporter.id()),
                PartnerTaxProfile::new(company_id, gone, cooperative.id()),
                PartnerTaxProfile::new(Uuid::now_v7(), Uuid::now_v7(), cooperative.id()),
            ])),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                cooperative.clone(),
                exporter,
            ])),
            Arc::new(
                FakePartnerDirectory::default()
                    .with(company_id, partner(first, "Coop A", BUYER_CNPJ, None, "PR"))
                    .with(company_id, partner(second, "Exp", BUYER_CNPJ, None, "PR")),
            ),
        );

        let response = usecase
            .handle(
                &member(company_id, &["partner_tax_profile:read"]),
                ListPartnerTaxProfilesRequest {
                    page: None,
                    per_page: None,
                    profile_id: Some(cooperative.id()),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        assert!(
            response
                .data
                .iter()
                .all(|row| row.source == ProfileSource::Set)
        );
        assert!(
            response
                .data
                .iter()
                .all(|row| row.profile.as_ref().unwrap().id() == cooperative.id())
        );
        let named: Vec<Option<&str>> = response
            .data
            .iter()
            .map(|row| row.partner.as_ref().map(|partner| partner.name.as_str()))
            .collect();
        assert!(named.contains(&Some("Coop A")));
        assert!(named.contains(&None));
    }

    #[tokio::test]
    async fn requires_partner_tax_profile_read() {
        let usecase = ListPartnerTaxProfilesUseCase::new(
            Arc::new(FakePartnerTaxProfileRepository::default()),
            Arc::new(FakeCustomerTaxProfileRepository::default()),
            Arc::new(FakePartnerDirectory::default()),
        );

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &[]),
                    ListPartnerTaxProfilesRequest {
                        page: None,
                        per_page: None,
                        profile_id: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("partner_tax_profile:read"))
        ));
    }
}
