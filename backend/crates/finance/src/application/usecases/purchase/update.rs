use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ContractInput, SpotPriceInput, label_ids, purchase_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{price_purchase, purchase_title};
use crate::application::usecases::{
    Labels, Ports, Repositories, load_labels, product_name, system_category,
};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct UpdatePurchaseRequest {
    pub id: Uuid,
    pub spot_price: Option<SpotPriceInput>,
    pub contract: Option<ContractInput>,
}

pub struct UpdatePurchaseResponse {
    pub data: Purchase,
    pub labels: Labels,
}

pub struct UpdatePurchaseUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdatePurchaseUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdatePurchaseRequest,
    ) -> Result<UpdatePurchaseResponse, UseCaseError> {
        actor.require("purchase:update")?;

        let stored = self
            .repositories
            .purchases
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("purchase"))?;
        stored.check_pending()?;
        let mut purchase = stored.clone();
        let name = product_name(&self.ports, actor.company_id(), purchase.product_id()).await?;
        let contract = price_purchase(
            &self.repositories,
            &mut purchase,
            name.as_deref(),
            request.spot_price.map(|spot| spot.request()),
            request.contract.map(|contract| contract.request()),
        )
        .await?;

        if purchase != stored {
            let category =
                system_category(&self.repositories, actor, SystemCategory::GrainPurchase).await?;
            let title = purchase_title(
                &purchase,
                contract.as_ref(),
                name.as_deref(),
                category.id(),
                None,
            )?;
            let action =
                ActionPerformed::new(actor, "finance.purchase.update", "purchase", purchase.id())
                    .before(purchase_json(&stored))
                    .after(json!({
                        "purchase": purchase_json(&purchase),
                        "title_id": title.as_ref().map(|title| title.id()),
                    }))
                    .subject_ids([purchase.producer_id()]);
            let mut changes = Changes::audited(action);
            changes.purchases.push(Stored::Changed(purchase.clone()));
            if let Some(title) = title {
                changes.titles.push(Stored::New(title));
            }
            if let Some(contract) = contract {
                changes.touched_contracts.push(contract);
            }
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&purchase)),
        )
        .await?;
        Ok(UpdatePurchaseResponse {
            data: purchase,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::entities::purchase::PurchaseDraft;
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn pending(kit: &Kit, harvest_id: Option<Uuid>) -> Purchase {
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(100),
            purchased_on: date("2026-03-10"),
            harvest_id,
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        purchase
    }

    #[tokio::test]
    async fn allocating_a_pending_purchase_to_a_contract_prices_it_and_generates_the_payable() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );

        let priced = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["purchase:update"]),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(priced.status(), CommercialStatus::Priced);
        assert_eq!(priced.value(), Some(600_000));
        let title = &kit.store.titles()[0];
        assert_eq!(title.installments()[0].due_on(), date("2026-04-09"));
        assert_eq!(
            kit.store.action_names().last().map(String::as_str),
            Some("finance.purchase.update")
        );
    }

    #[tokio::test]
    async fn a_purchase_of_another_harvest_is_not_allocated_to_the_contract() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.old_harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id: purchase.id(),
                        spot_price: None,
                        contract: Some(ContractInput {
                            contract_id: contract.id(),
                            board_price_id: None,
                        }),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_harvest_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_closed_contract_or_a_contract_of_another_producer_takes_no_purchase() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let mut closed = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        closed.close();
        kit.store.seed(|state| state.contracts[0] = closed.clone());
        let sale_contract = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let allocate = |contract_id| UpdatePurchaseRequest {
            id: purchase.id(),
            spot_price: None,
            contract: Some(ContractInput {
                contract_id,
                board_price_id: None,
            }),
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), allocate(closed.id())).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_closed",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), allocate(sale_contract.id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_pending_purchase_changes_and_updating_needs_permission() {
        let kit = Kit::new();
        let purchase = pending(&kit, None);
        let mut priced = purchase.clone();
        priced
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        kit.store.seed(|state| state.purchases[0] = priced.clone());
        let usecase = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let request = || UpdatePurchaseRequest {
            id: purchase.id(),
            spot_price: Some(SpotPriceInput {
                board_price_id: None,
                premium: None,
            }),
            contract: None,
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), request()).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "purchase_not_pending",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["purchase:read"]), request())
                .await,
            Err(UseCaseError::Forbidden("purchase:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let purchase = pending(&kit, Some(kit.harvest.id));
        let contract = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }
}
