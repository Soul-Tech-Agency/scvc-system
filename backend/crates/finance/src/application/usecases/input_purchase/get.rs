use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{INPUT_RECEIPT_ACTIVE, with_deliveries};
use crate::application::ports::fiscal_note_reader::FiscalNoteReader;
use crate::application::usecases::purchase::from_note::note_of;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};
use crate::enterprise::entities::input_delivery::Deliveries;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::purchase::PurchaseNote;

pub struct GetInputPurchaseRequest {
    pub id: Uuid,
}

pub struct GetInputPurchaseResponse {
    pub data: InputPurchase,
    pub labels: Labels,
    pub barter_contract_id: Option<Uuid>,
    pub deliveries: Deliveries,
    pub fiscal_note: Option<PurchaseNote>,
}

pub struct GetInputPurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
    receipts: bool,
    notes: Option<Arc<dyn FiscalNoteReader>>,
}

impl GetInputPurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            receipts: INPUT_RECEIPT_ACTIVE,
            notes: None,
        }
    }

    /// Tells the received note the purchase was opened from.
    pub fn reading_notes(self, notes: Arc<dyn FiscalNoteReader>) -> Self {
        Self {
            notes: Some(notes),
            ..self
        }
    }

    /// Whether who only receives the goods reads the purchases too.
    pub fn with_receipts(self, receipts: bool) -> Self {
        Self { receipts, ..self }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetInputPurchaseRequest,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        if !(self.receipts && actor.has("input_receipt:create")) {
            actor.require("input_purchase:read")?;
        }
        self.read(actor, request.id).await
    }

    /// The purchase as `actor`, already allowed to change it, sees it after the change.
    pub(super) async fn read(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<GetInputPurchaseResponse, UseCaseError> {
        let mut purchase = self
            .repositories
            .input_purchases
            .find(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        let (mut deliveries, ids) = with_deliveries(
            &self.repositories,
            actor,
            std::slice::from_mut(&mut purchase),
        )
        .await?;
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;

        let barter_contract_id = self
            .repositories
            .input_purchases
            .barter_contracts(actor.company_id(), &[purchase.id()])
            .await?
            .remove(&purchase.id());
        let fiscal_note = match &self.notes {
            Some(notes) => note_of(notes.as_ref(), actor, purchase.fiscal_note()).await?,
            None => None,
        };
        Ok(GetInputPurchaseResponse {
            fiscal_note,
            barter_contract_id,
            deliveries: deliveries.remove(&purchase.id()).unwrap_or_default(),
            data: purchase,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};

    #[tokio::test]
    async fn gets_an_input_purchase_of_the_company() {
        let kit = Kit::new();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 100).unwrap()],
        })
        .unwrap();
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        let usecase = GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let response = usecase
            .handle(
                &kit.member(&["input_purchase:read"]),
                GetInputPurchaseRequest { id: purchase.id() },
            )
            .await
            .unwrap();
        assert_eq!(response.labels.partner(kit.supplier), Some("Posto Estrada"));
        assert_eq!(
            response
                .labels
                .product(kit.diesel.id)
                .map(|product| product.unit.as_str()),
            Some("liter")
        );

        let other = Kit::new();
        for stranger in [other.owner(), other.member(&["input_receipt:create"])] {
            assert!(matches!(
                GetInputPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .with_receipts(true)
                    .handle(&stranger, GetInputPurchaseRequest { id: purchase.id() })
                    .await,
                Err(UseCaseError::NotFound("input_purchase"))
            ));
        }
        let receiver = kit.member(&["input_receipt:create"]);
        for refused in [&kit.member(&[]), &receiver] {
            assert!(matches!(
                usecase
                    .handle(refused, GetInputPurchaseRequest { id: purchase.id() })
                    .await,
                Err(UseCaseError::Forbidden("input_purchase:read"))
            ));
        }
        assert!(
            usecase
                .with_receipts(true)
                .handle(&receiver, GetInputPurchaseRequest { id: purchase.id() })
                .await
                .is_ok()
        );
    }
}
