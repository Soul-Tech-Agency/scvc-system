use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{AddressFields, Document, PartnerType, Phone};
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, address, document_in_use, snapshot};
use crate::application::repositories::PartnerRepository;
use crate::enterprise::entities::{Partner, PartnerFields};

pub(crate) struct RegisterPartnerRequest {
    pub(crate) name: String,
    pub(crate) phone: String,
    pub(crate) document: String,
    pub(crate) types: Vec<PartnerType>,
    pub(crate) state_registration: Option<String>,
    pub(crate) address: Option<AddressFields>,
}

pub(crate) struct RegisterPartnerResponse {
    pub(crate) data: Partner,
}

pub(crate) struct RegisterPartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RegisterPartnerUseCase {
    pub(crate) fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPartnerRequest,
    ) -> Result<RegisterPartnerResponse, UseCaseError> {
        actor.require("partner:create")?;

        let partner = Partner::new(
            actor.company_id(),
            PartnerFields {
                name: request.name,
                phone: Phone::new(&request.phone)?,
                document: Document::new(&request.document)?,
                types: request.types,
                state_registration: request.state_registration,
                address: address(request.address)?,
            },
        )?;
        if self
            .partner_repository
            .exists_document(actor.company_id(), partner.document(), None)
            .await?
        {
            return Err(document_in_use().into());
        }

        let action = ActionPerformed::new(actor, "party.partner.register", "partner", partner.id())
            .after(snapshot(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository.register(&partner, &action).await?;

        Ok(RegisterPartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, owner, restricted, rule_code};
    use crate::enterprise::entities::partner::tests::fields;

    pub(crate) fn request() -> RegisterPartnerRequest {
        RegisterPartnerRequest {
            name: "João da Silva".into(),
            phone: "(14) 99999-9999".into(),
            document: "529.982.247-25".into(),
            types: vec![PartnerType::Producer],
            state_registration: Some("ISENTO".into()),
            address: Some(AddressFields {
                street: "Rua A".into(),
                number: "10".into(),
                complement: None,
                district: "Centro".into(),
                city: "Bauru".into(),
                city_code: "3506003".into(),
                state: "SP".into(),
                zip: "17010-000".into(),
            }),
        }
    }

    #[tokio::test]
    async fn registers_a_partner_in_the_active_company() {
        let fake = FakeParty::new();
        let company_id = Uuid::now_v7();
        let usecase = RegisterPartnerUseCase::new(fake.clone());

        let partner = usecase
            .handle(&owner(company_id, Uuid::now_v7()), request())
            .await
            .unwrap()
            .data;

        assert_eq!(partner.company_id(), company_id);
        assert_eq!(partner.document().as_str(), "52998224725");
        assert!(partner.address().is_some());
        assert!(fake.partner(partner.id()).is_some());
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.partner.register");
        assert_eq!(action.subject_ids, vec![partner.id()]);
    }

    #[tokio::test]
    async fn requires_partner_create() {
        let fake = FakeParty::new();
        let usecase = RegisterPartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(Uuid::now_v7(), Uuid::now_v7(), &["partner:read"]),
                request(),
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(fake.state().partners.is_empty());
    }

    #[tokio::test]
    async fn rejects_a_document_in_use_in_the_company() {
        let fake = FakeParty::new();
        let company_id = Uuid::now_v7();
        fake.add_partner(Partner::new(company_id, fields()).unwrap());
        let usecase = RegisterPartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(&owner(company_id, Uuid::now_v7()), request())
            .await;

        assert_eq!(rule_code(&result), Some("document_in_use"));
    }

    #[tokio::test]
    async fn the_same_document_is_allowed_in_another_company() {
        let fake = FakeParty::new();
        fake.add_partner(Partner::new(Uuid::now_v7(), fields()).unwrap());
        let usecase = RegisterPartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(&owner(Uuid::now_v7(), Uuid::now_v7()), request())
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn rejects_an_invalid_address() {
        let usecase = RegisterPartnerUseCase::new(FakeParty::new());
        let mut request = request();
        if let Some(address) = request.address.as_mut() {
            address.state = "XX".into();
        }

        let result = usecase
            .handle(&owner(Uuid::now_v7(), Uuid::now_v7()), request)
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "address.state",
                ..
            }))
        ));
    }
}
