use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::from_note::note_of;
use super::label_ids;
use super::late_note::{LateNote, late_note};
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::purchase::{Purchase, PurchaseNote};

pub struct GetPurchaseRequest {
    pub id: Uuid,
    /// Whether the company is a farm, which withholds nothing.
    pub farm: bool,
}

pub struct GetPurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
    pub fiscal_note: Option<PurchaseNote>,
    pub late_note: Option<LateNote>,
}

pub struct GetPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
    notes: Option<Arc<dyn FiscalNoteReader>>,
}

impl GetPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            notes: None,
        }
    }

    /// Tells the note the purchase was opened from.
    pub fn reading_notes(mut self, notes: Arc<dyn FiscalNoteReader>) -> Self {
        self.notes = Some(notes);
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPurchaseRequest,
    ) -> Result<GetPurchaseResponse, UseCaseError> {
        actor.require("purchase:read")?;

        let purchase = self
            .repositories
            .purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&purchase)),
        )
        .await?;
        let late_note = if request.farm {
            None
        } else {
            late_note(
                &self.repositories,
                &purchase,
                labels.title_of(purchase.id()),
            )
            .await?
        };

        let fiscal_note = match &self.notes {
            Some(notes) => note_of(notes.as_ref(), actor, purchase.fiscal_note()).await?,
            None => None,
        };

        Ok(GetPurchaseResponse {
            data: purchase,
            labels,
            fiscal_note,
            late_note,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;

    #[tokio::test]
    async fn gets_a_purchase_of_the_company_with_its_names() {
        let kit = Kit::new();
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let usecase = GetPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["purchase:read"]),
                GetPurchaseRequest {
                    id: purchase.id(),
                    farm: false,
                },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.partner(kit.producer), Some("João da Silva"));
        assert_eq!(
            response.labels.harvest(kit.harvest.id),
            Some("Soja 2025/26")
        );

        let other = Kit::new();
        assert!(matches!(
            GetPurchaseUseCase::new(other.repositories.clone(), other.ports.clone())
                .handle(
                    &other.owner(),
                    GetPurchaseRequest {
                        id: purchase.id(),
                        farm: false,
                    }
                )
                .await,
            Err(UseCaseError::NotFound("purchase"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&[]),
                    GetPurchaseRequest {
                        id: purchase.id(),
                        farm: false,
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("purchase:read"))
        ));
    }

    #[tokio::test]
    async fn the_commission_of_a_purchase_shows_only_to_a_caller_with_commission_read() {
        use crate::enterprise::entities::commission::{Commission, Delivery};
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(500),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        let contract = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
        let commission = Commission::on_delivery(
            &brokerage,
            &Delivery {
                origin: CommissionOrigin::Purchase(purchase.id()),
                date: purchase.purchased_on(),
                quantity: purchase.quantity(),
                gross: None,
                alternate: None,
                withheld: 0,
                load: None,
            },
        )
        .unwrap()
        .unwrap();
        kit.store.seed(|state| {
            state.purchases.push(purchase.clone());
            state.commissions.push(commission.clone());
        });
        let usecase = GetPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let id = purchase.id();
        let read = |actor: Actor| {
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&actor, GetPurchaseRequest { id, farm: false })
                    .await
                    .unwrap()
                    .labels
                    .commission_of(id)
                    .map(|found| found.id())
            }
        };

        assert_eq!(read(kit.member(&["purchase:read"])).await, None);
        assert_eq!(
            read(kit.member(&["purchase:read", "commission:read"])).await,
            Some(commission.id())
        );
        assert_eq!(read(kit.owner()).await, Some(commission.id()));
    }
}
