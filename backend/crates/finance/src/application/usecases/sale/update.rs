use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::lousa::{in_effect, price_left_behind, price_load};
use super::{label_ids, sale_json};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::barter::offset_sale;
use crate::application::usecases::brokerage::{
    books_json, brokers, earn, release, sale_commission_origins, sale_delivery, settle_books,
    write_books,
};
use crate::application::usecases::commercial::{
    FixationPool, NEGOTIATION_ENFORCED, check_sale_contract, fixation_titles,
    release_fixation_items, sale_title, sale_title_due_on,
};
use crate::application::usecases::period_lock;
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, product_name, require_partner,
    system_category,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::title_has_settlements;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct UpdateSaleRequest {
    pub id: Uuid,
    pub buyer_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
    pub contract_id: Option<Uuid>,
    /// Only with a typed price; without it the receivable is due on the sale's date.
    pub due_on: Option<NaiveDate>,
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
        if NEGOTIATION_ENFORCED && request.price_per_sack.is_some() {
            actor.require("price:negotiate")?;
        }
        request
            .price_per_sack
            .map(|price| capped_money("price_per_sack", price))
            .transpose()?;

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
        if let Some(due_on) = request.due_on {
            if request.price_per_sack.is_none() {
                return Err(invalid(
                    "due_on",
                    "O vencimento só pode ser escolhido com um preço digitado.",
                ));
            }
            if due_on < stored.sold_on() {
                return Err(invalid(
                    "due_on",
                    "O vencimento não pode ser antes da data da venda.",
                ));
            }
        }
        let mut sale = stored.clone();
        let mut changes = Changes::default();
        if let Some(buyer_id) = request.buyer_id {
            require_partner(&self.ports, actor.company_id(), buyer_id).await?;
            sale.set_buyer(buyer_id)?;
        }
        if request.due_on.is_some() && sale.buyer_id().is_none() {
            return Err(invalid(
                "due_on",
                "Informe o comprador para escolher o vencimento.",
            ));
        }

        let repricing = request.price_per_sack.is_some()
            || request
                .contract_id
                .is_some_and(|id| Some(id) != stored.contract_id());
        if repricing && stored.is_priced_by_fixations() {
            let titles = fixation_titles(&self.repositories, actor.company_id(), &stored).await?;
            match release_fixation_items(&stored, &titles) {
                Ok(released) => changes.titles.extend(released),
                Err(blocking) => {
                    return Err(
                        crate::application::usecases::not_charged::origin_guard::settled_refusal(
                            &self.repositories,
                            actor.company_id(),
                            &[blocking],
                            title_has_settlements(),
                        )
                        .await,
                    );
                }
            }
        }
        let mut books = Vec::new();
        if repricing && stored.contract_id().is_some() {
            books.extend(
                release(
                    &self.repositories,
                    actor.company_id(),
                    &sale_commission_origins(&stored),
                )
                .await?,
            );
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
            sale.price_typed(price, actor.user_id())?;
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
                    Pricing::Fixed(price) => {
                        sale.price_by_fixed_contract(contract.id(), price, actor.user_id())?
                    }
                    Pricing::ToBeFixed => {
                        sale.allocate_to_be_fixed(contract.id(), actor.user_id())?;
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
                    Pricing::BoardPrice => match in_effect(&self.repositories, &sale).await? {
                        Some(lousa) => price_load(&mut sale, contract, &lousa, actor.user_id())?,
                        None => sale.allocate_to_be_fixed(contract.id(), actor.user_id())?,
                    },
                }
                changes
                    .touched_contracts
                    .retain(|touched| touched.id() != contract.id());
                changes.touched_contracts.push(contract.clone());
            }
        }
        if sale == stored {
            return self.respond(actor, sale, contract.as_ref()).await;
        }

        if repricing && let Some(contract) = &contract {
            books.extend(earn(&self.repositories, contract, &sale_delivery(&sale)).await?);
        }
        settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
        let mut title = match request.due_on {
            Some(due_on) => sale_title_due_on(&sale, due_on, name.as_deref(), category.id())?,
            None => sale_title(&sale, contract.as_ref(), name.as_deref(), category.id())?,
        };
        if let (Some(contract), Some(title)) = (&contract, title.as_mut()) {
            offset_sale(
                &self.repositories,
                actor,
                contract,
                &sale,
                title,
                &mut changes,
            )
            .await?;
        }
        if let Some(pool) = pool {
            pool.write(&mut changes);
        }
        let mut subjects: Vec<Uuid> = stored
            .buyer_id()
            .into_iter()
            .chain(sale.buyer_id())
            .chain(brokers(&books))
            .collect();
        subjects.dedup();
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.update", "sale", sale.id())
                .before(sale_json(&stored))
                .after(json!({
                    "sale": sale_json(&sale),
                    "title_id": title.as_ref().map(|title| title.id()),
                    "due_on": title
                        .as_ref()
                        .and_then(|title| title.installments().first())
                        .map(|installment| installment.due_on()),
                    "commissions": books_json(&books),
                }))
                .subject_ids(subjects),
        );
        if let Some(title) = title {
            changes.titles.push(Stored::New(title));
        }
        changes
            .periods
            .push(PeriodTouch::month(sale.company_id(), sale.sold_on()));
        changes.sales.push(Stored::Changed(sale.clone()));
        write_books(&books, &mut changes);
        period_lock::commit(&self.repositories, changes).await?;

        self.respond(actor, sale, contract.as_ref()).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        mut sale: Sale,
        contract: Option<&Contract>,
    ) -> Result<UpdateSaleResponse, UseCaseError> {
        if sale.status() == CommercialStatus::Pending
            && contract.is_some_and(|contract| contract.pricing() == Pricing::BoardPrice)
        {
            let sales = &self.repositories.sales;
            let saved = sales.find(actor.company_id(), sale.id()).await?;
            price_left_behind(
                &self.repositories,
                &self.ports,
                actor,
                saved.into_iter().collect(),
            )
            .await;
            sale = sales
                .find(actor.company_id(), sale.id())
                .await?
                .unwrap_or(sale);
        }
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(actor, std::iter::once(&sale)),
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
            due_on: None,
        }
    }

    #[tokio::test]
    async fn the_price_and_the_buyer_of_a_sale_of_a_closed_month_do_not_change() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date("2026-03-01"));
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for change in [
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..request(sale.id())
            },
            UpdateSaleRequest {
                buyer_id: Some(kit.supplier),
                ..request(sale.id())
            },
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), change).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
        }
        assert!(kit.store.titles().is_empty());
        assert_eq!(kit.store.state().sales, [sale]);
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
        assert_eq!(title.partner_id(), Some(kit.buyer));
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(title.description(), "Venda de Soja em 10/03/2026");
    }

    #[tokio::test]
    async fn a_typed_price_takes_a_typed_due_date_never_before_the_sale() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let priced = |due_on: &str| UpdateSaleRequest {
            price_per_sack: Some(6_500),
            due_on: Some(date(due_on)),
            ..request(sale.id())
        };

        assert!(matches!(
            usecase.handle(&kit.owner(), priced("2026-03-09")).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "due_on",
                ..
            }))
        ));
        assert!(kit.store.titles().is_empty());

        usecase
            .handle(&kit.owner(), priced("2026-04-20"))
            .await
            .unwrap();
        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-04-20")
        );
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
        assert_eq!(titles[0].installments()[0].due_on(), date("2026-03-17"));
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
        sale.price_typed(6_500, None).unwrap();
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

    mod brokerage {
        use super::*;
        use crate::application::usecases::fixtures::moment;
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::entities::sale::SaleDraft;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use shared_kernel::value_objects::MovementKind;

        fn sale_of_grams(kit: &Kit, grams: i64, occurred_at: &str) -> Sale {
            let sale = Sale::new(SaleDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                movement_kind: MovementKind::Exit,
                ticket_id: None,
                buyer_id: Some(kit.buyer),
                product_id: kit.soybean.id,
                quantity: grams,
                occurred_at: moment(occurred_at),
                harvest_id: Some(kit.harvest.id),
            })
            .unwrap();
            kit.store_sale(&sale);
            sale
        }

        fn sale_contract(kit: &Kit, pricing: Pricing) -> Contract {
            let modality = if pricing.is_to_be_fixed() {
                PaymentModality::OnFixation
            } else {
                PaymentModality::OnDelivery
            };
            kit.contract(ContractKind::Sale, 1_000, pricing, modality, None, None)
        }

        async fn update(kit: &Kit, request: UpdateSaleRequest) -> Result<Sale, UseCaseError> {
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request)
                .await
                .map(|response| response.data)
        }

        async fn allocate(kit: &Kit, sale: &Sale, contract: &Contract) -> Sale {
            update(
                kit,
                UpdateSaleRequest {
                    contract_id: Some(contract.id()),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap()
        }

        #[tokio::test]
        async fn each_sale_allocated_to_a_brokered_contract_grows_the_brokers_payable() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let first = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            let second = sale_of_grams(&kit, 27_450_000, "2026-03-12T15:00:00Z");

            allocate(&kit, &first, &contract).await;
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 5_000);
            allocate(&kit, &second, &contract).await;

            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 9_575);
            assert_eq!(payable.kind(), TitleKind::Payable);
            assert_eq!(payable.partner_id(), Some(kit.broker));
            assert_eq!(
                payable.description(),
                "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)"
            );
            assert_eq!(payable.installments().len(), 1);
            assert_eq!(payable.installments()[0].due_on(), date("2026-06-30"));
            let category = kit
                .store
                .state()
                .categories
                .clone()
                .into_iter()
                .find(|category| category.id() == payable.category_id())
                .unwrap();
            assert_eq!(category.name(), "Comissão de corretagem");
            let values: Vec<Option<i64>> =
                kit.commissions().iter().map(Commission::value).collect();
            assert_eq!(values, [Some(5_000), Some(4_575)]);
            assert_eq!(kit.commissions()[0].earned_on(), date("2026-03-10"));
        }

        #[tokio::test]
        async fn a_payable_already_paid_grows_with_the_next_delivery() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let first = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            let second = sale_of_grams(&kit, 27_450_000, "2026-03-12T15:00:00Z");
            allocate(&kit, &first, &contract).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            allocate(&kit, &second, &contract).await;

            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 9_575);
            assert_eq!(payable.settled(), 5_000);
            assert_eq!(payable.installments().len(), 1);
        }

        #[tokio::test]
        async fn a_broker_who_waits_for_the_harvest_earns_with_no_payable() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 1);
            assert_eq!(commissions[0].status(), CommissionStatus::Earned);
            assert_eq!(commissions[0].value(), Some(5_000));
            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn a_sale_of_a_contract_without_a_broker_earns_nothing() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            assert!(kit.commissions().is_empty());
            assert!(kit.brokerages().is_empty());
        }

        #[tokio::test]
        async fn a_percentage_is_valued_on_the_value_of_the_priced_sale() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(6_500));
            let brokerage = kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.value(), Some(16_250));
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 16_250);
        }

        #[tokio::test]
        async fn a_percentage_waits_while_the_sale_waits_for_its_fixations() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Pending);
            assert_eq!(commission.value(), None);
        }

        #[tokio::test]
        async fn a_percentage_is_valued_at_once_when_fixations_already_price_all_of_the_sale() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage = kit.brokerage(
                &contract,
                CommissionRate::Percentage(50),
                Some("2026-06-30"),
            );
            kit.fixation(&contract, 600, 6_500, "2026-03-05");
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(commission.value(), Some(16_250));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 16_250);
        }

        #[tokio::test]
        async fn a_pending_sale_moved_to_another_brokered_contract_earns_there_and_leaves_the_old_one()
         {
            let kit = Kit::new();
            let first = sale_contract(&kit, Pricing::ToBeFixed);
            let second = sale_contract(&kit, Pricing::ToBeFixed);
            let old = kit.brokerage(&first, CommissionRate::PerSack(10), Some("2026-06-30"));
            let new = kit.brokerage(&second, CommissionRate::PerSack(20), Some("2026-07-31"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &first).await;
            assert_eq!(kit.broker_payable(old.id()).unwrap().amount(), 5_000);

            allocate(&kit, &sale, &second).await;

            let commissions = kit.commissions();
            assert_eq!(commissions.len(), 2);
            assert_eq!(commissions[0].brokerage_id(), old.id());
            assert_eq!(commissions[0].status(), CommissionStatus::Canceled);
            assert_eq!(commissions[1].brokerage_id(), new.id());
            assert_eq!(commissions[1].status(), CommissionStatus::Earned);
            assert_eq!(commissions[1].value(), Some(10_000));
            assert!(kit.broker_payable(old.id()).is_none());
            assert_eq!(kit.broker_payable(new.id()).unwrap().amount(), 10_000);
        }

        #[tokio::test]
        async fn a_pending_sale_leaving_a_brokered_contract_cancels_its_commission() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;

            update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await
            .unwrap();

            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Canceled);
            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn a_pending_sale_whose_commission_was_forgiven_keeps_its_contract_with_the_not_charged_text()
         {
            use crate::application::usecases::not_charged::origin_guard::testing::{
                assert_refused_for_not_charged, not_charge,
            };

            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 5_000).await;
            let commits = kit.store.commits();

            let result = update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await;

            assert_refused_for_not_charged(result);
            assert_eq!(kit.store.commits(), commits);
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);
        }

        #[tokio::test]
        async fn a_pending_sale_whose_commission_was_paid_keeps_its_contract() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::ToBeFixed);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");
            allocate(&kit, &sale, &contract).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            let result = update(
                &kit,
                UpdateSaleRequest {
                    price_per_sack: Some(13_000),
                    ..request(sale.id())
                },
            )
            .await;

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "title_has_settlements",
                    ..
                }))
            ));
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);
        }

        #[tokio::test]
        async fn the_record_of_an_allocation_that_earns_names_the_broker() {
            let kit = Kit::new();
            let contract = sale_contract(&kit, Pricing::Fixed(13_000));
            kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let sale = sale_of_grams(&kit, 30_000_000, "2026-03-10T15:00:00Z");

            allocate(&kit, &sale, &contract).await;

            let action = kit
                .store
                .actions()
                .into_iter()
                .find(|action| action.action == "finance.sale.update")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
            assert_eq!(
                action.after.as_ref().unwrap()["commissions"][0]["commissions"][0]["value"],
                5_000
            );
        }
    }
}
