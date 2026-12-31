use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, partner_json};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner::Partner;

pub struct RemovePartnerRequest {
    pub id: Uuid,
}

pub struct RemovePartnerResponse {
    pub data: Partner,
}

pub struct RemovePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl RemovePartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemovePartnerRequest,
    ) -> Result<RemovePartnerResponse, UseCaseError> {
        actor.require("partner:delete")?;

        let mut partner = self
            .partner_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        let before = partner_json(&partner);
        partner.remove();

        let action = ActionPerformed::new(actor, "party.partner.remove", "partner", partner.id())
            .before(before)
            .after(partner_json(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        self.partner_repository
            .save(&partner, partner.document(), &action)
            .await?;

        Ok(RemovePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::value_objects::Address;

    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{company_owned_by, partner, restricted_in};
    use crate::application::usecases::partner::address_fields;
    use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

    #[tokio::test]
    async fn removes_the_partner_and_audits() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        let removed = RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert_eq!(repository.stored(existing.id()), Some(removed));
        assert_eq!(repository.actions()[0].action, "party.partner.remove");
    }

    #[tokio::test]
    async fn requires_partner_delete() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:update"]);

        assert!(matches!(
            RemovePartnerUseCase::new(repository)
                .handle(&actor, RemovePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::Forbidden("partner:delete"))
        ));
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let stranger = partner(Uuid::now_v7(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![stranger.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        assert!(matches!(
            RemovePartnerUseCase::new(repository)
                .handle(&actor, RemovePartnerRequest { id: stranger.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_removed_partner_cannot_be_removed_again() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);
        let usecase = RemovePartnerUseCase::new(repository.clone());
        usecase
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(&actor, RemovePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn audits_before_and_after_and_publishes_no_event() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [existing.id()]);
        assert_eq!(action.company_id, Some(company.id()));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn audits_the_state_registration_and_the_address_of_both_states_as_personal() {
        let company = company_owned_by(Uuid::now_v7());
        let mut fields = address_fields();
        fields.complement = Some("Sala 2".to_string());
        let mut existing = partner(company.id(), "João", "52998224725");
        existing.change_address(Some(Address::new(fields).unwrap()));
        existing
            .change_state_registration(Some(StateRegistration::new("110.042.490.114").unwrap()));
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [existing.id()]);
        for json in [action.before.as_ref(), action.after.as_ref()].map(Option::unwrap) {
            assert_eq!(json["state_registration"], "110042490114");
            assert_eq!(json["address"]["street"], "Rua das Flores");
            assert_eq!(json["address"]["number"], "100");
            assert_eq!(json["address"]["complement"], "Sala 2");
            assert_eq!(json["address"]["district"], "Centro");
            assert_eq!(json["address"]["zip"], "17010000");
            for pointer in &action.personal_fields {
                assert!(
                    json.pointer(pointer)
                        .is_some_and(|value| value.is_string() || value.is_array()),
                    "{pointer}"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_partner_without_state_registration_and_address_keeps_the_same_personal_fields() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        RemovePartnerUseCase::new(repository.clone())
            .handle(&actor, RemovePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert!(action.before.as_ref().unwrap()["address"].is_null());
        assert!(action.after.as_ref().unwrap()["state_registration"].is_null());
    }
}
