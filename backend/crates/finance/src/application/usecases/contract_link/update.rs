use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{ContractLinkView, check_room, label_ids, link_json, link_views, partner_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct UpdateContractLinkRequest {
    pub id: Uuid,
    pub quantity: Option<i64>,
}

pub struct UpdateContractLinkResponse {
    pub data: ContractLinkView,
    pub labels: Labels,
}

pub struct UpdateContractLinkUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateContractLinkUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateContractLinkRequest,
    ) -> Result<UpdateContractLinkResponse, UseCaseError> {
        actor.require("contract_link:update")?;

        let stored = self
            .repositories
            .links
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract_link"))?;
        let mut link = stored.clone();
        if let Some(quantity) = request.quantity {
            link.set_quantity(quantity)?;
        }
        if link != stored {
            let ids = [link.sale_contract_id(), link.purchase_contract_id()];
            let contracts = self
                .repositories
                .contracts
                .find_many(actor.company_id(), &ids)
                .await?;
            let (Some(sale), Some(purchase)) = (
                contracts.iter().find(|contract| contract.id() == ids[0]),
                contracts.iter().find(|contract| contract.id() == ids[1]),
            ) else {
                return Err(UseCaseError::NotFound("contract"));
            };
            let added = link.quantity() - stored.quantity();
            if added > 0 {
                check_room(
                    &self.repositories,
                    actor.company_id(),
                    [sale, purchase],
                    added,
                )
                .await?;
            }
            let action = ActionPerformed::new(
                actor,
                "finance.contract_link.update",
                "contract_link",
                link.id(),
            )
            .before(link_json(&stored))
            .after(link_json(&link))
            .subject_ids(partner_ids([sale, purchase]));
            let mut changes = Changes::audited(action);
            changes.links.push(Stored::Changed(link.clone()));
            changes.touched_contracts.push(sale.clone());
            changes.touched_contracts.push(purchase.clone());
            self.repositories.unit_of_work.commit(changes).await?;
        }

        let views = link_views(&self.repositories, actor.company_id(), vec![link]).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(&views),
        )
        .await?;
        let data = views
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("contract_link"))?;
        Ok(UpdateContractLinkResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn linked(kit: &Kit) -> ContractLink {
        let sale = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(400)).unwrap();
        kit.store.seed(|state| state.links.push(link.clone()));
        link
    }

    #[tokio::test]
    async fn changes_the_quantity_within_both_contracts() {
        let kit = Kit::new();
        let link = linked(&kit);
        let usecase = UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let view = usecase
            .handle(
                &kit.member(&["contract_link:update"]),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(sacks(500)),
                },
            )
            .await
            .unwrap()
            .data;
        assert_eq!(view.purchase.figures.uncovered, Some(0));
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractLinkRequest {
                        id: link.id(),
                        quantity: Some(sacks(501)),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "link_exceeds_contract",
                ..
            }))
        ));
        assert!(kit.store.state().titles.is_empty());
    }

    #[tokio::test]
    async fn changing_a_link_writes_nothing_but_the_link_and_its_audit() {
        let kit = Kit::new();
        let link = linked(&kit);
        let before_titles = kit.store.titles();
        let before_contracts: Vec<_> = kit
            .store
            .state()
            .contracts
            .iter()
            .map(|contract| (contract.id(), contract.quantity(), contract.pricing()))
            .collect();

        UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(sacks(100)),
                },
            )
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.links[0].quantity(), sacks(100));
        assert_eq!(state.titles, before_titles);
        assert!(state.purchases.is_empty() && state.sales.is_empty());
        assert!(state.fixations.is_empty() && state.events.is_empty());
        assert_eq!(
            state
                .contracts
                .iter()
                .map(|contract| (contract.id(), contract.quantity(), contract.pricing()))
                .collect::<Vec<_>>(),
            before_contracts
        );
        assert_eq!(
            state
                .actions
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            ["finance.contract_link.update"]
        );
        let audit = &state.actions[0];
        assert_eq!(audit.before.as_ref().unwrap()["quantity"], sacks(400));
        assert_eq!(audit.after.as_ref().unwrap()["quantity"], sacks(100));
    }

    #[tokio::test]
    async fn an_update_audits_the_partners_of_both_contracts() {
        let kit = Kit::new();
        let link = linked(&kit);

        UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(sacks(100)),
                },
            )
            .await
            .unwrap();

        let mut partners = vec![kit.buyer, kit.producer];
        partners.sort();
        assert_eq!(kit.store.actions()[0].subject_ids, partners);
    }

    #[tokio::test]
    async fn an_update_that_changes_nothing_writes_nothing_and_a_smaller_one_always_fits() {
        let kit = Kit::new();
        let link = linked(&kit);
        let usecase = UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());

        usecase
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(sacks(400)),
                },
            )
            .await
            .unwrap();
        usecase
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(kit.store.commits(), 0);
        for quantity in [0, -1] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateContractLinkRequest {
                            id: link.id(),
                            quantity: Some(quantity),
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "quantity",
                    ..
                }))
            ));
        }
        usecase
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(1),
                },
            )
            .await
            .unwrap();
        assert_eq!(kit.store.state().links[0].quantity(), 1);
    }

    #[tokio::test]
    async fn a_link_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let link = linked(&other);

        let result = UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateContractLinkRequest {
                    id: link.id(),
                    quantity: Some(1),
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::NotFound("contract_link"))
        ));
    }

    #[tokio::test]
    async fn requires_contract_link_update() {
        let kit = Kit::new();

        assert!(matches!(
            UpdateContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract_link:read"]),
                    UpdateContractLinkRequest {
                        id: Uuid::now_v7(),
                        quantity: None
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("contract_link:update"))
        ));
    }
}
