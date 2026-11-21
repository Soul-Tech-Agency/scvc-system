use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{AddressFields, Document, PartnerType, Phone};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, address, document_in_use, snapshot};
use crate::application::repositories::PartnerRepository;
use crate::enterprise::entities::{Partner, PartnerFields};

pub(crate) struct UpdatePartnerRequest {
    pub(crate) id: Uuid,
    pub(crate) name: Option<String>,
    pub(crate) phone: Option<String>,
    pub(crate) document: Option<String>,
    pub(crate) types: Option<Vec<PartnerType>>,
    pub(crate) state_registration: Option<Option<String>>,
    pub(crate) address: Option<Option<AddressFields>>,
}

pub(crate) struct UpdatePartnerResponse {
    pub(crate) data: Partner,
}

pub(crate) struct UpdatePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl UpdatePartnerUseCase {
    pub(crate) fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePartnerRequest,
    ) -> Result<UpdatePartnerResponse, UseCaseError> {
        actor.require("partner:update")?;

        let mut partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let before = partner.clone();

        let current = partner.fields();
        let fields = PartnerFields {
            name: request.name.unwrap_or(current.name),
            phone: match request.phone {
                Some(phone) => Phone::new(&phone)?,
                None => current.phone,
            },
            document: match request.document {
                Some(document) => Document::new(&document)?,
                None => current.document,
            },
            types: request.types.unwrap_or(current.types),
            state_registration: request
                .state_registration
                .unwrap_or(current.state_registration),
            address: match request.address {
                Some(fields) => address(fields)?,
                None => current.address,
            },
        };
        partner.update(fields)?;
        if partner == before {
            return Ok(UpdatePartnerResponse { data: partner });
        }
        if partner.document() != before.document()
            && self
                .partner_repository
                .exists_document(actor.company_id(), partner.document(), Some(partner.id()))
                .await?
        {
            return Err(document_in_use().into());
        }

        let action = ActionPerformed::new(actor, "party.partner.update", "partner", partner.id())
            .before(snapshot(&before))
            .after(snapshot(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository.update(&partner, &action).await?;

        Ok(UpdatePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{
        is_forbidden, is_not_found, restricted, rule_code,
    };
    use crate::enterprise::entities::partner::tests::{address, fields, fields_with_document};

    fn empty(id: Uuid) -> UpdatePartnerRequest {
        UpdatePartnerRequest {
            id,
            name: None,
            phone: None,
            document: None,
            types: None,
            state_registration: None,
            address: None,
        }
    }

    fn editor(company_id: Uuid) -> Actor {
        restricted(company_id, Uuid::now_v7(), &["partner:update"])
    }

    fn seeded() -> (Arc<FakeParty>, Partner) {
        let fake = FakeParty::new();
        let partner = Partner::new(
            Uuid::now_v7(),
            PartnerFields {
                address: Some(address()),
                state_registration: Some("123".into()),
                ..fields()
            },
        )
        .unwrap();
        fake.add_partner(partner.clone());
        (fake, partner)
    }

    #[tokio::test]
    async fn changes_only_the_fields_sent() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let updated = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    name: Some("João Pereira".into()),
                    types: Some(vec![PartnerType::Producer, PartnerType::Customer]),
                    ..empty(partner.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "João Pereira");
        assert_eq!(updated.normalized_name(), "joao pereira");
        assert_eq!(updated.types().len(), 2);
        assert_eq!(updated.document(), partner.document());
        assert_eq!(updated.address(), partner.address());
        assert_eq!(fake.partner(partner.id()).unwrap(), updated);
        assert_eq!(fake.actions()[0].action, "party.partner.update");
    }

    #[tokio::test]
    async fn clears_the_address_and_state_registration() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let updated = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    address: Some(None),
                    state_registration: Some(None),
                    ..empty(partner.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert!(updated.address().is_none());
        assert!(updated.state_registration().is_none());
    }

    #[tokio::test]
    async fn rejects_a_document_of_another_partner() {
        let (fake, partner) = seeded();
        fake.add_partner(
            Partner::new(partner.company_id(), fields_with_document("11222333000181")).unwrap(),
        );
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    document: Some("11222333000181".into()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert_eq!(rule_code(&result), Some("document_in_use"));
    }

    #[tokio::test]
    async fn rejects_removing_every_type() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    types: Some(Vec::new()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Domain(_))));
    }

    #[tokio::test]
    async fn requires_partner_update() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), &["partner:read"]),
                UpdatePartnerRequest {
                    name: Some("Outro".into()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &editor(Uuid::now_v7()),
                UpdatePartnerRequest {
                    name: Some("Outro".into()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert!(is_not_found(&result));
        assert_eq!(fake.partner(partner.id()).unwrap(), partner);
    }

    #[tokio::test]
    async fn records_before_after_and_personal_fields() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    name: Some("Maria".into()),
                    ..empty(partner.id())
                },
            )
            .await
            .unwrap();

        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.partner.update");
        assert_eq!(action.subject_ids, vec![partner.id()]);
        assert_eq!(action.personal_fields, vec!["/name", "/phone", "/document"]);
        assert_eq!(action.before.as_ref().unwrap()["name"], "João da Silva");
        assert_eq!(action.after.as_ref().unwrap()["name"], "Maria");
    }

    #[tokio::test]
    async fn keeping_its_own_document_is_not_a_conflict() {
        let (fake, partner) = seeded();
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    name: Some("Maria".into()),
                    document: Some("529.982.247-25".into()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn a_removed_partner_is_not_found() {
        let (fake, partner) = seeded();
        let mut removed = partner.clone();
        removed.remove(chrono::Utc::now());
        fake.state().partners = vec![removed];
        let usecase = UpdatePartnerUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &editor(partner.company_id()),
                UpdatePartnerRequest {
                    name: Some("Maria".into()),
                    ..empty(partner.id())
                },
            )
            .await;

        assert!(is_not_found(&result));
    }
}
