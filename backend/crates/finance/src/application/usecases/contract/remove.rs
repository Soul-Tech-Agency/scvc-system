use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::figures::{ContractView, view};
use super::{contract_json, label_ids};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::repositories::traits::unit_of_work::{ContractMark, ContractNoticeMark};
use crate::application::usecases::brokerage::{
    Book, books_json, brokers, linked_refusal, remove_brokerages, write_books,
};
use crate::application::usecases::contract_advance::has_live_advance;
use crate::application::usecases::contract_attachment::{delete_objects, removal_action, remover};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::contract_attachment::ContractAttachment;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RemoveContractRequest {
    pub id: Uuid,
}

pub struct RemoveContractResponse {
    pub data: ContractView,
    pub labels: Labels,
}

pub struct RemoveContractUseCase {
    repositories: Repositories,
    ports: Ports,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveContractUseCase {
    pub fn new(
        repositories: Repositories,
        ports: Ports,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            repositories,
            ports,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveContractRequest,
    ) -> Result<RemoveContractResponse, UseCaseError> {
        actor.require("contract:delete")?;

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
        let current = view(&self.repositories, actor.company_id(), stored.clone()).await?;
        let links = self
            .repositories
            .links
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let books = remove_brokerages(&self.repositories, &stored).await?;
        let attachments = self
            .repositories
            .contract_attachments
            .of_contracts(actor.company_id(), &[stored.id()])
            .await?;
        let mut contract = stored.clone();
        contract.remove();
        contract.set_barter(Vec::new())?;

        let action =
            ActionPerformed::new(actor, "finance.contract.remove", "contract", contract.id())
                .before(contract_json(&stored))
                .after(json!({
                    "contract": contract_json(&contract),
                    "removed_link_ids": links.iter().map(ContractLink::id).collect::<Vec<_>>(),
                    "removed_brokerages": books_json(&books),
                }))
                .personal_fields(["/notes", "/contract/notes"])
                .subject_ids(std::iter::once(contract.partner_id()).chain(brokers(&books)));
        let mut changes = Changes::audited(action);
        changes.contracts.push(Stored::Changed(contract.clone()));
        if let Ok(by) = remover(actor) {
            changes.contract_marks.push(ContractNoticeMark {
                company_id: actor.company_id(),
                contract_id: contract.id(),
                mark: ContractMark::RemovedBy(by),
            });
        }
        write_books(&books, &mut changes);
        changes
            .periods
            .extend(books.iter().flat_map(Book::touched_months));
        changes.deleted_links = links;
        let mut removed = Vec::new();
        let kept: Vec<&ContractAttachment> = attachments
            .iter()
            .filter(|attachment| !attachment.is_removed())
            .collect();
        if !kept.is_empty() {
            let removed_by = remover(actor)?;
            for kept in kept {
                let mut attachment = kept.clone();
                attachment.remove(removed_by);
                changes.actions.push(removal_action(
                    actor,
                    &contract,
                    &attachments,
                    kept,
                    &attachment,
                ));
                removed.push(attachment);
            }
        }
        changes.removed_attachments = removed.clone();
        self.repositories
            .unit_of_work
            .commit(changes)
            .await
            .map_err(linked_refusal)?;
        for attachment in &removed {
            delete_objects(&*self.file_storage, attachment).await;
        }

        let attachments = attachments
            .into_iter()
            .map(|attachment| {
                removed
                    .iter()
                    .find(|removed| removed.id() == attachment.id())
                    .cloned()
                    .unwrap_or(attachment)
            })
            .collect();
        let data = ContractView::plain(
            contract,
            current.figures,
            current.quality_items,
            attachments,
        );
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
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, personal_values, sacks,
    };
    use crate::enterprise::entities::fixation::Fixation;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;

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

        let removed = RemoveContractUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
        .handle(
            &kit.member(&["contract:delete"]),
            RemoveContractRequest { id: sale.id() },
        )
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
            RemoveContractUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.storage.clone(),
            )
            .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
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
            RemoveContractUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.storage.clone(),
            )
            .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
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
            RemoveContractUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.storage.clone(),
            )
            .handle(&kit.owner(), RemoveContractRequest { id: purchase.id() })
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

        let removed = RemoveContractUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
        .handle(&kit.owner(), RemoveContractRequest { id: purchase.id() })
        .await
        .unwrap();

        assert!(removed.data.contract.is_removed());
    }

    #[tokio::test]
    async fn requires_contract_delete() {
        let kit = Kit::new();

        assert!(matches!(
            RemoveContractUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.storage.clone(),
            )
            .handle(
                &kit.member(&["contract:update"]),
                RemoveContractRequest { id: Uuid::now_v7() }
            )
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

        RemoveContractUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
        .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
        .await
        .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/notes", "/contract/notes"]);
        assert_eq!(personal_values(action).len(), 2);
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

        RemoveContractUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.storage.clone(),
        )
        .handle(&kit.owner(), RemoveContractRequest { id: sale.id() })
        .await
        .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.before.as_ref().unwrap()["notes"], "Entrega na balsa");
        assert_eq!(
            action.after.as_ref().unwrap()["contract"]["notes"],
            "Entrega na balsa"
        );
        assert_typed_text_is_personal(action, &["Entrega na balsa"]);
        assert_eq!(action.subject_ids, [kit.buyer]);
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::brokerage::{BrokerageInput, RateInput, RateValueInput};
        use crate::application::usecases::contract::register::{
            RegisterContractRequest, RegisterContractUseCase,
        };
        use crate::enterprise::entities::contract::Contract;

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
            RemoveContractUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.storage.clone(),
            )
            .handle(&kit.owner(), RemoveContractRequest { id: contract.id() })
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

            assert!(matches!(
                result,
                Err(UseCaseError::Domain(DomainError::Rule {
                    code: "title_has_settlements",
                    ..
                }))
            ));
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
