use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, owe, view};
use super::{detail_label_ids, find_even_removed};
use crate::application::usecases::contract_advance::{
    CONTRACT_ADVANCE_ACTIVE, balance, bills_to_deduct,
};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels};

pub struct GetContractRequest {
    pub id: Uuid,
}

pub struct GetContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct GetContractUseCase {
    repositories: Repositories,
    ports: Ports,
    advances: bool,
}

impl GetContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            advances: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    /// Answers the bills to deduct from while a release has the advances off.
    #[cfg(test)]
    pub fn allowing_advances(mut self) -> Self {
        self.advances = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetContractRequest,
    ) -> Result<GetContractResponse, UseCaseError> {
        actor.require("contract:read")?;

        let contract =
            find_even_removed(&self.repositories, actor.company_id(), request.id).await?;
        let mut view = view(&self.repositories, actor.company_id(), contract).await?;
        owe(&self.repositories, actor, std::slice::from_mut(&mut view)).await?;
        if self.advances
            && let Some(lines) = &view.advances
        {
            view.open_bills = Some(if balance(lines) > 0 {
                bills_to_deduct(&self.repositories, &view.contract).await?
            } else {
                Vec::new()
            });
        }
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            detail_label_ids(actor, &view),
        )
        .await?;

        Ok(GetContractResponse { data: view, labels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::traits::contract_repository::RemovalNote;
    use crate::application::usecases::contract::remove::{
        RemoveContractRequest, RemoveContractUseCase,
    };
    use crate::application::usecases::fixtures::{Kit, owner, sacks};
    use crate::application::usecases::quality_standard::testing::{
        seed_contract_items, soybean_standard,
    };
    use crate::enterprise::entities::contract_link::ContractLink;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn the_sale_contract_shows_what_is_covered_and_the_margin() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            500,
            Pricing::Fixed(6_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let sale = kit.contract(
            ContractKind::Sale,
            10_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        );
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        kit.store.seed(|state| state.links.push(link));
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        let sale_view = usecase
            .handle(
                &kit.member(&["contract:read"]),
                GetContractRequest { id: sale.id() },
            )
            .await
            .unwrap()
            .data;
        let purchase_view = usecase
            .handle(&kit.owner(), GetContractRequest { id: purchase.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(sale_view.figures.covered, sacks(500));
        assert_eq!(sale_view.figures.uncovered, Some(sacks(9_500)));
        assert_eq!(sale_view.figures.margin_per_sack, Some(500));
        assert_eq!(sale_view.figures.margin_total, Some(250_000));
        assert_eq!(purchase_view.figures.uncovered, Some(0));
    }

    #[tokio::test]
    async fn contract_read_alone_shows_a_sale_contracts_items_and_a_purchase_has_none() {
        let kit = Kit::new();
        let fixed = |kind| {
            kit.contract(
                kind,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        };
        let sale = fixed(ContractKind::Sale);
        let sale_without = fixed(ContractKind::Sale);
        let purchase = fixed(ContractKind::Purchase);
        let items = seed_contract_items(&kit, &sale, &soybean_standard());
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let reader = kit.member(&["contract:read"]);

        let with_items = usecase
            .handle(&reader, GetContractRequest { id: sale.id() })
            .await
            .unwrap()
            .data;
        let without_items = usecase
            .handle(
                &reader,
                GetContractRequest {
                    id: sale_without.id(),
                },
            )
            .await
            .unwrap()
            .data;
        let of_purchase = usecase
            .handle(&reader, GetContractRequest { id: purchase.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(with_items.quality_items, items);
        assert_eq!(with_items.quality_items.items().len(), 5);
        assert!(without_items.quality_items.is_empty());
        assert!(of_purchase.quality_items.is_empty());
    }

    #[tokio::test]
    async fn a_removed_contract_is_read_in_its_company_with_who_removed_it_and_why() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let remover = kit.member(&["contract:delete"]);
        let remover_id = remover.user_id().unwrap();
        kit.members.set(kit.company_id, remover_id, "Maria");
        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &remover,
                RemoveContractRequest {
                    id: sale.id(),
                    reason: Some("Digitado duas vezes".to_string()),
                },
            )
            .await
            .unwrap();
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let id = sale.id();

        let read = usecase
            .handle(&kit.member(&["contract:read"]), GetContractRequest { id })
            .await
            .unwrap();
        let other = usecase
            .handle(&owner(Uuid::now_v7()), GetContractRequest { id })
            .await;

        assert!(read.data.contract.is_removed());
        assert_eq!(
            read.data.removal,
            Some(RemovalNote {
                by: Some(remover_id),
                reason: Some("Digitado duas vezes".to_string()),
            })
        );
        assert_eq!(read.labels.member(remover_id), Some("Maria"));
        assert!(matches!(other, Err(UseCaseError::NotFound("contract"))));
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = Kit::new().contract(
            ContractKind::Sale,
            1,
            Pricing::Fixed(1),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let usecase = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetContractRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("contract"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetContractRequest { id: other.id() })
                .await,
            Err(UseCaseError::Forbidden("contract:read"))
        ));
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::fixtures::date;
        use crate::enterprise::entities::commission::{Commission, Delivery};
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
        use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        fn brokered(kit: &Kit) -> Contract {
            let contract = kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let commission = Commission::on_delivery(
                &brokerage,
                &Delivery {
                    origin: CommissionOrigin::Sale(Uuid::now_v7()),
                    date: date("2026-03-10"),
                    quantity: sacks(500),
                    gross: None,
                    alternate: None,
                    withheld: 0,
                    load: None,
                },
            )
            .unwrap()
            .unwrap();
            let payable = Title::new(TitleDraft {
                company_id: kit.company_id,
                kind: TitleKind::Payable,
                partner_id: Some(kit.broker),
                description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
                category_id: kit.expense().id(),
                origin: TitleOrigin::Brokerage(brokerage.id()),
                installments: vec![InstallmentDraft {
                    due_on: date("2026-06-30"),
                    amount: 5_000,
                }],
            })
            .unwrap();
            kit.store.seed(|state| {
                state.commissions.push(commission);
                state.titles.push(payable);
            });
            contract
        }

        async fn get(kit: &Kit, actor: &Actor, contract: &Contract) -> GetContractResponse {
            GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(actor, GetContractRequest { id: contract.id() })
                .await
                .unwrap()
        }

        #[tokio::test]
        async fn a_member_without_commission_read_sees_the_brokers_terms_but_not_what_he_is_owed() {
            let kit = Kit::new();
            let contract = brokered(&kit);

            let response = get(&kit, &kit.member(&["contract:read"]), &contract).await;

            let brokerage = response.data.brokerage.unwrap();
            assert_eq!(brokerage.broker_id(), kit.broker);
            assert_eq!(brokerage.rate(), CommissionRate::PerSack(10));
            assert_eq!(brokerage.due_on(), Some(date("2026-06-30")));
            assert_eq!(response.data.figures.commission_per_sack, Some(10));
            assert!(response.data.owed.is_none());
            assert_eq!(
                response.labels.partner(kit.broker),
                Some("Valdemar Corretor")
            );
        }

        #[tokio::test]
        async fn a_caller_with_commission_read_sees_the_commissions_total_and_the_payable() {
            let kit = Kit::new();
            let contract = brokered(&kit);

            for actor in [
                kit.owner(),
                kit.member(&["contract:read", "commission:read"]),
            ] {
                let owed = get(&kit, &actor, &contract).await.data.owed.unwrap();
                assert_eq!(owed.commissions_total, 5_000);
                assert_eq!(owed.payable.unwrap().amount(), 5_000);
            }
        }

        #[tokio::test]
        async fn the_sale_contract_shows_the_margin_after_the_commission_beside_the_gross_one() {
            let kit = Kit::new();
            let purchase = kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let sale = kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            kit.brokerage(&sale, CommissionRate::PerSack(10), None);
            let link =
                ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
            kit.store.seed(|state| state.links.push(link));

            let figures = get(&kit, &kit.owner(), &sale).await.data.figures;
            let other_side = get(&kit, &kit.owner(), &purchase).await.data.figures;

            assert_eq!(figures.margin_per_sack, Some(500));
            assert_eq!(figures.margin_total, Some(250_000));
            assert_eq!(figures.commission_per_sack, Some(10));
            assert_eq!(figures.margin_after_commission_per_sack, Some(490));
            assert_eq!(figures.margin_after_commission_total, Some(245_000));
            assert_eq!(other_side.commission_per_sack, None);
            assert_eq!(other_side.margin_after_commission_total, Some(245_000));
        }

        #[tokio::test]
        async fn a_contract_without_a_broker_has_no_brokerage_and_its_margin_after_is_the_margin() {
            let kit = Kit::new();
            let purchase = kit.contract(
                ContractKind::Purchase,
                500,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let sale = kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let link =
                ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
            kit.store.seed(|state| state.links.push(link));

            let data = get(&kit, &kit.owner(), &sale).await.data;

            assert!(data.brokerage.is_none());
            assert!(data.owed.is_none());
            assert_eq!(data.figures.commission_per_sack, None);
            assert_eq!(data.figures.margin_after_commission_total, Some(250_000));
            assert_eq!(data.figures.margin_after_commission_per_sack, Some(500));
        }
    }
}
