use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    ContractLinkView, check_linkable, check_room, label_ids, link_json, link_views, partner_ids,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Labels, Ports, Repositories, conflict, load_labels};
use crate::enterprise::entities::contract_link::ContractLink;

pub struct RegisterContractLinkRequest {
    pub sale_contract_id: Uuid,
    pub purchase_contract_id: Uuid,
    pub quantity: i64,
}

pub struct RegisterContractLinkResponse {
    pub data: ContractLinkView,
    pub labels: Labels,
}

pub struct RegisterContractLinkUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterContractLinkUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterContractLinkRequest,
    ) -> Result<RegisterContractLinkResponse, UseCaseError> {
        actor.require("contract_link:create")?;

        let link = ContractLink::new(
            actor.company_id(),
            request.sale_contract_id,
            request.purchase_contract_id,
            request.quantity,
        )?;
        let find = |id| self.repositories.contracts.find(actor.company_id(), id);
        let sale = find(request.sale_contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        let purchase = find(request.purchase_contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        check_linkable(&sale, &purchase)?;
        if self
            .repositories
            .links
            .of_contracts(actor.company_id(), &[sale.id()])
            .await?
            .iter()
            .any(|existing| existing.purchase_contract_id() == purchase.id())
        {
            return Err(conflict(
                "contract_link_exists",
                "Esses contratos já estão ligados. Altere a quantidade da ligação.",
            ));
        }
        check_room(
            &self.repositories,
            actor.company_id(),
            [&sale, &purchase],
            link.quantity(),
        )
        .await?;

        let action = ActionPerformed::new(
            actor,
            "finance.contract_link.register",
            "contract_link",
            link.id(),
        )
        .after(link_json(&link))
        .subject_ids(partner_ids([&sale, &purchase]));
        let mut changes = Changes::audited(action);
        changes.links.push(Stored::New(link.clone()));
        changes.touched_contracts.push(sale);
        changes.touched_contracts.push(purchase);
        self.repositories.unit_of_work.commit(changes).await?;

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
        Ok(RegisterContractLinkResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, sacks};
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn contracts(kit: &Kit) -> (Contract, Contract) {
        (
            kit.contract(
                ContractKind::Sale,
                10_000,
                Pricing::Fixed(6_500),
                PaymentModality::Term,
                Some(30),
                None,
            ),
            kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::Term,
                Some(30),
                None,
            ),
        )
    }

    fn request(
        sale: &Contract,
        purchase: &Contract,
        sacks_count: i64,
    ) -> RegisterContractLinkRequest {
        RegisterContractLinkRequest {
            sale_contract_id: sale.id(),
            purchase_contract_id: purchase.id(),
            quantity: sacks(sacks_count),
        }
    }

    #[tokio::test]
    async fn linking_shows_the_coverage_and_the_margin_and_touches_nothing_else() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);

        let view = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["contract_link:create"]),
                request(&sale, &purchase, 500),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(view.sale.figures.covered, sacks(500));
        assert_eq!(view.sale.figures.uncovered, Some(sacks(9_500)));
        assert_eq!(view.sale.figures.margin_per_sack, Some(500));
        assert_eq!(view.sale.figures.margin_total, Some(250_000));
        assert_eq!(view.purchase.figures.uncovered, Some(0));
        let state = kit.store.state();
        assert!(state.titles.is_empty());
        assert!(state.purchases.is_empty());
        assert!(state.sales.is_empty());
        assert!(state.events.is_empty());
    }

    #[tokio::test]
    async fn a_link_audits_the_partners_of_both_contracts() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);

        RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(&sale, &purchase, 500))
            .await
            .unwrap();

        let actions = kit.store.actions();
        let action = actions
            .iter()
            .find(|action| action.action == "finance.contract_link.register")
            .unwrap();
        let mut partners = vec![kit.buyer, kit.producer];
        partners.sort();
        assert_eq!(action.subject_ids, partners);
    }

    #[tokio::test]
    async fn a_contract_without_a_quantity_takes_no_link() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);
        let sale = sale.by_value(10_000_000);
        kit.store
            .seed(|state| state.contracts = vec![sale.clone(), purchase.clone()]);

        assert!(matches!(
            RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(&sale, &purchase, 1))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contracts_not_linkable",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_fully_linked_purchase_takes_no_more() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);
        let other_sale = kit.contract(
            ContractKind::Sale,
            100,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());
        usecase
            .handle(&kit.owner(), request(&sale, &purchase, 500))
            .await
            .unwrap();

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(&other_sale, &purchase, 1))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "link_exceeds_contract",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(&sale, &purchase, 1))
                .await,
            Err(UseCaseError::Conflict {
                code: "contract_link_exists",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn contracts_of_another_product_or_harvest_are_not_linkable() {
        let kit = Kit::new();
        let (sale, _) = contracts(&kit);
        let mut other_harvest = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        other_harvest.set_harvest(kit.old_harvest.id);
        kit.store
            .seed(|state| state.contracts[2] = other_harvest.clone());
        let usecase = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(&sale, &other_harvest, 1))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contracts_not_linkable",
                ..
            }))
        ));
        assert!(matches!(
            usecase.handle(&kit.owner(), request(&sale, &sale, 1)).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contracts_not_linkable",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_closed_a_removed_or_a_foreign_contract_cannot_be_linked() {
        let kit = Kit::new();
        let other = Kit::new();
        let (sale, purchase) = contracts(&kit);
        let (foreign_sale, _) = contracts(&other);
        let usecase = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());
        kit.store.seed(|state| {
            state.contracts[1].close();
        });

        let closed = usecase
            .handle(&kit.owner(), request(&sale, &purchase, 1))
            .await;
        kit.store.seed(|state| {
            state.contracts[1] = purchase.clone();
            state.contracts[0].remove();
        });
        let removed = usecase
            .handle(&kit.owner(), request(&sale, &purchase, 1))
            .await;
        let foreign = usecase
            .handle(&kit.owner(), request(&foreign_sale, &purchase, 1))
            .await;

        assert!(matches!(
            closed,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contracts_not_linkable",
                ..
            }))
        ));
        assert!(matches!(removed, Err(UseCaseError::NotFound("contract"))));
        assert!(matches!(foreign, Err(UseCaseError::NotFound("contract"))));
        assert!(kit.store.state().links.is_empty());
    }

    #[tokio::test]
    async fn the_sale_and_the_purchase_must_be_given_on_the_right_sides() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);

        let swapped = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(&purchase, &sale, 1))
            .await;

        assert!(matches!(
            swapped,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contracts_not_linkable",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_link_of_no_quantity_is_invalid_and_the_audit_records_the_link() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);
        let usecase = RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let empty = usecase
            .handle(&kit.owner(), request(&sale, &purchase, 0))
            .await;
        usecase
            .handle(&kit.owner(), request(&sale, &purchase, 10))
            .await
            .unwrap();

        assert!(matches!(
            empty,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "quantity",
                ..
            }))
        ));
        let actions = kit.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "finance.contract_link.register");
        assert_eq!(actions[0].entity, "contract_link");
        assert!(actions[0].before.is_none());
        assert_eq!(
            actions[0].after.as_ref().unwrap()["sale_contract_id"],
            serde_json::json!(sale.id())
        );
    }

    #[tokio::test]
    async fn requires_contract_link_create() {
        let kit = Kit::new();
        let (sale, purchase) = contracts(&kit);

        assert!(matches!(
            RegisterContractLinkUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["contract_link:read"]),
                    request(&sale, &purchase, 1)
                )
                .await,
            Err(UseCaseError::Forbidden("contract_link:create"))
        ));
    }
}
