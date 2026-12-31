use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PartnerProfile, partners, resolve};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::application::usecases::tax_profile::ensure_defaults;

pub struct GetPartnerTaxProfileRequest {
    pub partner_id: Uuid,
}

pub struct GetPartnerTaxProfileResponse {
    pub data: PartnerProfile,
}

pub struct GetPartnerTaxProfileUseCase {
    partner_tax_profile_repository: Arc<dyn PartnerTaxProfileRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
}

impl GetPartnerTaxProfileUseCase {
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
        request: GetPartnerTaxProfileRequest,
    ) -> Result<GetPartnerTaxProfileResponse, UseCaseError> {
        actor.require("partner_tax_profile:read")?;

        let partner = partners(
            self.partner_directory.as_ref(),
            actor.company_id(),
            vec![request.partner_id],
        )
        .await?
        .remove(&request.partner_id)
        .ok_or(UseCaseError::NotFound("partner"))?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;
        let set = self
            .partner_tax_profile_repository
            .find(actor.company_id(), request.partner_id)
            .await?;
        let resolved = resolve(
            self.tax_profile_repository.as_ref(),
            self.partner_directory.as_ref(),
            actor.company_id(),
            vec![(request.partner_id, Some(partner), set)],
        )
        .await?;

        resolved
            .into_iter()
            .next()
            .map(|data| GetPartnerTaxProfileResponse { data })
            .ok_or(UseCaseError::NotFound("partner"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::ports::partner_directory::PartnerDocument;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::partner_tax_profile_repository::FakePartnerTaxProfileRepository;
    use crate::application::usecases::fixtures::{
        BUYER_CNPJ, FARMER_CPF, document, member, partner, tax_profile,
    };
    use crate::application::usecases::partner_tax_profile::ProfileSource;
    use crate::enterprise::entities::partner_tax_profile::PartnerTaxProfile;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["partner_tax_profile:read"])
    }

    async fn profile_of(
        company_id: Uuid,
        info: crate::application::ports::partner_directory::PartnerInfo,
        set: Vec<PartnerTaxProfile>,
        profiles: Vec<crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile>,
    ) -> PartnerProfile {
        let partner_id = info.id;
        GetPartnerTaxProfileUseCase::new(
            Arc::new(FakePartnerTaxProfileRepository::with(set)),
            Arc::new(FakeCustomerTaxProfileRepository::with(profiles)),
            Arc::new(FakePartnerDirectory::default().with(company_id, info)),
        )
        .handle(
            &actor(company_id),
            GetPartnerTaxProfileRequest { partner_id },
        )
        .await
        .unwrap()
        .data
    }

    #[tokio::test]
    async fn without_one_set_the_profile_is_derived_from_the_partners_data() {
        let company_id = Uuid::now_v7();
        for (document, ie, expected) in [
            (FARMER_CPF, Some("9012345678"), "Produtor rural"),
            (
                BUYER_CNPJ,
                Some("9012345678"),
                "Empresa contribuinte do ICMS",
            ),
            (BUYER_CNPJ, Some("ISENTO"), "Não contribuinte"),
            (FARMER_CPF, None, "Não contribuinte"),
        ] {
            let resolved = profile_of(
                company_id,
                partner(Uuid::now_v7(), "Cliente", document, ie, "PR"),
                vec![],
                vec![],
            )
            .await;

            assert_eq!(resolved.source, ProfileSource::Derived);
            assert_eq!(resolved.profile.unwrap().name(), expected);
        }
    }

    #[tokio::test]
    async fn a_partner_with_several_documents_derives_the_profile_they_share() {
        let (company_id, partner_id) = (Uuid::now_v7(), Uuid::now_v7());
        let branch = |number: &str, registration: &str, removed| PartnerDocument {
            id: Uuid::now_v7(),
            partner_id,
            unit_name: None,
            document: document(number),
            state_registration: Some(registration.to_string()),
            address: None,
            removed,
        };
        let main = branch(BUYER_CNPJ, "9012345678", false);
        let taxpayer = Some("Empresa contribuinte do ICMS");

        for (other, expected) in [
            (branch("11444777000161", "1234567890", false), taxpayer),
            (branch("11444777000161", "ISENTO", false), None),
            (branch("11444777000161", "P-0123", false), None),
            (branch("11444777000161", "ISENTO", true), taxpayer),
        ] {
            let mut customer = partner(partner_id, "Cliente", BUYER_CNPJ, None, "PR");
            customer.document = None;
            let directory = FakePartnerDirectory::default().with(company_id, customer);
            directory.set_documents(partner_id, vec![main.clone(), other.clone()]);

            let resolved = GetPartnerTaxProfileUseCase::new(
                Arc::new(FakePartnerTaxProfileRepository::default()),
                Arc::new(FakeCustomerTaxProfileRepository::default()),
                Arc::new(directory),
            )
            .handle(
                &actor(company_id),
                GetPartnerTaxProfileRequest { partner_id },
            )
            .await
            .unwrap()
            .data;

            assert_eq!(resolved.source, ProfileSource::Derived);
            assert_eq!(
                resolved.profile.as_ref().map(|profile| profile.name()),
                expected,
                "{other:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_profile_set_for_the_partner_wins_and_the_derived_one_still_shows() {
        let company_id = Uuid::now_v7();
        let cooperative = tax_profile(company_id, "Cooperativa");
        let partner_id = Uuid::now_v7();

        let resolved = profile_of(
            company_id,
            partner(partner_id, "Coop", BUYER_CNPJ, Some("9012345678"), "PR"),
            vec![PartnerTaxProfile::new(
                company_id,
                partner_id,
                cooperative.id(),
            )],
            vec![cooperative.clone()],
        )
        .await;

        assert_eq!(resolved.source, ProfileSource::Set);
        assert_eq!(resolved.profile, Some(cooperative));
        assert_eq!(
            resolved.derived.unwrap().name(),
            "Empresa contribuinte do ICMS"
        );
    }

    #[tokio::test]
    async fn a_partner_party_does_not_find_in_the_company_is_not_found() {
        let company_id = Uuid::now_v7();
        let usecase = GetPartnerTaxProfileUseCase::new(
            Arc::new(FakePartnerTaxProfileRepository::default()),
            Arc::new(FakeCustomerTaxProfileRepository::default()),
            Arc::new(FakePartnerDirectory::default().with(
                Uuid::now_v7(),
                partner(Uuid::now_v7(), "Outro", FARMER_CPF, None, "PR"),
            )),
        );

        assert!(matches!(
            usecase
                .handle(
                    &actor(company_id),
                    GetPartnerTaxProfileRequest {
                        partner_id: Uuid::now_v7()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_profile:read"]),
                    GetPartnerTaxProfileRequest {
                        partner_id: Uuid::now_v7()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("partner_tax_profile:read"))
        ));
    }
}
