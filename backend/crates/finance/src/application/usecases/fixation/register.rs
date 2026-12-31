use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{FixationView, fixation_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    books_json, brokers, contract_sale_delivery, price, settle_books, write_books,
};
use crate::application::usecases::commercial::FixationPool;
use crate::application::usecases::sale::sale_json;
use crate::application::usecases::{
    Labels, Ports, Repositories, attempt_of, load_labels, product_name, record_removed, rule,
    system_category,
};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;

pub struct RegisterFixationRequest {
    pub contract_id: Uuid,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub fixed_on: NaiveDate,
    pub retry: Option<RequestKey>,
}

pub struct RegisterFixationResponse {
    pub data: FixationView,
    pub labels: Labels,
    /// The fixation an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

pub struct RegisterFixationUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RegisterFixationUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterFixationRequest,
    ) -> Result<RegisterFixationResponse, UseCaseError> {
        actor.require("fixation:create")?;
        let attempt = attempt_of(actor, request.retry.as_ref())?;

        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(response) => Ok(response),
            Outcome::Replayed(id) => {
                let fixation = self
                    .repositories
                    .fixations
                    .find(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?;
                self.respond(actor, fixation, true).await
            }
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        request: &RegisterFixationRequest,
        attempt: Option<&Attempt>,
    ) -> Result<RegisterFixationResponse, UseCaseError> {
        capped_money("price_per_sack", request.price_per_sack)?;

        let contract = self
            .repositories
            .contracts
            .find(actor.company_id(), request.contract_id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        if contract.kind() == ContractKind::Purchase {
            return Err(rule(
                "fixation_not_allowed",
                "Num contrato de compra, cada fixação é uma compra: registre a compra pelo contrato.",
            ));
        }
        if !contract.pricing().is_to_be_fixed() || contract.agreed_value().is_some() {
            return Err(rule(
                "fixation_not_allowed",
                "Só contratos de venda a fixar recebem fixações.",
            ));
        }
        contract.check_open()?;
        let fixation = Fixation::new(
            actor.company_id(),
            contract.id(),
            request.quantity,
            request.price_per_sack,
            request.fixed_on,
        )?;
        let fixed: i128 = self
            .repositories
            .fixations
            .of_contract(actor.company_id(), contract.id())
            .await?
            .iter()
            .map(|fixation| i128::from(fixation.quantity()))
            .sum();
        let asked = fixed + i128::from(fixation.quantity());
        if asked > i128::from(contract.quantity().unwrap_or(0)) {
            let delivered = self
                .repositories
                .contracts
                .totals(actor.company_id(), &[contract.id()])
                .await?
                .get(&contract.id())
                .map_or(0, |totals| totals.delivered);
            if asked > i128::from(delivered) {
                return Err(rule(
                    "fixation_exceeds_contract",
                    "As fixações passam da quantidade do contrato e do que já foi entregue.",
                ));
            }
        }

        let name = product_name(&self.ports, actor.company_id(), contract.product_id()).await?;
        let category =
            system_category(&self.repositories, actor, SystemCategory::GrainSale).await?;
        let mut pool = FixationPool::single(&contract, name, category.id(), fixation.clone());
        let mut changes = Changes::default();
        let mut priced = Vec::new();
        let mut deliveries = Vec::new();
        for stored in self
            .repositories
            .sales
            .awaiting_fixation(actor.company_id(), contract.id())
            .await?
        {
            let mut sale = stored.clone();
            pool.allocate(&mut sale)?;
            if sale == stored {
                break;
            }
            changes.actions.push(
                ActionPerformed::new(actor, "finance.sale.price", "sale", sale.id())
                    .before(sale_json(&stored))
                    .after(sale_json(&sale))
                    .subject_ids(sale.buyer_id()),
            );
            changes
                .periods
                .push(PeriodTouch::month(sale.company_id(), sale.sold_on()));
            priced.push(sale.id());
            deliveries.push(contract_sale_delivery(&sale, contract.id()));
            changes.sales.push(Stored::Changed(sale));
        }
        let mut books = price(&self.repositories, actor.company_id(), &deliveries).await?;
        settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
        pool.finish()?;
        changes.periods.extend_from_slice(pool.due_months());
        let receivable_id = pool.title_of(fixation.id()).map(|title| title.id());
        pool.write(&mut changes);
        changes.actions.insert(
            0,
            ActionPerformed::new(
                actor,
                "finance.fixation.register",
                "fixation",
                fixation.id(),
            )
            .after(json!({
                "fixation": fixation_json(&fixation),
                "priced_sale_ids": priced,
                "title_id": receivable_id,
                "commissions": books_json(&books),
            }))
            .subject_ids(std::iter::once(contract.partner_id()).chain(brokers(&books))),
        );
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), fixation.id()));
        changes
            .periods
            .push(PeriodTouch::month(actor.company_id(), fixation.fixed_on()));
        changes.fixations.push(fixation.clone());
        changes.touched_contracts.push(contract);
        write_books(&books, &mut changes);
        self.repositories.unit_of_work.commit(changes).await?;

        self.respond(actor, fixation, false).await
    }

    async fn respond(
        &self,
        actor: &Actor,
        fixation: Fixation,
        replayed: bool,
    ) -> Result<RegisterFixationResponse, UseCaseError> {
        let mut ids = label_ids(actor, std::iter::once(&fixation));
        let used_quantity = if replayed && !actor.has("fixation:read") {
            ids.titles.clear();
            0
        } else {
            self.repositories
                .fixations
                .used(actor.company_id(), &[fixation.id()])
                .await?
                .get(&fixation.id())
                .copied()
                .unwrap_or(0)
        };
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(RegisterFixationResponse {
            data: FixationView {
                fixation,
                used_quantity,
            },
            labels,
            replayed,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(contract_id: Uuid, sacks_count: i64) -> RegisterFixationRequest {
        RegisterFixationRequest {
            retry: None,
            contract_id,
            quantity: sacks(sacks_count),
            price_per_sack: 13_000,
            fixed_on: date("2026-03-10"),
        }
    }

    async fn allocate(kit: &Kit, sale_id: Uuid, contract_id: Uuid) {
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale_id,
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract_id),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: Some(true),
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn neither_a_fixation_of_a_closed_month_nor_one_pricing_its_sales_is_registered() {
        for closed in ["2026-03-01", "2026-02-01"] {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::ToBeFixed,
                PaymentModality::Term,
                Some(30),
                None,
            );
            let delivered = kit.sale(kit.buyer, 600, "2026-02-05T15:00:00Z");
            allocate(&kit, delivered.id(), contract.id()).await;
            kit.store.close_month(kit.company_id, date(closed));

            assert!(matches!(
                RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(&kit.owner(), request(contract.id(), 1_000))
                    .await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
            assert!(kit.store.state().fixations.is_empty());
            assert!(kit.store.titles().is_empty());
        }
    }

    #[tokio::test]
    async fn a_fixation_whose_bill_would_be_due_in_a_closed_month_is_not_registered() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::Term,
            Some(30),
            None,
        );
        let delivered = kit.sale(kit.buyer, 600, "2026-03-05T15:00:00Z");
        allocate(&kit, delivered.id(), contract.id()).await;
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        assert!(matches!(
            RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(contract.id(), 1_000))
                .await,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
        ));
        assert!(kit.store.state().fixations.is_empty());
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_fixation_prices_what_was_delivered_and_a_later_delivery_raises_its_receivable() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::Term,
            Some(30),
            None,
        );
        let delivered = kit.sale(kit.buyer, 600, "2026-03-05T15:00:00Z");
        allocate(&kit, delivered.id(), contract.id()).await;

        let response = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["fixation:create"]),
                request(contract.id(), 1_000),
            )
            .await
            .unwrap();

        let fixation = response.data.fixation;
        assert_eq!(response.data.used_quantity, sacks(600));
        let receivable = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Fixation(fixation.id()))
            .unwrap();
        assert_eq!(receivable.amount(), 7_800_000);
        assert_eq!(receivable.installments()[0].due_on(), date("2026-04-09"));
        assert_eq!(receivable.partner_id(), Some(kit.buyer));
        assert_eq!(receivable.description(), "Fixação de Soja em 10/03/2026");
        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.status(), CommercialStatus::Priced);

        let later = kit.sale(kit.buyer, 400, "2026-03-20T15:00:00Z");
        allocate(&kit, later.id(), contract.id()).await;

        let receivables = kit.store.live_titles();
        assert_eq!(receivables.len(), 1);
        assert_eq!(receivables[0].amount(), 13_000_000);
        let dues: Vec<(NaiveDate, i64)> = receivables[0]
            .installments()
            .iter()
            .map(|installment| (installment.due_on(), installment.amount()))
            .collect();
        assert_eq!(
            dues,
            [
                (date("2026-04-09"), 7_800_000),
                (date("2026-04-19"), 5_200_000)
            ]
        );
    }

    #[tokio::test]
    async fn the_oldest_sale_takes_the_fixation_first_and_the_rest_waits() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let newer = kit.sale(kit.buyer, 300, "2026-03-07T15:00:00Z");
        let older = kit.sale(kit.buyer, 300, "2026-03-05T15:00:00Z");
        allocate(&kit, newer.id(), contract.id()).await;
        allocate(&kit, older.id(), contract.id()).await;

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(contract.id(), 400))
            .await
            .unwrap();

        let state = kit.store.state();
        let status_of = |id: Uuid| {
            let sale = state.sales.iter().find(|sale| sale.id() == id).unwrap();
            (sale.status(), sale.unpriced_quantity())
        };
        assert_eq!(status_of(older.id()), (CommercialStatus::Priced, 0));
        assert_eq!(
            status_of(newer.id()),
            (CommercialStatus::Pending, sacks(200))
        );
    }

    #[tokio::test]
    async fn a_purchase_contract_or_a_fixed_one_takes_no_fixation() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixed = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for contract_id in [purchase.id(), fixed.id()] {
            assert!(matches!(
                usecase.handle(&kit.owner(), request(contract_id, 10)).await,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "fixation_not_allowed",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn a_contract_without_a_quantity_takes_no_fixation() {
        let kit = Kit::new();
        let contract = kit
            .contract(
                ContractKind::Sale,
                1_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                None,
                None,
            )
            .by_value(10_000_000);
        kit.store
            .seed(|state| state.contracts = vec![contract.clone()]);

        assert!(matches!(
            RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(contract.id(), 1))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fixation_not_allowed",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn fixations_never_pass_the_contract_quantity() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        kit.fixation(&contract, 700, 13_000, "2026-03-01");
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(contract.id(), 301))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fixation_exceeds_contract",
                ..
            }))
        ));
        assert!(
            usecase
                .handle(&kit.owner(), request(contract.id(), 300))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn what_was_delivered_above_the_contract_can_be_fixed_and_no_more() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let sale = kit.sale(kit.buyer, 1_050, "2026-03-05T15:00:00Z");
        allocate(&kit, sale.id(), contract.id()).await;
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let above = usecase
            .handle(&kit.owner(), request(contract.id(), 1_051))
            .await;
        let delivered = usecase
            .handle(&kit.owner(), request(contract.id(), 1_050))
            .await;

        assert!(matches!(
            above,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "fixation_exceeds_contract",
                ..
            }))
        ));
        assert!(delivered.is_ok());
    }

    fn priced_items(kit: &Kit, sale_id: Uuid) -> Vec<(i64, Option<i64>, Option<i64>)> {
        let state = kit.store.state();
        let sale = state
            .sales
            .iter()
            .find(|sale| sale.id() == sale_id)
            .unwrap();
        sale.items()
            .iter()
            .map(|item| (item.quantity(), item.price_per_sack(), item.value()))
            .collect()
    }

    #[tokio::test]
    async fn a_fixation_smaller_than_the_delivery_prices_its_share_and_a_later_one_prices_the_rest()
    {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::Term,
            Some(30),
            None,
        );
        let delivered = kit.sale(kit.buyer, 600, "2026-03-05T15:00:00Z");
        allocate(&kit, delivered.id(), contract.id()).await;
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let first = usecase
            .handle(&kit.owner(), request(contract.id(), 400))
            .await
            .unwrap()
            .data;

        assert_eq!(first.used_quantity, sacks(400));
        assert_eq!(
            priced_items(&kit, delivered.id()),
            [
                (sacks(400), Some(13_000), Some(5_200_000)),
                (sacks(200), None, None)
            ]
        );
        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Pending
        );
        assert_eq!(kit.store.live_titles()[0].amount(), 5_200_000);

        let second = usecase
            .handle(
                &kit.owner(),
                RegisterFixationRequest {
                    retry: None,
                    price_per_sack: 13_500,
                    fixed_on: date("2026-03-12"),
                    ..request(contract.id(), 300)
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(second.used_quantity, sacks(200));
        assert_eq!(
            second.fixation.quantity() - second.used_quantity,
            sacks(100)
        );
        assert_eq!(
            priced_items(&kit, delivered.id()),
            [
                (sacks(400), Some(13_000), Some(5_200_000)),
                (sacks(200), Some(13_500), Some(2_700_000)),
            ]
        );
        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Priced
        );
        let mut receivables: Vec<(i64, NaiveDate)> = kit
            .store
            .live_titles()
            .iter()
            .map(|title| (title.amount(), title.installments()[0].due_on()))
            .collect();
        receivables.sort();
        assert_eq!(
            receivables,
            [
                (2_700_000, date("2026-04-11")),
                (5_200_000, date("2026-04-09"))
            ]
        );
        assert_eq!(
            kit.store.state().sales[0].value(),
            Some(5_200_000 + 2_700_000)
        );
    }

    #[tokio::test]
    async fn the_receivable_of_a_fixation_is_the_sum_of_its_items_each_rounded_half_up() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnDelivery,
            None,
            None,
        );
        for occurred_at in ["2026-03-05T15:00:00Z", "2026-03-06T15:00:00Z"] {
            let mut sale = crate::enterprise::entities::sale::Sale::new(
                crate::enterprise::entities::sale::SaleDraft {
                    company_id: kit.company_id,
                    movement_id: Uuid::now_v7(),
                    movement_kind: shared_kernel::value_objects::MovementKind::Exit,
                    ticket_id: None,
                    buyer_id: Some(kit.buyer),
                    product_id: kit.soybean.id,
                    quantity: 30_000,
                    occurred_at: occurred_at.parse().unwrap(),
                    harvest_id: Some(kit.harvest.id),
                },
            )
            .unwrap();
            sale.allocate_to_be_fixed(contract.id(), None).unwrap();
            kit.store_sale(&sale);
        }

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterFixationRequest {
                    retry: None,
                    contract_id: contract.id(),
                    quantity: 60_000,
                    price_per_sack: 1,
                    fixed_on: date("2026-03-10"),
                },
            )
            .await
            .unwrap();

        let values: Vec<Option<i64>> = kit
            .store
            .state()
            .sales
            .iter()
            .map(|sale| sale.value())
            .collect();
        assert_eq!(values, [Some(1), Some(1)]);
        let receivable = kit.store.live_titles()[0].clone();
        assert_eq!(receivable.amount(), 2);
        assert_eq!(receivable.installments()[0].due_on(), date("2026-03-10"));
    }

    #[tokio::test]
    async fn a_term_contract_with_a_fixed_date_never_falls_due_before_the_fixation() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::Term,
            None,
            Some("2026-03-01"),
        );
        let delivered = kit.sale(kit.buyer, 100, "2026-03-05T15:00:00Z");
        allocate(&kit, delivered.id(), contract.id()).await;

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(contract.id(), 100))
            .await
            .unwrap();

        assert_eq!(
            kit.store.live_titles()[0].installments()[0].due_on(),
            date("2026-03-10")
        );
    }

    #[tokio::test]
    async fn a_fixation_audits_itself_and_each_sale_it_prices_with_the_buyer_as_subject() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let delivered = kit.sale(kit.buyer, 100, "2026-03-05T15:00:00Z");
        allocate(&kit, delivered.id(), contract.id()).await;

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(contract.id(), 100))
            .await
            .unwrap();

        let actions = kit.store.actions();
        let names: Vec<&str> = actions
            .iter()
            .map(|action| action.action.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "finance.category.register_defaults",
                "finance.sale.update",
                "finance.fixation.register",
                "finance.sale.price"
            ]
        );
        for action in &actions {
            assert_eq!(action.company_id, Some(kit.company_id));
            assert!(action.personal_fields.is_empty());
        }
        for action in &actions[1..] {
            assert_eq!(action.subject_ids, [kit.buyer]);
        }
        let registered = actions[2].after.as_ref().unwrap();
        assert_eq!(registered["priced_sale_ids"][0], json!(delivered.id()));
        assert_eq!(registered["fixation"]["quantity"], sacks(100));
        assert!(registered["title_id"].is_string());
        assert!(actions[2].before.is_none());
        assert!(actions[3].before.is_some() && actions[3].after.is_some());
    }

    #[tokio::test]
    async fn a_contract_of_another_company_is_not_found() {
        let kit = Kit::new();
        let other = Kit::new();
        let contract = other.contract(
            ContractKind::Sale,
            100,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );

        let result = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(contract.id(), 1))
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("contract"))));
        assert_eq!(kit.store.commits(), 0);
    }

    #[tokio::test]
    async fn a_closed_contract_takes_no_fixation_and_fixing_needs_permission() {
        let kit = Kit::new();
        let mut contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        contract.close();
        kit.store
            .seed(|state| state.contracts[0] = contract.clone());
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), request(contract.id(), 1))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_closed",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["fixation:read"]), request(contract.id(), 1))
                .await,
            Err(UseCaseError::Forbidden("fixation:create"))
        ));
    }

    #[tokio::test]
    async fn a_fixation_that_prices_a_sale_values_its_percentage_commission() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let brokerage = kit.brokerage(
            &contract,
            CommissionRate::Percentage(50),
            Some("2026-06-30"),
        );
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(kit.commissions()[0].status(), CommissionStatus::Pending);

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterFixationRequest {
                    retry: None,
                    contract_id: contract.id(),
                    quantity: sacks(500),
                    price_per_sack: 6_500,
                    fixed_on: date("2026-03-12"),
                },
            )
            .await
            .unwrap();

        let commission = &kit.commissions()[0];
        assert_eq!(commission.status(), CommissionStatus::Earned);
        assert_eq!(commission.value(), Some(16_250));
        assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 16_250);
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.fixation.register")
            .unwrap();
        assert!(action.subject_ids.contains(&kit.broker));
    }

    #[tokio::test]
    async fn a_percentage_commission_waits_until_the_fixations_price_the_whole_sale() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let brokerage = kit.brokerage(
            &contract,
            CommissionRate::Percentage(50),
            Some("2026-06-30"),
        );
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale.id(),
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
        let usecase = RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let fix = |quantity: i64, price: i64, fixed_on: &str| RegisterFixationRequest {
            retry: None,
            contract_id: contract.id(),
            quantity: sacks(quantity),
            price_per_sack: price,
            fixed_on: date(fixed_on),
        };

        usecase
            .handle(&kit.owner(), fix(300, 6_500, "2026-03-12"))
            .await
            .unwrap();
        let waiting = kit.commissions()[0].clone();
        let payable_while_waiting = kit.broker_payable(brokerage.id());
        usecase
            .handle(&kit.owner(), fix(200, 6_000, "2026-03-13"))
            .await
            .unwrap();

        assert_eq!(waiting.status(), CommissionStatus::Pending);
        assert_eq!(waiting.value(), None);
        assert!(payable_while_waiting.is_none());
        let commission = &kit.commissions()[0];
        assert_eq!(commission.status(), CommissionStatus::Earned);
        assert_eq!(commission.value(), Some(15_750));
        assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 15_750);
    }
}
