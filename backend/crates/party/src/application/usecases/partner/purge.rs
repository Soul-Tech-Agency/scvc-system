use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, PartnerPurged};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, partner_json};
use crate::application::ports::partner_purge_guard::PartnerPurgeGuard;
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
    guard: PartnerPurgeGuard,
}

impl PurgePartnerUseCase {
    pub fn new(partner_repository: Arc<dyn PartnerRepository>, guard: PartnerPurgeGuard) -> Self {
        Self {
            partner_repository,
            guard,
        }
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
        self.guard.check(partner.company_id(), partner.id()).await?;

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
            .purge(&partner, &action, &[event], &self.guard)
            .await?;

        Ok(PurgePartnerResponse { data: partner })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::value_objects::Address;

    use super::*;
    use crate::application::ports::fakes::open_items::FakeOpenItems;
    use crate::application::repositories::fakes::partner_repository::FakePartnerRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, nothing_open, owner_of, partner, restricted_in,
    };
    use crate::application::usecases::partner::address_fields;
    use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

    #[tokio::test]
    async fn the_owner_purges_a_partner_and_publishes_partner_purged() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));

        let purged = PurgePartnerUseCase::new(repository.clone(), nothing_open())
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
            PurgePartnerUseCase::new(repository, nothing_open())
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
            PurgePartnerUseCase::new(repository.clone(), nothing_open())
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
            PurgePartnerUseCase::new(repository, nothing_open())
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
        let usecase = PurgePartnerUseCase::new(repository.clone(), nothing_open());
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
        let mut existing = partner(company.id(), "João", "52998224725");
        existing.change_address(Some(Address::new(address_fields()).unwrap()));
        existing.change_state_registration(Some(StateRegistration::new("ISENTO").unwrap()));
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));

        PurgePartnerUseCase::new(repository.clone(), nothing_open())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: existing.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        let before = action.before.as_ref().unwrap();
        assert_eq!(before["name"], "João");
        assert_eq!(before["state_registration"], "ISENTO");
        assert_eq!(before["address"]["street"], "Rua das Flores");
        assert_eq!(before["address"]["zip"], "17010000");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.company_id, Some(company.id()));
    }

    #[tokio::test]
    async fn purging_a_removed_partner_audits_its_address_and_state_registration_as_personal() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let mut fields = address_fields();
        fields.complement = Some("Sala 2".to_string());
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.change_address(Some(Address::new(fields).unwrap()));
        removed.change_state_registration(Some(StateRegistration::new("110.042.490.114").unwrap()));
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));

        PurgePartnerUseCase::new(repository.clone(), nothing_open())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: removed.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        let before = action.before.as_ref().unwrap();
        assert!(!before["deleted_at"].is_null());
        assert_eq!(before["state_registration"], "110042490114");
        assert_eq!(before["address"]["number"], "100");
        assert_eq!(before["address"]["complement"], "Sala 2");
        assert_eq!(before["address"]["district"], "Centro");
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [removed.id()]);
        for pointer in &action.personal_fields {
            assert!(
                before
                    .pointer(pointer)
                    .is_some_and(|value| value.is_string() || value.is_array()),
                "{pointer}"
            );
        }
    }

    #[tokio::test]
    async fn a_partner_without_state_registration_and_address_is_purged_with_the_same_fields() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));

        PurgePartnerUseCase::new(repository.clone(), nothing_open())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: existing.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.personal_fields, PERSONAL_FIELDS);
        assert_eq!(action.subject_ids, [existing.id()]);
        assert!(action.before.as_ref().unwrap()["address"].is_null());
        assert!(action.before.as_ref().unwrap()["state_registration"].is_null());
    }

    #[tokio::test]
    async fn a_removed_partner_is_purged_and_returned_with_its_removal_date() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));

        let purged = PurgePartnerUseCase::new(repository.clone(), nothing_open())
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

    fn refusal(result: Result<PurgePartnerResponse, UseCaseError>) -> (&'static str, String) {
        match result.map(|response| response.data) {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn a_partner_with_open_items_is_kept_and_the_refusal_names_every_block() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        for (balance, title, contract, named) in [
            (true, false, false, "saldo de grãos"),
            (false, true, false, "conta em aberto"),
            (false, false, true, "contrato em aberto"),
            (true, true, false, "saldo de grãos e conta em aberto"),
            (
                true,
                true,
                true,
                "saldo de grãos, conta em aberto e contrato em aberto",
            ),
        ] {
            let existing = partner(company.id(), "João", "52998224725");
            let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
            let items = Arc::new(FakeOpenItems {
                balance,
                title,
                contract,
                ..FakeOpenItems::default()
            });

            let refused = PurgePartnerUseCase::new(repository.clone(), items.guard())
                .handle(
                    &owner_of(&company, owner_id),
                    PurgePartnerRequest { id: existing.id() },
                )
                .await;

            assert_eq!(
                refusal(refused),
                (
                    "partner_has_open_items",
                    format!(
                        "Não é possível excluir este parceiro de vez: ele ainda tem {named}. Resolva antes de excluir."
                    )
                )
            );
            assert!(repository.stored(existing.id()).is_some());
            assert!(repository.events().is_empty());
            assert!(repository.actions().is_empty());
        }
    }

    #[tokio::test]
    async fn an_item_opened_after_the_first_check_still_stops_the_purge() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let mut removed = partner(company.id(), "João", "52998224725");
        removed.remove();
        let repository = Arc::new(FakePartnerRepository::with(vec![removed.clone()]));
        let items = Arc::new(FakeOpenItems {
            title: true,
            clean_checks: 1,
            ..FakeOpenItems::default()
        });

        let refused = PurgePartnerUseCase::new(repository.clone(), items.guard())
            .handle(
                &owner_of(&company, owner_id),
                PurgePartnerRequest { id: removed.id() },
            )
            .await;

        assert_eq!(refusal(refused).0, "partner_has_open_items");
        assert_eq!(items.asked(), [(company.id(), removed.id()); 2]);
        assert!(repository.stored(removed.id()).is_some());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn an_integration_key_never_purges_nor_learns_what_is_open() {
        let company = company_owned_by(Uuid::now_v7());
        let existing = partner(company.id(), "João", "52998224725");
        let repository = Arc::new(FakePartnerRepository::with(vec![existing.clone()]));
        let items = Arc::new(FakeOpenItems {
            balance: true,
            ..FakeOpenItems::default()
        });
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            BTreeSet::from(["partner:delete".to_string()]),
        );

        assert!(matches!(
            PurgePartnerUseCase::new(repository.clone(), items.guard())
                .handle(&key, PurgePartnerRequest { id: existing.id() })
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(items.asked().is_empty());
        assert!(repository.stored(existing.id()).is_some());
    }
}
