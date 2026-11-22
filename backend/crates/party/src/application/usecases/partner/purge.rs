use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, PartnerPurged};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::ports::stock_directory::StockDirectory;
use crate::application::repositories::PartnerRepository;
use crate::enterprise::entities::Partner;

pub(crate) struct PurgePartnerRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgePartnerResponse {
    pub(crate) data: Partner,
}

pub(crate) struct PurgePartnerUseCase {
    partner_repository: Arc<dyn PartnerRepository>,
    stock_directory: Arc<dyn StockDirectory>,
}

impl PurgePartnerUseCase {
    pub(crate) fn new(
        partner_repository: Arc<dyn PartnerRepository>,
        stock_directory: Arc<dyn StockDirectory>,
    ) -> Self {
        Self {
            partner_repository,
            stock_directory,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: PurgePartnerRequest,
    ) -> Result<PurgePartnerResponse, UseCaseError> {
        actor.require_owner()?;

        let partner = self
            .partner_repository
            .find_including_removed(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("partner"))?;
        if self
            .stock_directory
            .owner_has_stock(actor.company_id(), partner.id())
            .await?
        {
            return Err(DomainError::rule(
                "partner_has_stock",
                "O parceiro ainda tem saldo em estoque, positivo ou negativo.",
            )
            .into());
        }

        let action = ActionPerformed::new(actor, "party.partner.purge", "partner", partner.id())
            .before(snapshot(&partner))
            .personal_fields(PERSONAL_FIELDS)
            .subject_ids([partner.id()]);
        let event = EventEnvelope::new(
            actor,
            &PartnerPurged {
                partner_id: partner.id(),
                company_id: actor.company_id(),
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
    use chrono::Utc;

    use super::*;
    use crate::application::ports::fakes::FakeStockDirectory;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::partner::tests::fields;

    #[tokio::test]
    async fn an_owner_purges_a_partner() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = PurgePartnerUseCase::new(fake.clone(), FakeStockDirectory::new());

        let purged = usecase
            .handle(
                &owner(partner.company_id(), Uuid::now_v7()),
                PurgePartnerRequest { id: partner.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged, partner);
        assert!(fake.partner(partner.id()).is_none());
        let event = fake.events()[0].decode::<PartnerPurged>().unwrap();
        assert_eq!(event.partner_id, partner.id());
        assert_eq!(event.company_id, partner.company_id());
        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.partner.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn purges_a_removed_partner() {
        let fake = FakeParty::new();
        let mut partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        partner.remove(Utc::now());
        fake.add_partner(partner.clone());
        let usecase = PurgePartnerUseCase::new(fake.clone(), FakeStockDirectory::new());

        let result = usecase
            .handle(
                &owner(partner.company_id(), Uuid::now_v7()),
                PurgePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(result.is_ok());
        assert!(fake.partner(partner.id()).is_none());
    }

    #[tokio::test]
    async fn only_an_owner_can_purge() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = PurgePartnerUseCase::new(fake.clone(), FakeStockDirectory::new());

        let result = usecase
            .handle(
                &restricted(partner.company_id(), Uuid::now_v7(), crate::PERMISSIONS),
                PurgePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(fake.partner(partner.id()).is_some());
    }

    #[tokio::test]
    async fn a_partner_of_another_company_is_not_found() {
        let fake = FakeParty::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        let usecase = PurgePartnerUseCase::new(fake.clone(), FakeStockDirectory::new());

        let result = usecase
            .handle(
                &owner(Uuid::now_v7(), Uuid::now_v7()),
                PurgePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn a_partner_who_owns_stock_is_not_purged() {
        let fake = FakeParty::new();
        let stock = FakeStockDirectory::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        stock.hold(partner.company_id(), partner.id());
        let usecase = PurgePartnerUseCase::new(fake.clone(), stock);

        let result = usecase
            .handle(
                &owner(partner.company_id(), Uuid::now_v7()),
                PurgePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "partner_has_stock",
                message,
            })) if message == "O parceiro ainda tem saldo em estoque, positivo ou negativo."
        ));
        assert!(fake.partner(partner.id()).is_some());
        assert!(fake.events().is_empty());
        assert!(fake.actions().is_empty());
    }

    #[tokio::test]
    async fn stock_in_another_company_does_not_block_the_purge() {
        let fake = FakeParty::new();
        let stock = FakeStockDirectory::new();
        let partner = Partner::new(Uuid::now_v7(), fields()).unwrap();
        fake.add_partner(partner.clone());
        stock.hold(Uuid::now_v7(), partner.id());
        let usecase = PurgePartnerUseCase::new(fake.clone(), stock);

        let result = usecase
            .handle(
                &owner(partner.company_id(), Uuid::now_v7()),
                PurgePartnerRequest { id: partner.id() },
            )
            .await;

        assert!(result.is_ok());
        assert!(fake.partner(partner.id()).is_none());
    }
}
