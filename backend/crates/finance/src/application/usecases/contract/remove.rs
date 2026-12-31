use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, view};
use super::{contract_json, find_even_removed, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::repositories::traits::unit_of_work::{ContractMark, ContractNoticeMark};
use crate::application::usecases::brokerage::{
    Book, books_json, linked_refusal, remove_brokerages, write_books,
};
use crate::application::usecases::contract_advance::has_live_advance;
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::value_objects::removal_reason::RemovalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RemoveContractRequest {
    pub id: Uuid,
    pub reason: Option<String>,
}

pub struct RemoveContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct RemoveContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl RemoveContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractRequest,
    ) -> Result<RemoveContractResponse, UseCaseError> {
        actor.require("contract:delete")?;
        let reason = RemovalReason::parse(request.reason.as_deref().unwrap_or_default())?;

        let stored = self
            .repositories
            .contracts
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contract"))?;
        if self
            .repositories
            .contracts
            .in_use(actor.company_id(), stored.id())
            .await?
        {
            return Err(rule(
                "contract_in_use",
                "O contrato já tem compras, vendas ou fixações e não pode ser removido.",
            ));
        }
        if !self
            .repositories
            .titles
            .by_origins(
                actor.company_id(),
                &[TitleOrigin::ContractShortfall(stored.id())],
            )
            .await?
            .is_empty()
        {
            return Err(rule(
                "contract_in_use",
                "O contrato tem uma cobrança da diferença e não pode ser removido.",
            ));
        }
        if has_live_advance(&self.repositories, &stored).await? {
            return Err(rule(
                "contract_in_use",
                "O contrato tem adiantamento e não pode ser removido. Estorne o adiantamento antes.",
            ));
        }
        let links = self
            .repositories
            .links
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let books = remove_brokerages(&self.repositories, &stored).await?;
        let mut contract = stored.clone();
        contract.remove();
        contract.set_barter(Vec::new())?;

        let people = self
            .repositories
            .contracts
            .people(actor.company_id(), &[contract.id()])
            .await?;
        let action =
            ActionPerformed::new(actor, "finance.contract.remove", "contract", contract.id())
                .before(contract_json(&stored))
                .after(json!({
                    "contract": contract_json(&contract),
                    "removed_link_ids": links.iter().map(ContractLink::id).collect::<Vec<_>>(),
                    "removed_brokerages": books_json(&books),
                    "removal_reason": reason.as_str(),
                }))
                .personal_fields(["/notes", "/contract/notes", "/removal_reason"])
                .read_permission("contract:read")
                .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.contract_marks.push(ContractNoticeMark {
            company_id: actor.company_id(),
            contract_id: contract.id(),
            mark: ContractMark::Removed {
                by: actor.user_id(),
                reason: reason.as_str().to_string(),
            },
        });
        changes.contracts.push(Stored::Changed(contract));
        write_books(&books, &mut changes);
        changes
            .periods
            .extend(books.iter().flat_map(Book::touched_months));
        changes.deleted_links = links;
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(linked_refusal("contract_has_commission_history"))?;

        let removed =
            find_even_removed(&self.repositories, actor.company_id(), stored.id()).await?;
        let data = view(&self.repositories, actor.company_id(), removed).await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            label_ids(std::iter::once(&data)),
        )
        .await?;
        Ok(RemoveContractResponse { data, labels })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::traits::contract_repository::RemovalNote;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, assert_typed_text_sits_on_personal_paths, date,
        personal_values, sacks,
    };
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::entities::fixation::Fixation;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn request(id: Uuid) -> RemoveContractRequest {
        RemoveContractRequest {
            id,
            reason: Some("Digitado duas vezes".to_string()),
        }
    }

    fn sale(kit: &Kit) -> Contract {
        kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    #[tokio::test]
    async fn a_removal_without_a_reason_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        let sale = sale(&kit);

        for reason in [None, Some("  nove car  ".to_string())] {
            let refused = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RemoveContractRequest {
                        id: sale.id(),
                        reason,
                    },
                )
                .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.commits(), 0);
        assert!(!kit.store.state().contracts[0].is_removed());
    }

    #[tokio::test]
    async fn the_answer_and_the_history_tell_who_removed_it_and_why() {
        let kit = Kit::new();
        let sale = sale(&kit);
        let actor = kit.member(&["contract:delete"]);

        let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &actor,
                RemoveContractRequest {
                    id: sale.id(),
                    reason: Some("  Digitado duas vezes.\nFica o 901/2026.  ".to_string()),
                },
            )
            .await
            .unwrap()
            .data;

        let reason = "Digitado duas vezes.\nFica o 901/2026.";
        assert_eq!(
            removed.removal,
            Some(RemovalNote {
                by: actor.user_id(),
                reason: Some(reason.to_string()),
            })
        );
        assert_eq!(removed.contract.version(), sale.version() + 1);
        let action = &kit.store.actions()[0];
        assert_eq!(action.after.as_ref().unwrap()["removal_reason"], reason);
        assert_eq!(action.read_permission.as_deref(), Some("contract:read"));
        assert_typed_text_sits_on_personal_paths(action, &[reason]);
    }

    #[tokio::test]
    async fn a_removal_by_an_integration_key_names_no_person() {
        let kit = Kit::new();
        let sale = sale(&kit);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["contract:delete".to_string()].into(),
        );

        let note = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&key, request(sale.id()))
            .await
            .unwrap()
            .data
            .removal
            .unwrap();

        assert_eq!(note.by, None);
        assert!(note.by_integration());
    }

    #[tokio::test]
    async fn removes_a_contract_and_its_links() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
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
        let link = ContractLink::new(kit.company_id, sale.id(), purchase.id(), sacks(500)).unwrap();
        kit.store.seed(|state| state.links.push(link));

        let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(&["contract:delete"]), request(sale.id()))
            .await
            .unwrap()
            .data
            .contract;

        assert!(removed.is_removed());
        assert!(kit.store.state().links.is_empty());
    }

    #[tokio::test]
    async fn a_contract_with_a_commission_of_a_closed_month_is_not_removed() {
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.brokerage(&sale, CommissionRate::Fixed(5_000), None);
        let earned_on = kit.commissions()[0].earned_on();
        kit.store.close_month(kit.company_id, earned_on);

        assert!(matches!(
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(sale.id()))
                .await,
            Err(UseCaseError::PeriodClosed { .. })
        ));
        assert_eq!(kit.commissions().len(), 1);
    }

    #[tokio::test]
    async fn keeps_a_contract_with_fixations() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        let fixation = Fixation::new(
            kit.company_id,
            sale.id(),
            sacks(1),
            13_000,
            date("2026-03-10"),
        )
        .unwrap();
        kit.store.seed(|state| state.fixations.push(fixation));

        assert!(matches!(
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(sale.id()))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
    }

    fn shortfall_charge(kit: &Kit, company_id: Uuid, contract_id: Uuid) -> Title {
        Title::new(TitleDraft {
            company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.producer),
            description: "Diferença do contrato de compra 004/2026: 300,00 sc não entregues",
            category_id: kit.income().id(),
            origin: TitleOrigin::ContractShortfall(contract_id),
            installments: vec![InstallmentDraft {
                due_on: date("2026-12-28"),
                amount: 450_000,
            }],
        })
        .unwrap()
    }

    #[tokio::test]
    async fn keeps_a_contract_while_its_shortfall_charge_is_live() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut charge = shortfall_charge(&kit, kit.company_id, purchase.id());
        kit.store_title(&charge);
        let remove = || async {
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(purchase.id()))
                .await
        };

        assert!(matches!(
            remove().await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);

        charge.remove();
        kit.store_title(&charge);

        assert!(remove().await.unwrap().data.contract.is_removed());
    }

    #[tokio::test]
    async fn a_charge_of_another_company_keeps_no_contract() {
        let kit = Kit::new();
        let purchase = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(11_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        kit.store_title(&shortfall_charge(&kit, Uuid::now_v7(), purchase.id()));

        let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(purchase.id()))
            .await
            .unwrap();

        assert!(removed.data.contract.is_removed());
    }

    #[tokio::test]
    async fn requires_contract_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(&["contract:update"]), request(Uuid::now_v7()))
                .await,
            Err(UseCaseError::Forbidden("contract:delete"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_before_and_after_as_personal() {
        let kit = Kit::new();
        let sale = kit.contract(
            ContractKind::Sale,
            500,
            Pricing::Fixed(6_500),
            PaymentModality::OnDelivery,
            None,
            None,
        );

        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(sale.id()))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(
            action.personal_fields,
            ["/notes", "/contract/notes", "/removal_reason"]
        );
        assert_eq!(personal_values(action).len(), 3);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    #[tokio::test]
    async fn the_audit_marks_the_notes_in_both_places_where_it_carries_them() {
        let kit = Kit::new();
        let sale = kit.noted(
            kit.contract(
                ContractKind::Sale,
                500,
                Pricing::Fixed(6_500),
                PaymentModality::OnDelivery,
                None,
                None,
            ),
            "Entrega na balsa",
        );

        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request(sale.id()))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["notes"], "Entrega na balsa");
        assert_eq!(
            action.after.as_ref().unwrap()["contract"]["notes"],
            "Entrega na balsa"
        );
        assert_typed_text_is_personal(action, &["Entrega na balsa", "Digitado duas vezes"]);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::brokerage::{BrokerageInput, RateInput, RateValueInput};
        use crate::application::usecases::contract::register::{
            RegisterContractRequest, RegisterContractUseCase,
        };

        async fn fixed_contract(kit: &Kit) -> Contract {
            RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RegisterContractRequest {
                        retry: None,
                        kind: "sale".to_string(),
                        number: None,
                        partner_id: kit.buyer,
                        product_id: kit.soybean.id,
                        harvest_id: Some(kit.harvest.id),
                        quantity: Some(sacks(500)),
                        agreed_value: None,
                        pricing: "fixed".to_string(),
                        price_per_sack: Some(6_500),
                        premium: None,
                        payment_modality: "on_delivery".to_string(),
                        payment_term_days: None,
                        payment_due_on: None,
                        delivery_from: date("2026-02-01"),
                        delivery_until: date("2026-04-30"),
                        notes: None,
                        brokerage: Some(BrokerageInput {
                            broker_id: Some(kit.broker),
                            rate: Some(RateInput {
                                kind: "fixed".to_string(),
                                value: Some(RateValueInput::Cents(50_000)),
                            }),
                            due_on: Some(Some(date("2026-06-30"))),
                            on_net: None,
                            applies_to: None,
                            previous_due_on: None,
                        }),
                        quality_items: None,
                        barter_purchase_ids: None,
                        additional_buyer_ids: None,
                    },
                )
                .await
                .unwrap()
                .data
                .contract
        }

        async fn remove(
            kit: &Kit,
            contract: &Contract,
        ) -> Result<RemoveContractResponse, UseCaseError> {
            RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.owner(), request(contract.id()))
                .await
        }

        #[tokio::test]
        async fn removing_a_contract_removes_its_brokerages_commissions_and_payables() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = kit.brokerages()[0].clone();

            remove(&kit, &contract).await.unwrap();

            assert!(kit.brokerages().is_empty());
            assert!(kit.commissions().is_empty());
            assert!(kit.broker_payable(brokerage.id()).is_none());
            let action = kit
                .store
                .actions()
                .into_iter()
                .find(|action| action.action == "finance.contract.remove")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
        }

        #[tokio::test]
        async fn a_contract_whose_broker_payable_has_a_live_creditor_forgiveness_is_not_removed() {
            use crate::application::usecases::not_charged::origin_guard::testing::{
                assert_refused_for_not_charged, not_charge,
            };

            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = kit.brokerages()[0].clone();
            not_charge(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 10_000).await;
            let commits = kit.store.commits();

            let result = remove(&kit, &contract).await;

            assert_refused_for_not_charged(result.map(|_| ()));
            assert_eq!(kit.store.commits(), commits);
            assert!(!kit.store.state().contracts[0].is_removed());
        }

        #[tokio::test]
        async fn a_contract_whose_broker_payable_has_a_payment_is_not_removed() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = kit.brokerages()[0].clone();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 10_000);

            let result = remove(&kit, &contract).await;

            let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = result else {
                panic!("a paid broker's bill let the contract go");
            };
            assert_eq!(code, "title_has_settlements");
            assert_eq!(
                message,
                "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato."
            );
            assert_eq!(kit.brokerages().len(), 1);
            assert!(!kit.store.state().contracts[0].is_removed());
        }

        #[tokio::test]
        async fn the_closed_month_answers_before_the_paid_broker_s_bill() {
            let kit = Kit::new();
            let contract = fixed_contract(&kit).await;
            let brokerage = kit.brokerages()[0].clone();
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 10_000);
            let earned_on = kit.commissions()[0].earned_on();
            kit.store.close_month(kit.company_id, earned_on);

            let result = remove(&kit, &contract).await;

            assert!(matches!(result, Err(UseCaseError::PeriodClosed { .. })));
            assert_eq!(kit.brokerages().len(), 1);
            assert!(!kit.store.state().contracts[0].is_removed());
        }
    }
}
