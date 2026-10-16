use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{label_ids, sale_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::commercial::{
    FixationPool, check_sale_contract, fixation_titles, release_fixation_items, sale_title,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, product_name, require_partner,
    system_category,
};
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::title_has_settlements;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct UpdateSaleRequest {
    pub id: Uuid,
    pub buyer_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
    pub contract_id: Option<Uuid>,
}

pub struct UpdateSaleResponse {
    pub data: Sale,
    pub labels: Labels,
}

pub struct UpdateSaleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateSaleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateSaleRequest,
    ) -> Result<UpdateSaleResponse, UseCaseError> {
        actor.require("sale:update")?;

        let stored = self
            .repositories
            .sales
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("sale"))?;
        stored.check_pending()?;
        if request.price_per_sack.is_some() && request.contract_id.is_some() {
            return Err(invalid(
                "contract_id",
                "Informe o preço ou o contrato da venda, não os dois.",
            ));
        }
        let mut sale = stored.clone();
        let mut changes = Changes::default();
        if let Some(buyer_id) = request.buyer_id {
            require_partner(&self.ports, actor.company_id(), buyer_id).await?;
            sale.set_buyer(buyer_id)?;
        }

        let repricing = request.price_per_sack.is_some()
            || request
                .contract_id
                .is_some_and(|id| Some(id) != stored.contract_id());
        if repricing && stored.is_priced_by_fixations() {
            let titles = fixation_titles(&self.repositories, actor.company_id(), &stored).await?;
            let released =
                release_fixation_items(&stored, &titles).ok_or_else(title_has_settlements)?;
            changes.titles.extend(released);
        }
        if repricing && let Some(old) = stored.contract_id() {
            let old = self
                .repositories
                .contracts
                .find(actor.company_id(), old)
                .await?;
            changes.touched_contracts.extend(old);
        }

        let name = product_name(&self.ports, actor.company_id(), sale.product_id()).await?;
        let category =
            system_category(&self.repositories, actor, SystemCategory::GrainSale).await?;
        let mut pool = None;
        if let Some(price) = request.price_per_sack {
            sale.price_typed(price)?;
        }
        let contract_id = if repricing {
            request.contract_id
        } else {
            sale.contract_id()
        };
        let contract = match contract_id {
            Some(id) => Some(
                self.repositories
                    .contracts
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or(UseCaseError::NotFound("contract"))?,
            ),
            None => None,
        };
        if let Some(contract) = &contract {
            check_sale_contract(&sale, contract)?;
            if repricing {
                match contract.pricing() {
                    Pricing::Fixed(price) => sale.price_by_fixed_contract(contract.id(), price)?,
                    Pricing::ToBeFixed => {
                        sale.allocate_to_be_fixed(contract.id())?;
                        let mut fixations = FixationPool::load(
                            &self.repositories,
                            contract,
                            name.clone(),
                            category.id(),
                            None,
                        )
                        .await?;
                        fixations.allocate(&mut sale)?;
                        pool = Some(fixations);
                    }
                }
                changes
                    .touched_contracts
                    .retain(|touched| touched.id() != contract.id());
                changes.touched_contracts.push(contract.clone());
            }
        }
        if sale == stored {
            return self.respond(actor, sale).await;
        }

        let title = sale_title(&sale, contract.as_ref(), name.as_deref(), category.id())?;
        if let Some(pool) = pool {
            pool.write(&mut changes);
        }
        let mut subjects: Vec<Uuid> = stored
            .buyer_id()
            .into_iter()
            .chain(sale.buyer_id())
            .collect();
        subjects.dedup();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.update", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "title_id": title.as_ref().map(|title| title.id()),
                }))
                .subject_ids(subjects),
        );
        if let Some(title) = title {
            changes.titles.push(Stored::New(title));
        }
        changes.sales.push(Stored::Changed(sale.clone()));
        self.repositories.unit_of_work.commit(changes).await?;

        self.respond(actor, sale).await
    }

    async fn respond(&self, actor: &Actor, sale: Sale) -> Result<UpdateSaleResponse, UseCaseError> {
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&sale)),
        )
        .await?;
        Ok(UpdateSaleResponse { data: sale, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(id: Uuid) -> UpdateSaleRequest {
        UpdateSaleRequest {
            id,
            buyer_id: None,
            price_per_sack: None,
            contract_id: None,
        }
    }

    #[tokio::test]
    async fn a_typed_price_prices_the_sale_and_generates_its_receivable_due_on_its_date() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        let priced = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["sale:update"]),
                UpdateSaleRequest {
                    price_per_sack: Some(6_500),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(priced.status(), CommercialStatus::Priced);
        let title = &kit.store.titles()[0];
        assert_eq!(title.origin(), TitleOrigin::Sale(sale.id()));
        assert_eq!(title.amount(), 650_000);
        assert_eq!(title.partner_id(), kit.buyer);
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(title.description(), "Venda de Soja em 10/03/2026");
    }

    #[tokio::test]
    async fn a_fixed_contract_a_prazo_of_thirty_days_is_due_thirty_days_later() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-04-09")
        );
    }

    #[tokio::test]
    async fn a_contract_to_be_fixed_prices_what_its_fixations_cover_and_waits_for_the_rest() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 900, "2026-03-12T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(5),
            None,
        );
        let fixation = kit.fixation(&contract, 600, 13_000, "2026-03-10");

        let allocated = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(allocated.status(), CommercialStatus::Pending);
        assert_eq!(allocated.unpriced_quantity(), sacks(300));
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].origin(), TitleOrigin::Fixation(fixation.id()));
        assert_eq!(titles[0].amount(), 7_800_000);
        assert_eq!(titles[0].installments()[0].due_on(), date("2026-03-15"));
    }

    #[tokio::test]
    async fn the_contract_must_be_of_the_buyer_and_of_the_sale_harvest() {
        let kit = Kit::new();
        let sale = kit.sale(kit.producer, 100, "2026-03-10T15:00:00Z");
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        assert!(matches!(
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        contract_id: Some(contract.id()),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_mismatch",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_pending_sale_changes_and_updating_needs_permission() {
        let kit = Kit::new();
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_typed(6_500).unwrap();
        kit.store_sale(&sale);
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        price_per_sack: Some(1),
                        ..request(sale.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "sale_not_pending",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["sale:read"]), request(sale.id()))
                .await,
            Err(UseCaseError::Forbidden("sale:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_of_a_new_buyer_names_both_buyers_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.producer),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer, kit.producer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_typed_price_names_the_buyer_once() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    price_per_sack: Some(6_500),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_of_a_sale_that_gains_its_first_buyer_names_only_the_new_one() {
        let kit = Kit::new();
        let sale = kit.sale_without_buyer(100, "2026-03-10T15:00:00Z");

        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    buyer_id: Some(kit.buyer),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.sale.update")
            .unwrap();
        assert!(action.before.as_ref().unwrap()["buyer_id"].is_null());
        assert_eq!(action.subject_ids, [kit.buyer]);
    }
}
