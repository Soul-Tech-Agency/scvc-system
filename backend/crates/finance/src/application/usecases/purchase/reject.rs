use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::purchase_json;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{self, books_json, brokers, write_books};
use crate::application::usecases::commercial::{title_of, undo_title};
use crate::application::usecases::contract_advance::undo_deduction::give_back_deductions;
use crate::application::usecases::reversal::{caused_by_event, reversals_json};
use crate::application::usecases::{Repositories, require_system, withholding};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct RejectPurchaseRequest {
    pub purchase_id: Uuid,
    pub code: String,
    pub inbox: InboxEntry,
}

pub struct RejectPurchaseResponse {
    pub data: Option<Purchase>,
}

pub struct RejectPurchaseUseCase {
    repositories: Repositories,
    guide_reversal: bool,
}

impl RejectPurchaseUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            guide_reversal: withholding::GUIDE_REVERSAL_ACTIVE,
        }
    }

    /// As the release that writes what leaves a guide as a reversal.
    #[cfg(test)]
    pub fn reversing_guides(mut self) -> Self {
        self.guide_reversal = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RejectPurchaseRequest,
    ) -> Result<RejectPurchaseResponse, UseCaseError> {
        require_system(actor)?;

        let stored = self
            .repositories
            .purchases
            .find(actor.company_id(), request.purchase_id)
            .await?;
        let Some(stored) = stored.filter(|purchase| !purchase.is_undone()) else {
            self.repositories
                .unit_of_work
                .commit(Changes::received(request.inbox))
                .await?;
            return Ok(RejectPurchaseResponse { data: None });
        };

        let mut changes = Changes::received(request.inbox);
        let mut title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Purchase(stored.id()),
        )
        .await?;
        let title_id = title.as_ref().map(|title| title.id());
        let cause = caused_by_event(
            &self.repositories,
            actor.company_id(),
            ReversalReason::PurchaseRejected,
            today(),
        )
        .await?;
        if let Some(title) = &mut title {
            give_back_deductions(
                &self.repositories,
                actor,
                cause.created_by,
                title,
                &mut changes,
            )
            .await?;
        }
        let kept = undo_title(title, cause, &mut changes)?;
        let mut purchase = stored.clone();
        purchase.undo(kept, Some(&request.code));
        let months = if kept {
            Vec::new()
        } else {
            withholding::cancel(
                &self.repositories,
                actor,
                &mut purchase,
                cause,
                self.guide_reversal,
                &mut changes,
            )
            .await?
        };
        let mut books = Vec::new();
        if purchase.status() == CommercialStatus::Canceled {
            books = brokerage::undo(
                &self.repositories,
                actor.company_id(),
                &[CommissionOrigin::Purchase(purchase.id())],
                None,
            )
            .await?;
        }
        for book in &mut books {
            book.reconcile()?;
        }
        let mut personal = withholding::name_paths(&stored, "");
        personal.extend(withholding::name_paths(&purchase, "/purchase"));
        changes.actions.push(
            ActionPerformed::new(actor, "finance.purchase.reject", "purchase", purchase.id())
                .before(purchase_json(&stored))
                .after(json!({
                    "purchase": purchase_json(&purchase),
                    "title_id": title_id,
                    "title_kept": kept,
                    "reversals": reversals_json(&changes),
                    "withholding_months": withholding::months_json(&months),
                    "commissions": books_json(&books),
                }))
                .personal_fields(personal)
                .subject_ids(
                    std::iter::once(purchase.producer_id())
                        .chain(withholding::payees(&months))
                        .chain(brokers(&books)),
                ),
        );
        changes.monthly_withholdings = months;
        changes.purchases.push(Stored::Changed(purchase.clone()));
        write_books(&books, &mut changes);
        let applied = self.repositories.unit_of_work.commit(changes).await?;

        Ok(RejectPurchaseResponse {
            data: applied.then_some(purchase),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        Kit, assert_typed_text_is_personal, date, inbox, sacks,
    };
    use crate::enterprise::entities::purchase::PurchaseDraft;
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::producer_note::ProducerNote;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

    fn priced(kit: &Kit) -> (Purchase, Title) {
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 60_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| {
            state.purchases.push(purchase.clone());
            state.titles.push(title.clone());
        });
        (purchase, title)
    }

    fn request(purchase_id: Uuid, code: &str) -> RejectPurchaseRequest {
        RejectPurchaseRequest {
            purchase_id,
            code: code.to_string(),
            inbox: inbox("finance.PurchaseRejected"),
        }
    }

    #[tokio::test]
    async fn a_rejected_purchase_is_canceled_and_its_payable_reversed() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Canceled);
        assert_eq!(rejected.rejection_code(), Some("insufficient_stock"));
        assert!(kit.store.active_titles().is_empty());
        assert!(kit.store.live_titles()[0].is_reversed());
        assert_eq!(
            kit.store.state().offsets[0].reason_code(),
            Some(ReversalReason::PurchaseRejected)
        );
        assert_eq!(kit.store.action_names(), ["finance.purchase.reject"]);
    }

    #[tokio::test]
    async fn every_rejection_code_cancels_including_invalid() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "invalid"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Canceled);
        assert_eq!(rejected.rejection_code(), Some("invalid"));
    }

    #[tokio::test]
    async fn a_payable_already_settled_is_kept_and_the_purchase_reverted() {
        let kit = Kit::new();
        let (purchase, mut title) = priced(&kit);
        title.settle(1, 1_000).unwrap();
        kit.store_title(&title);

        let rejected = RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap()
            .data
            .unwrap();

        assert_eq!(rejected.status(), CommercialStatus::Reverted);
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn the_same_event_twice_changes_nothing_more() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);
        let usecase = RejectPurchaseUseCase::new(kit.repositories.clone());
        let entry = inbox("finance.PurchaseRejected");
        let event = || RejectPurchaseRequest {
            purchase_id: purchase.id(),
            code: "insufficient_stock".to_string(),
            inbox: entry,
        };

        usecase.handle(&kit.system(), event()).await.unwrap();
        let again = usecase.handle(&kit.system(), event()).await.unwrap();

        assert!(again.data.is_none());
        assert_eq!(kit.store.actions().len(), 1);
    }

    #[tokio::test]
    async fn only_the_system_rejects() {
        let kit = Kit::new();

        assert!(matches!(
            RejectPurchaseUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), request(Uuid::now_v7(), "invalid"))
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    async fn withheld(kit: &Kit, purchased_on: &str) -> Purchase {
        use crate::application::usecases::purchase::SpotPriceInput;
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };

        RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    harvest_id: Some(kit.harvest.id),
                    quantity: sacks(500),
                    purchased_on: date(purchased_on),
                    purchased_at: None,
                    spot_price: Some(SpotPriceInput {
                        board_price_id: None,
                        premium: None,
                    }),
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await
            .unwrap()
            .data
    }

    fn withholding_kit() -> Kit {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(5_000),
        );
        kit.board_price(kit.soybean.id, "2026-01-01T11:00:00Z", 6_000);
        kit.withholding_tax("Funrural", 163, true);
        kit
    }

    async fn reject(kit: &Kit, purchase: &Purchase) -> Purchase {
        RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap()
            .data
            .unwrap()
    }

    fn statuses(purchase: &Purchase) -> Vec<WithholdingStatus> {
        purchase
            .withholdings()
            .iter()
            .map(|withholding| withholding.status())
            .collect()
    }

    #[tokio::test]
    async fn a_canceled_purchase_cancels_its_withholdings_and_shrinks_its_month() {
        let kit = withholding_kit();
        let first = withheld(&kit, "2026-03-10").await;
        let second = withheld(&kit, "2026-03-25").await;

        let canceled = reject(&kit, &second).await;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(statuses(&canceled), [WithholdingStatus::Canceled]);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
        reject(&kit, &first).await;
        assert!(kit.month_payables().is_empty());
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.subject_ids, [kit.producer, kit.government]);
        assert_typed_text_is_personal(&action, &["Funrural"]);
    }

    #[tokio::test]
    async fn a_purchase_whose_month_was_paid_with_it_keeps_the_amount_there_as_reverted() {
        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        let second = withheld(&kit, "2026-03-25").await;
        let mut month = kit.month_payables()[0].clone();
        month.settle(1, 97_800).unwrap();
        kit.store_title(&month);

        let canceled = reject(&kit, &second).await;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(statuses(&canceled), [WithholdingStatus::Reverted]);
        assert_eq!(kit.month_payables()[0].amount(), 97_800);
        assert_eq!(kit.month_payables().len(), 1);
    }

    #[tokio::test]
    async fn a_guide_paid_in_part_is_not_shrunk_by_the_undo_and_the_withholding_is_reverted() {
        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        let second = withheld(&kit, "2026-03-25").await;
        let mut month = kit.month_payables()[0].clone();
        month.settle(1, 1_000).unwrap();
        kit.store_title(&month);

        let canceled = reject(&kit, &second).await;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(statuses(&canceled), [WithholdingStatus::Reverted]);
        let month = &kit.month_payables()[0];
        assert_eq!((month.amount(), month.settled()), (97_800, 1_000));
    }

    fn split(month: &Title, first: i64, second: i64) -> Title {
        let mut month = month.clone();
        month
            .replace_installments(vec![
                InstallmentDraft {
                    due_on: date("2026-04-20"),
                    amount: first,
                },
                InstallmentDraft {
                    due_on: date("2026-05-20"),
                    amount: second,
                },
            ])
            .unwrap();
        month
    }

    #[tokio::test]
    async fn with_the_switch_off_again_a_split_guide_already_reversed_still_loses_by_reversal() {
        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        let second = withheld(&kit, "2026-03-12").await;
        let third = withheld(&kit, "2026-03-25").await;
        kit.store_title(&split(&kit.month_payables()[0], 97_800, 48_900));
        RejectPurchaseUseCase::new(kit.repositories.clone())
            .reversing_guides()
            .handle(&kit.system(), request(third.id(), "insufficient_stock"))
            .await
            .unwrap();

        let canceled = reject(&kit, &second).await;

        assert_eq!(statuses(&canceled), [WithholdingStatus::Canceled]);
        let month = &kit.month_payables()[0];
        let parcelas: Vec<(i64, i64)> = month
            .installments()
            .iter()
            .map(|installment| (installment.amount(), installment.settled()))
            .collect();
        assert_eq!(parcelas, [(97_800, 48_900), (48_900, 48_900)]);
    }

    #[tokio::test]
    async fn a_shrink_the_last_installment_of_a_split_month_cannot_take_reverts_the_withholding() {
        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        let second = withheld(&kit, "2026-03-25").await;
        kit.store_title(&split(&kit.month_payables()[0], 48_900, 48_900));

        let canceled = reject(&kit, &second).await;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(statuses(&canceled), [WithholdingStatus::Reverted]);
        let month = &kit.month_payables()[0];
        assert_eq!(month.amount(), 97_800);
        assert_eq!(month.installments().len(), 2);
    }

    #[tokio::test]
    async fn a_shrink_the_last_installment_of_a_split_month_can_take_cancels_the_withholding() {
        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        withheld(&kit, "2026-03-12").await;
        let third = withheld(&kit, "2026-03-25").await;
        kit.store_title(&split(&kit.month_payables()[0], 48_900, 97_800));

        let canceled = reject(&kit, &third).await;

        assert_eq!(statuses(&canceled), [WithholdingStatus::Canceled]);
        let month = &kit.month_payables()[0];
        assert_eq!(month.amount(), 97_800);
        let amounts: Vec<i64> = month
            .installments()
            .iter()
            .map(|installment| installment.amount())
            .collect();
        assert_eq!(amounts, [48_900, 48_900]);
    }

    #[tokio::test]
    async fn an_unpriced_purchase_that_is_canceled_cancels_its_withholdings_and_touches_no_month() {
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };

        let kit = withholding_kit();
        withheld(&kit, "2026-03-10").await;
        let unpriced = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    harvest_id: Some(kit.harvest.id),
                    quantity: sacks(500),
                    purchased_on: date("2026-03-11"),
                    purchased_at: None,
                    spot_price: None,
                    contract: None,
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await
            .unwrap()
            .data;

        let canceled = reject(&kit, &unpriced).await;

        assert_eq!(canceled.status(), CommercialStatus::Canceled);
        assert_eq!(statuses(&canceled), [WithholdingStatus::Canceled]);
        assert_eq!(canceled.withholdings()[0].amount(), None);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn a_purchase_reverted_with_its_paid_payable_keeps_its_withholdings() {
        let kit = withholding_kit();
        let purchase = withheld(&kit, "2026-03-10").await;
        let mut payable = kit.payable_of(purchase.id());
        payable.settle(1, 1_000).unwrap();
        kit.store_title(&payable);

        let reverted = reject(&kit, &purchase).await;

        assert_eq!(reverted.status(), CommercialStatus::Reverted);
        assert_eq!(statuses(&reverted), [WithholdingStatus::Withheld]);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn the_audit_names_the_producer_and_marks_nothing_as_personal() {
        let kit = Kit::new();
        let (purchase, _) = priced(&kit);

        RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(&kit.system(), request(purchase.id(), "insufficient_stock"))
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_eq!(action.action, "finance.purchase.reject");
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.subject_ids, [kit.producer]);
    }

    #[tokio::test]
    async fn a_rejected_purchase_cancels_its_commission() {
        use crate::application::usecases::purchase::ContractInput;
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(6_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(500),
        );
        let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterPurchaseRequest {
                    farm: false,
                    retry: None,
                    producer_id: kit.producer,
                    product_id: kit.soybean.id,
                    harvest_id: Some(kit.harvest.id),
                    quantity: sacks(500),
                    purchased_on: date("2026-03-10"),
                    purchased_at: None,
                    spot_price: None,
                    contract: Some(ContractInput {
                        contract_id: contract.id(),
                        board_price_id: None,
                    }),
                    producer_note: Some(ProducerNote::WithNote),
                    withholding_tax_ids: Some(Vec::new()),
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    installments: None,
                },
            )
            .await
            .unwrap()
            .data;

        RejectPurchaseUseCase::new(kit.repositories.clone())
            .handle(
                &kit.system(),
                RejectPurchaseRequest {
                    purchase_id: purchase.id(),
                    code: "insufficient_stock".to_string(),
                    inbox: inbox("finance.PurchaseRejected"),
                },
            )
            .await
            .unwrap();

        assert_eq!(kit.commissions()[0].status(), CommissionStatus::Canceled);
        assert!(kit.broker_payable(brokerage.id()).is_none());
    }

    mod brokerage {
        use super::*;
        use crate::application::usecases::purchase::ContractInput;
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };
        use crate::application::usecases::settlement::register::{
            RegisterSettlementRequest, RegisterSettlementUseCase,
        };
        use crate::application::usecases::settlement::remove::{
            RemoveSettlementRequest, RemoveSettlementUseCase,
        };
        use crate::enterprise::entities::brokerage::Brokerage;
        use crate::enterprise::entities::settlement::Settlement;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;
        use crate::enterprise::value_objects::contract_kind::ContractKind;
        use crate::enterprise::value_objects::payment_modality::PaymentModality;
        use crate::enterprise::value_objects::pricing::Pricing;

        async fn brokered_purchase(kit: &Kit) -> (Purchase, Brokerage) {
            let contract = kit.contract(
                ContractKind::Purchase,
                1_000,
                Pricing::Fixed(6_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            kit.stock.set(
                kit.company_id,
                kit.soybean.id,
                Some(kit.producer),
                Some(kit.harvest.id),
                sacks(500),
            );
            let purchase =
                RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        RegisterPurchaseRequest {
                            farm: false,
                            retry: None,
                            producer_id: kit.producer,
                            product_id: kit.soybean.id,
                            harvest_id: Some(kit.harvest.id),
                            quantity: sacks(500),
                            purchased_on: date("2026-03-10"),
                            purchased_at: None,
                            spot_price: None,
                            contract: Some(ContractInput {
                                contract_id: contract.id(),
                                board_price_id: None,
                            }),
                            producer_note: Some(ProducerNote::WithNote),
                            withholding_tax_ids: Some(Vec::new()),
                            withholding_reason: Some("Produtor isento por liminar".to_string()),
                            installments: None,
                        },
                    )
                    .await
                    .unwrap()
                    .data;
            (purchase, brokerage)
        }

        async fn reject(kit: &Kit, purchase: &Purchase) {
            RejectPurchaseUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.system(),
                    RejectPurchaseRequest {
                        purchase_id: purchase.id(),
                        code: "insufficient_stock".to_string(),
                        inbox: inbox("finance.PurchaseRejected"),
                    },
                )
                .await
                .unwrap();
        }

        #[tokio::test]
        async fn a_purchase_that_ends_reverted_keeps_its_commission() {
            let kit = Kit::new();
            let (purchase, brokerage) = brokered_purchase(&kit).await;
            let payable = kit.payable_of(purchase.id());
            kit.pay(&payable, 1_000);

            reject(&kit, &purchase).await;

            assert_eq!(
                kit.store.state().purchases[0].status(),
                CommercialStatus::Reverted
            );
            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Earned);
            assert_eq!(commission.value(), Some(5_000));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
        }

        #[tokio::test]
        async fn a_commission_already_paid_to_the_broker_stays_reverted_when_the_purchase_is_rejected()
         {
            let kit = Kit::new();
            let (purchase, brokerage) = brokered_purchase(&kit).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            reject(&kit, &purchase).await;

            assert_eq!(
                kit.store.state().purchases[0].status(),
                CommercialStatus::Canceled
            );
            let commission = &kit.commissions()[0];
            assert_eq!(commission.status(), CommissionStatus::Reverted);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            let action = kit.store.actions().last().unwrap().clone();
            assert!(action.subject_ids.contains(&kit.broker));
        }

        async fn pay(kit: &Kit, brokerage: &Brokerage, amounts: &[i64]) -> Vec<Settlement> {
            let account = kit.account("Caixa", 0);
            let mut payments = Vec::new();
            for amount in amounts {
                payments.push(
                    RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                        .handle(
                            &kit.owner(),
                            RegisterSettlementRequest {
                                card_id: None,
                                installments: None,
                                retry: None,
                                title_id: kit.broker_payable(brokerage.id()).unwrap().id(),
                                version: None,
                                installment_number: 1,
                                account_id: account.id(),
                                amount: *amount,
                                interest: 0,
                                discount: 0,
                                settled_on: date("2026-04-10"),
                            },
                        )
                        .await
                        .unwrap()
                        .data,
                );
            }
            payments
        }

        async fn undo_payment(kit: &Kit, payment: &Settlement) -> Result<(), UseCaseError> {
            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    RemoveSettlementRequest {
                        id: payment.id(),
                        reason: "Paguei a pessoa errada.".to_string(),
                    },
                )
                .await
                .map(|_| ())
        }

        #[tokio::test]
        async fn the_closed_month_of_an_undone_purchase_keeps_its_commission_and_the_payment() {
            let kit = Kit::new();
            let (purchase, brokerage) = brokered_purchase(&kit).await;
            let payments = pay(&kit, &brokerage, &[5_000]).await;
            reject(&kit, &purchase).await;
            kit.store
                .close_month(kit.company_id, purchase.purchased_on());

            let refused = undo_payment(&kit, &payments[0]).await;

            assert!(matches!(
                refused,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-03-01")
            ));
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reverted);
            let bill = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!((bill.amount(), bill.open_amount()), (5_000, 0));
        }

        #[tokio::test]
        async fn a_broker_s_payment_undone_after_the_purchase_takes_its_commission_with_it() {
            let kit = Kit::new();
            let (purchase, brokerage) = brokered_purchase(&kit).await;
            let payments = pay(&kit, &brokerage, &[3_000, 2_000]).await;
            reject(&kit, &purchase).await;

            for (payment, left) in payments.iter().zip([Some((2_000, 0)), None]) {
                undo_payment(&kit, payment).await.unwrap();
                let bill = kit.broker_payable(brokerage.id());
                assert_eq!(bill.map(|bill| (bill.amount(), bill.open_amount())), left);
            }

            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Canceled);
        }
    }
}
