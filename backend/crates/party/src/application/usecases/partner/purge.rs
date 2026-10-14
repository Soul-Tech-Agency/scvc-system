use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, PartnerPurged};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, partner_json};
use crate::application::repositories::traits::partner_repository::PartnerRepository;
use crate::enterprise::entities::partner::Partner;

pub struct PurgePartnerRequest {
    pub id: Uuid,
}

pub struct PurgePartnerResponse {
    pub data: Partner,
}

pub struct PurgePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
}

impl PurgePartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>) -> Self {
        Self { partner_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgePartnerRequest,
    ) -> Result<PurgePartnerResponse, UseCaseError> {
        actor.require_owner()?;

        let partner = self
            .partner_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;

        let action = ActionPerformed::new(actor, "party.partner.purge", "partner", partner.id())
            .before(partner_json(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        let event = EventEnvelope::new(
            actor,
            &PartnerPurged {
                partner_id: partner.id(),
                company_id: partner.company_id(),
            },
        );
        self.partner_repository
            .purge(&partner, &action, &[event])
            .await?;

        Ok(PurgePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, owner_of, partner, restricted_in,
    };

    #[tokio::test]
    async fn the_owner_purges_a_partner_and_publishes_partner_purged() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));

        let purged = PurgePartnerUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: existing.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged, existing);
        assert!(repository.stored(existing.id()).is_none());
        assert_eq!(
            decode::<PartnerPurged>(&repository.events()[0]),
            PartnerPurged {
                partner_id: existing.id(),
                company_id: company.id(),
            }
        );
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.partner.purge");
        assert_eq!(action.after, None);
        assert_eq!(action.subject_ids, [existing.id()]);
    }

    #[tokio::test]
    async fn the_owner_purges_a_removed_partner() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));

        assert!(
            PurgePartnerUseCase::new(repository)
                .handle(
                    &owner_of(&company, owner_id),
                    PurgePartnerRequest { id: removed.id() },
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn only_the_owner_can_purge() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:delete"]);

        assert!(matches!(
            PurgePartnerUseCase::new(repository.clone())
                .handle(&actor, PurgePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(repository.stored(existing.id()).is_some());
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let stranger = partner(Uuid::now_v7(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![stranger.clone()]));

        assert!(matches!(
            PurgePartnerUseCase::new(repository)
                .handle(
                    &owner_of(&company, owner_id),
                    PurgePartnerRequest { id: stranger.id() },
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn a_purged_partner_cannot_be_purged_again() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let usecase = PurgePartnerUseCase::new(repository.clone());
        let actor = owner_of(&company, owner_id);
        usecase
            .handle(&actor, PurgePartnerRequest { id: existing.id() })
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(&actor, PurgePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn the_audit_record_keeps_the_partner_as_before_for_the_anonymization() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));

        PurgePartnerUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: existing.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["name"], "João");
        assert_eq!(action.personal_fields, ["/name", "/phone", "/document"]);
        assert_eq!(action.company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn a_removed_partner_is_purged_and_returned_with_its_removal_date() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));

        let purged = PurgePartnerUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: removed.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(purged.deleted_at().is_some());
        assert!(repository.stored(removed.id()).is_none());
    }
}
