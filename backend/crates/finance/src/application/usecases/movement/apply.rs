use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, InboxEntry, MovementRegistered};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, UseCaseError};

use crate::FinancePorts;
use crate::application::repositories::{
    BoardPriceRepository, CategoryRepository, Changes, InputPurchaseRepository, OperationWriter,
    PurchaseRepository, SaleRepository, SettingsRepository, TitleChange, TitleRepository,
    WithdrawalRepository, Write,
};
use crate::application::usecases::operations::{sale_title, undo_title, withdrawal_title_change};
use crate::application::usecases::{
    GRAIN, accepted, product_name, require_system, settings_seed, snapshot, system_category,
};
use crate::enterprise::entities::{Sale, SaleDraft, Withdrawal};
use crate::enterprise::value_objects::{SaleSource, SystemCategory, TitleOrigin};

pub(crate) struct ApplyMovementRequest {
    pub(crate) inbox: InboxEntry,
    pub(crate) movement: MovementRegistered,
}

pub(crate) struct ApplyMovementResponse {
    pub(crate) applied: bool,
}

#[derive(Clone)]
pub(crate) struct MovementRepositories {
    pub(crate) writer: Arc<dyn OperationWriter>,
    pub(crate) purchases: Arc<dyn PurchaseRepository>,
    pub(crate) sales: Arc<dyn SaleRepository>,
    pub(crate) withdrawals: Arc<dyn WithdrawalRepository>,
    pub(crate) input_purchases: Arc<dyn InputPurchaseRepository>,
    pub(crate) titles: Arc<dyn TitleRepository>,
    pub(crate) board_prices: Arc<dyn BoardPriceRepository>,
    pub(crate) settings: Arc<dyn SettingsRepository>,
    pub(crate) categories: Arc<dyn CategoryRepository>,
}

pub(crate) struct ApplyMovementUseCase {
    repositories: MovementRepositories,
    ports: FinancePorts,
}

impl ApplyMovementUseCase {
    pub(crate) fn new(repositories: MovementRepositories, ports: FinancePorts) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ApplyMovementRequest,
    ) -> Result<ApplyMovementResponse, UseCaseError> {
        require_system(actor)?;
        let movement = &request.movement;
        let mut changes = Changes {
            inbox: Some(request.inbox.clone()),
            ..Changes::default()
        };
        if movement.category != GRAIN {
            if movement.kind == MovementKind::Reversal
                && let Some(id) = movement.input_purchase_id
            {
                self.undo_input_purchase(actor, id, &mut changes).await?;
            }
        } else {
            match (movement.kind, movement.transfer_purpose) {
                (MovementKind::Exit, _) => self.exit(actor, movement, &mut changes).await?,
                (MovementKind::Transfer, Some(TransferPurpose::Sale)) => {
                    self.sale_to_producer(actor, movement, &mut changes).await?
                }
                (MovementKind::Reversal, _) => self.reversal(actor, movement, &mut changes).await?,
                _ => {}
            }
        }
        let applied = accepted(self.repositories.writer.commit(changes).await?)?;
        Ok(ApplyMovementResponse { applied })
    }

    async fn exit(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let Some(change) = movement
            .changes
            .iter()
            .find(|c| c.company_id == movement.company_id && c.delta < 0)
        else {
            return Ok(());
        };
        let company_id = movement.company_id;
        match change.owner_id {
            None => {
                let sale = Sale::new(
                    company_id,
                    SaleDraft {
                        movement_id: movement.movement_id,
                        source: SaleSource::Exit,
                        ticket_id: movement.source_ticket_id,
                        buyer_id: movement.counterparty_id,
                        product_id: change.product_id,
                        quantity: -change.delta,
                        occurred_at: movement.occurred_at,
                        harvest_id: change.harvest_id,
                    },
                    Utc::now(),
                )?;
                changes.actions.push(
                    ActionPerformed::new(actor, "finance.sale.register", "sale", sale.id())
                        .after(snapshot::sale(&sale))
                        .subject_ids(sale.buyer_id()),
                );
                changes.sales.push(Write::Insert(sale));
            }
            Some(producer_id) => {
                let mut withdrawal = Withdrawal::new(
                    company_id,
                    movement.movement_id,
                    movement.source_ticket_id,
                    producer_id,
                    change.product_id,
                    -change.delta,
                    movement.occurred_at,
                    change.harvest_id,
                )?;
                let settings = self
                    .repositories
                    .settings
                    .get(company_id, &settings_seed(actor))
                    .await?;
                let fee = settings.drying_cleaning_fee_per_sack();
                changes.settings_read = Some(settings);
                if let Some(fee) = fee {
                    withdrawal.charge_fee(fee)?;
                    let name =
                        product_name(self.ports.products.as_ref(), company_id, change.product_id)
                            .await?;
                    let category_id = system_category(
                        self.repositories.categories.as_ref(),
                        actor,
                        SystemCategory::DryingCleaningFee,
                    )
                    .await?;
                    changes.titles.extend(withdrawal_title_change(
                        &withdrawal,
                        None,
                        &name,
                        category_id,
                        Utc::now(),
                    )?);
                }
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.withdrawal.register",
                        "withdrawal",
                        withdrawal.id(),
                    )
                    .after(snapshot::withdrawal(&withdrawal))
                    .subject_ids([producer_id]),
                );
                changes.withdrawals.push(Write::Insert(withdrawal));
            }
        }
        Ok(())
    }

    async fn sale_to_producer(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let company_id = movement.company_id;
        let own = movement
            .changes
            .iter()
            .find(|c| c.company_id == company_id && c.owner_id.is_none() && c.delta < 0);
        let producer = movement
            .changes
            .iter()
            .find(|c| c.company_id == company_id && c.owner_id.is_some() && c.delta > 0);
        let (Some(own), Some(producer)) = (own, producer) else {
            return Ok(());
        };
        let mut sale = Sale::new(
            company_id,
            SaleDraft {
                movement_id: movement.movement_id,
                source: SaleSource::Transfer,
                ticket_id: movement.source_ticket_id,
                buyer_id: producer.owner_id,
                product_id: own.product_id,
                quantity: -own.delta,
                occurred_at: movement.occurred_at,
                harvest_id: own.harvest_id,
            },
            Utc::now(),
        )?;
        let settings = self
            .repositories
            .settings
            .get(company_id, &settings_seed(actor))
            .await?;
        let markup = settings.withdrawal_markup_per_sack();
        changes.settings_read = Some(settings);
        if let Some(board) = self
            .repositories
            .board_prices
            .in_effect(company_id, own.product_id, movement.occurred_at)
            .await?
        {
            sale.price_at_board(board.id(), board.price_per_sack(), markup)?;
            let name =
                product_name(self.ports.products.as_ref(), company_id, own.product_id).await?;
            let category_id = system_category(
                self.repositories.categories.as_ref(),
                actor,
                SystemCategory::GrainSale,
            )
            .await?;
            changes.titles.extend(
                sale_title(&sale, &name, category_id, Utc::now())?.map(TitleChange::Insert),
            );
        }
        changes.actions.push(
            ActionPerformed::new(actor, "finance.sale.register", "sale", sale.id())
                .after(snapshot::sale(&sale))
                .subject_ids(sale.buyer_id()),
        );
        changes.sales.push(Write::Insert(sale));
        Ok(())
    }

    async fn reversal(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let company_id = movement.company_id;
        let now = Utc::now();
        let must_exist = match (movement.reversed_kind, movement.reversed_transfer_purpose) {
            (None, _) => false,
            (Some(MovementKind::Exit), _) => true,
            (
                Some(MovementKind::Transfer),
                Some(TransferPurpose::Sale | TransferPurpose::Purchase),
            ) => true,
            (Some(_), _) => return Ok(()),
        };
        if let Some(purchase_id) = movement.purchase_id {
            let mut purchase = self
                .repositories
                .purchases
                .find(company_id, purchase_id)
                .await?
                .ok_or(UseCaseError::NotFound("purchase"))?;
            let expected = purchase.status();
            let existing = self
                .repositories
                .titles
                .find_by_origin(company_id, TitleOrigin::Purchase(purchase_id))
                .await?;
            let (keeps, title) = undo_title(existing, now);
            let before = snapshot::purchase(&purchase);
            if purchase.undo(keeps) {
                changes.titles.extend(title);
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.purchase.reverse",
                        "purchase",
                        purchase_id,
                    )
                    .before(before)
                    .after(snapshot::purchase(&purchase))
                    .subject_ids([purchase.producer_id()]),
                );
                changes.purchases.push(Write::Update(purchase, expected));
            }
            return Ok(());
        }
        let Some(reversed) = movement.reverses_id else {
            return Ok(());
        };
        if let Some(mut sale) = self
            .repositories
            .sales
            .find_by_movement(company_id, reversed)
            .await?
        {
            let expected = sale.status();
            let existing = self
                .repositories
                .titles
                .find_by_origin(company_id, TitleOrigin::Sale(sale.id()))
                .await?;
            let (keeps, title) = undo_title(existing, now);
            let before = snapshot::sale(&sale);
            if sale.undo(keeps) {
                changes.titles.extend(title);
                changes.actions.push(
                    ActionPerformed::new(actor, "finance.sale.reverse", "sale", sale.id())
                        .before(before)
                        .after(snapshot::sale(&sale))
                        .subject_ids(sale.buyer_id()),
                );
                changes.sales.push(Write::Update(sale, expected));
            }
            return Ok(());
        }
        if let Some(mut withdrawal) = self
            .repositories
            .withdrawals
            .find_by_movement(company_id, reversed)
            .await?
        {
            let expected = withdrawal.status();
            let existing = self
                .repositories
                .titles
                .find_by_origin(company_id, TitleOrigin::Withdrawal(withdrawal.id()))
                .await?;
            let (keeps, title) = undo_title(existing, now);
            let before = snapshot::withdrawal(&withdrawal);
            if withdrawal.undo(keeps) {
                changes.titles.extend(title);
                changes.actions.push(
                    ActionPerformed::new(
                        actor,
                        "finance.withdrawal.reverse",
                        "withdrawal",
                        withdrawal.id(),
                    )
                    .before(before)
                    .after(snapshot::withdrawal(&withdrawal))
                    .subject_ids([withdrawal.producer_id()]),
                );
                changes
                    .withdrawals
                    .push(Write::Update(withdrawal, expected));
            }
            return Ok(());
        }
        if must_exist {
            return Err(UseCaseError::NotFound("sale"));
        }
        Ok(())
    }

    async fn undo_input_purchase(
        &self,
        actor: &Actor,
        id: uuid::Uuid,
        changes: &mut Changes,
    ) -> Result<(), UseCaseError> {
        let company_id = actor.company_id();
        let mut purchase = self
            .repositories
            .input_purchases
            .find(company_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("input_purchase"))?;
        let expected = purchase.status();
        let existing = self
            .repositories
            .titles
            .find_by_origin(company_id, TitleOrigin::InputPurchase(id))
            .await?;
        let (keeps, title) = undo_title(existing, Utc::now());
        let before = snapshot::input_purchase(&purchase);
        if purchase.undo(keeps) {
            changes.titles.extend(title);
            changes.actions.push(
                ActionPerformed::new(
                    actor,
                    "finance.input_purchase.reverse",
                    "input_purchase",
                    id,
                )
                .before(before)
                .after(snapshot::input_purchase(&purchase))
                .subject_ids([purchase.supplier_id()]),
            );
            changes
                .input_purchases
                .push(Write::Update(purchase, expected));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::BalanceChange;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::{FakePorts, at};
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::title::tests::stored_title;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{
        BoardPrice, InputPurchase, InputPurchaseDraft, InputPurchaseItem, Settings,
    };
    use crate::enterprise::value_objects::{CommercialStatus, InputPurchaseStatus};

    struct Setup {
        fake: Arc<FakeFinance>,
        ports: Arc<FakePorts>,
        company_id: Uuid,
        corn: Uuid,
        producer: Uuid,
    }

    fn setup() -> Setup {
        let fake = FakeFinance::new();
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        Setup {
            fake,
            ports,
            company_id,
            corn,
            producer: Uuid::now_v7(),
        }
    }

    impl Setup {
        fn usecase(&self) -> ApplyMovementUseCase {
            let f = &self.fake;
            ApplyMovementUseCase::new(
                MovementRepositories {
                    writer: f.clone(),
                    purchases: f.clone(),
                    sales: f.clone(),
                    withdrawals: f.clone(),
                    input_purchases: f.clone(),
                    titles: f.clone(),
                    board_prices: f.clone(),
                    settings: f.clone(),
                    categories: f.clone(),
                },
                self.ports.ports(),
            )
        }

        fn change(&self, owner_id: Option<Uuid>, delta: i64) -> BalanceChange {
            BalanceChange {
                company_id: self.company_id,
                product_id: self.corn,
                owner_id,
                harvest_id: None,
                delta,
            }
        }

        fn movement(&self, kind: MovementKind, changes: Vec<BalanceChange>) -> MovementRegistered {
            MovementRegistered {
                movement_id: Uuid::now_v7(),
                company_id: self.company_id,
                product_id: self.corn,
                category: GRAIN.into(),
                kind,
                transfer_purpose: None,
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: None,
                reversed_kind: None,
                reversed_transfer_purpose: None,
                occurred_at: at("2026-03-10T10:00:00-03:00"),
                changes,
            }
        }

        async fn apply(&self, movement: MovementRegistered) -> Result<bool, UseCaseError> {
            self.apply_as(Uuid::now_v7(), movement).await
        }

        async fn apply_as(
            &self,
            event_id: Uuid,
            movement: MovementRegistered,
        ) -> Result<bool, UseCaseError> {
            self.usecase()
                .handle(
                    &Actor::system(None, self.company_id),
                    ApplyMovementRequest {
                        inbox: InboxEntry {
                            event_id,
                            subscriber: "finance.MovementRegistered",
                        },
                        movement,
                    },
                )
                .await
                .map(|r| r.applied)
        }
    }

    #[tokio::test]
    async fn an_exit_from_own_stock_is_a_pending_sale_to_the_counterparty_once() {
        let s = setup();
        let buyer = Uuid::now_v7();
        let mut exit = s.movement(MovementKind::Exit, vec![s.change(None, -6_000_000)]);
        exit.counterparty_id = Some(buyer);
        let event_id = Uuid::now_v7();

        assert!(s.apply_as(event_id, exit.clone()).await.unwrap());
        assert!(!s.apply_as(event_id, exit).await.unwrap());

        let sales = s.fake.state().sales.clone();
        assert_eq!(sales.len(), 1);
        assert_eq!(
            (sales[0].buyer_id(), sales[0].quantity(), sales[0].status()),
            (Some(buyer), 6_000_000, CommercialStatus::Pending)
        );
        assert_eq!(sales[0].sold_on(), date("2026-03-10"));
    }

    #[tokio::test]
    async fn an_exit_from_a_producer_is_a_withdrawal_charged_by_the_settings() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());

        s.apply(s.movement(
            MovementKind::Exit,
            vec![s.change(Some(s.producer), -18_000_000)],
        ))
        .await
        .unwrap();

        let withdrawal = s.fake.state().withdrawals[0].clone();
        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        let title = s
            .fake
            .title_of(TitleOrigin::Withdrawal(withdrawal.id()))
            .unwrap();
        assert_eq!((title.amount(), title.partner_id()), (75_000, s.producer));
    }

    #[tokio::test]
    async fn a_withdrawal_beyond_the_producer_balance_is_one_withdrawal_with_the_whole_fee() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());
        s.ports
            .set_stock(s.company_id, s.corn, Some(s.producer), None, -12_000_000);

        s.apply(s.movement(
            MovementKind::Exit,
            vec![s.change(Some(s.producer), -18_000_000)],
        ))
        .await
        .unwrap();

        let (withdrawals, sales) = {
            let state = s.fake.state();
            (state.withdrawals.clone(), state.sales.len())
        };
        assert_eq!(withdrawals.len(), 1);
        assert_eq!(withdrawals[0].quantity(), 18_000_000);
        assert_eq!(sales, 0);
        let title = s
            .fake
            .title_of(TitleOrigin::Withdrawal(withdrawals[0].id()))
            .unwrap();
        assert_eq!(title.amount(), 75_000);
    }

    #[tokio::test]
    async fn a_removed_product_still_names_the_title() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());
        s.ports.remove_product(s.company_id, s.corn);

        s.apply(s.movement(
            MovementKind::Exit,
            vec![s.change(Some(s.producer), -6_000_000)],
        ))
        .await
        .unwrap();

        let withdrawal = s.fake.state().withdrawals[0].clone();
        let title = s
            .fake
            .title_of(TitleOrigin::Withdrawal(withdrawal.id()))
            .unwrap();
        assert!(
            title
                .description()
                .starts_with("Taxa de secagem e limpeza de Milho em ")
        );
    }

    #[tokio::test]
    async fn without_a_fee_the_withdrawal_waits() {
        let s = setup();

        s.apply(s.movement(MovementKind::Exit, vec![s.change(Some(s.producer), -1_000)]))
            .await
            .unwrap();

        assert_eq!(
            s.fake.state().withdrawals[0].status(),
            CommercialStatus::Pending
        );
        assert!(s.fake.state().titles.is_empty());
    }

    #[tokio::test]
    async fn a_sale_transfer_sells_to_the_producer_at_the_lousa_plus_the_markup() {
        let s = setup();
        s.fake.add_board_price(
            BoardPrice::restore(
                Uuid::now_v7(),
                s.company_id,
                s.corn,
                at("2026-03-10T08:00:00-03:00"),
                5_900,
                Utc::now(),
            )
            .unwrap(),
        );
        let mut transfer = s.movement(
            MovementKind::Transfer,
            vec![
                s.change(None, -6_000_000),
                s.change(Some(s.producer), 6_000_000),
            ],
        );
        transfer.transfer_purpose = Some(TransferPurpose::Sale);

        s.apply(transfer).await.unwrap();

        let sale = s.fake.state().sales[0].clone();
        assert_eq!(
            (sale.buyer_id(), sale.status(), sale.value()),
            (Some(s.producer), CommercialStatus::Priced, Some(690_000))
        );
        assert!(s.fake.title_of(TitleOrigin::Sale(sale.id())).is_some());
    }

    #[tokio::test]
    async fn a_sale_transfer_without_a_lousa_waits_and_a_correction_changes_nothing() {
        let s = setup();
        let mut transfer = s.movement(
            MovementKind::Transfer,
            vec![
                s.change(None, -6_000_000),
                s.change(Some(s.producer), 6_000_000),
            ],
        );
        transfer.transfer_purpose = Some(TransferPurpose::Sale);
        let mut correction = transfer.clone();
        correction.movement_id = Uuid::now_v7();
        correction.transfer_purpose = Some(TransferPurpose::Correction);

        s.apply(transfer).await.unwrap();
        s.apply(correction).await.unwrap();

        let sales = s.fake.state().sales.clone();
        assert_eq!(sales.len(), 1);
        assert!(sales[0].waits_for_board());
    }

    #[tokio::test]
    async fn reversing_a_sale_cancels_it_and_removes_its_receivable() {
        let s = setup();
        let mut exit = s.movement(MovementKind::Exit, vec![s.change(None, -6_000_000)]);
        exit.counterparty_id = Some(Uuid::now_v7());
        s.apply(exit.clone()).await.unwrap();
        let sale = s.fake.state().sales[0].clone();
        stored_title(
            &s.fake,
            s.company_id,
            TitleOrigin::Sale(sale.id()),
            &[("2026-03-10", 100)],
        )
        .await;
        let mut reversal = s.movement(MovementKind::Reversal, vec![s.change(None, 6_000_000)]);
        reversal.reverses_id = Some(exit.movement_id);

        s.apply(reversal).await.unwrap();

        assert_eq!(
            s.fake.sale(sale.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert!(s.fake.title_of(TitleOrigin::Sale(sale.id())).is_none());
    }

    #[tokio::test]
    async fn reversing_a_withdrawal_cancels_it_and_removes_its_receivable_once() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());
        let exit = s.movement(
            MovementKind::Exit,
            vec![s.change(Some(s.producer), -18_000_000)],
        );
        s.apply(exit.clone()).await.unwrap();
        let withdrawal = s.fake.state().withdrawals[0].clone();
        assert!(
            s.fake
                .title_of(TitleOrigin::Withdrawal(withdrawal.id()))
                .is_some()
        );
        let mut reversal = s.movement(
            MovementKind::Reversal,
            vec![s.change(Some(s.producer), 18_000_000)],
        );
        reversal.reverses_id = Some(exit.movement_id);
        reversal.reversed_kind = Some(MovementKind::Exit);

        assert!(s.apply(reversal.clone()).await.unwrap());
        assert!(s.apply(reversal).await.unwrap());

        assert_eq!(
            s.fake.withdrawal(withdrawal.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert!(
            s.fake
                .title_of(TitleOrigin::Withdrawal(withdrawal.id()))
                .is_none()
        );
    }

    #[tokio::test]
    async fn reversing_an_unknown_purchase_is_retried_and_a_purchase_transfer_changes_nothing() {
        let s = setup();
        let mut reversal = s.movement(MovementKind::Reversal, vec![]);
        reversal.purchase_id = Some(Uuid::now_v7());
        let mut transfer = s.movement(MovementKind::Transfer, vec![]);
        transfer.transfer_purpose = Some(TransferPurpose::Purchase);
        transfer.purchase_id = reversal.purchase_id;

        assert!(matches!(
            s.apply(reversal).await,
            Err(UseCaseError::NotFound("purchase"))
        ));
        assert!(s.apply(transfer).await.unwrap());
        assert!(s.fake.actions().is_empty());
    }

    #[tokio::test]
    async fn reversing_an_input_purchase_entry_cancels_it_once() {
        let s = setup();
        let diesel = Uuid::now_v7();
        let bought = InputPurchase::new(
            s.company_id,
            InputPurchaseDraft {
                supplier_id: Uuid::now_v7(),
                invoice_number: None,
                purchased_on: date("2026-03-09"),
                category_id: Uuid::now_v7(),
                items: vec![
                    InputPurchaseItem::new(diesel, 10, 100).unwrap(),
                    InputPurchaseItem::new(Uuid::now_v7(), 10, 100).unwrap(),
                ],
            },
            date("2026-03-10"),
            Utc::now(),
        )
        .unwrap();
        s.fake.add_input_purchase(bought.clone());
        stored_title(
            &s.fake,
            s.company_id,
            TitleOrigin::InputPurchase(bought.id()),
            &[("2026-03-10", 200)],
        )
        .await;
        let reversal = |product_id| MovementRegistered {
            category: "fuel".into(),
            input_purchase_id: Some(bought.id()),
            product_id,
            ..s.movement(MovementKind::Reversal, vec![])
        };

        s.apply(reversal(diesel)).await.unwrap();
        s.apply(reversal(Uuid::now_v7())).await.unwrap();

        assert_eq!(
            s.fake.input_purchase(bought.id()).unwrap().status(),
            InputPurchaseStatus::Canceled
        );
        assert!(
            s.fake
                .title_of(TitleOrigin::InputPurchase(bought.id()))
                .is_none()
        );
        assert_eq!(s.fake.operation_actions().len(), 1);
    }

    #[tokio::test]
    async fn a_reversal_says_what_it_reverses_and_only_an_operation_is_waited_for() {
        let s = setup();
        let reversal = |kind, purpose| MovementRegistered {
            reverses_id: Some(Uuid::now_v7()),
            reversed_kind: Some(kind),
            reversed_transfer_purpose: purpose,
            ..s.movement(MovementKind::Reversal, vec![s.change(None, 10)])
        };

        let exit = s.apply(reversal(MovementKind::Exit, None)).await;
        let sale = s
            .apply(reversal(
                MovementKind::Transfer,
                Some(TransferPurpose::Sale),
            ))
            .await;
        let entry = s.apply(reversal(MovementKind::Entry, None)).await;
        let correction = s
            .apply(reversal(
                MovementKind::Transfer,
                Some(TransferPurpose::Correction),
            ))
            .await;
        let legacy = s
            .apply(MovementRegistered {
                reverses_id: Some(Uuid::now_v7()),
                ..s.movement(MovementKind::Reversal, vec![s.change(None, 10)])
            })
            .await;

        assert!(matches!(exit, Err(UseCaseError::NotFound(_))));
        assert!(matches!(sale, Err(UseCaseError::NotFound(_))));
        assert!(entry.unwrap());
        assert!(correction.unwrap());
        assert!(legacy.unwrap());
    }

    #[tokio::test]
    async fn other_movements_change_nothing() {
        let s = setup();
        let mut fuel_exit = s.movement(MovementKind::Exit, vec![s.change(None, -10)]);
        fuel_exit.category = "fuel".into();

        s.apply(s.movement(MovementKind::Entry, vec![s.change(Some(s.producer), 10)]))
            .await
            .unwrap();
        s.apply(s.movement(MovementKind::Loss, vec![s.change(None, -10)]))
            .await
            .unwrap();
        s.apply(fuel_exit).await.unwrap();

        assert!(s.fake.state().sales.is_empty());
        assert!(s.fake.state().withdrawals.is_empty());
        assert_eq!(s.fake.state().inbox.len(), 3);
    }
}

#[cfg(test)]
mod qa_tests {
    use shared_kernel::events::BalanceChange;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::{FakePorts, at};
    use shared_kernel::RepositoryError;

    use crate::application::repositories::fakes::{FakeFinance, SettingsChangedBeforeCommit};
    use crate::enterprise::entities::{BoardPrice, Settings};
    use crate::enterprise::value_objects::CommercialStatus;

    struct Setup {
        fake: Arc<FakeFinance>,
        ports: Arc<FakePorts>,
        company_id: Uuid,
        corn: Uuid,
    }

    fn setup() -> Setup {
        let ports = FakePorts::new();
        let company_id = Uuid::now_v7();
        let corn = ports.add_grain(company_id);
        Setup {
            fake: FakeFinance::new(),
            ports,
            company_id,
            corn,
        }
    }

    impl Setup {
        fn usecase(&self) -> ApplyMovementUseCase {
            self.usecase_with(self.fake.clone())
        }

        fn usecase_with(&self, writer: Arc<dyn OperationWriter>) -> ApplyMovementUseCase {
            let f = &self.fake;
            ApplyMovementUseCase::new(
                MovementRepositories {
                    writer,
                    purchases: f.clone(),
                    sales: f.clone(),
                    withdrawals: f.clone(),
                    input_purchases: f.clone(),
                    titles: f.clone(),
                    board_prices: f.clone(),
                    settings: f.clone(),
                    categories: f.clone(),
                },
                self.ports.ports(),
            )
        }

        fn change(&self, owner_id: Option<Uuid>, delta: i64) -> BalanceChange {
            BalanceChange {
                company_id: self.company_id,
                product_id: self.corn,
                owner_id,
                harvest_id: None,
                delta,
            }
        }

        fn movement(&self, kind: MovementKind, changes: Vec<BalanceChange>) -> MovementRegistered {
            MovementRegistered {
                movement_id: Uuid::now_v7(),
                company_id: self.company_id,
                product_id: self.corn,
                category: GRAIN.into(),
                kind,
                transfer_purpose: None,
                counterparty_id: None,
                source_ticket_id: None,
                input_purchase_id: None,
                purchase_id: None,
                reverses_id: None,
                reversed_kind: None,
                reversed_transfer_purpose: None,
                occurred_at: at("2026-03-10T10:00:00-03:00"),
                changes,
            }
        }

        async fn apply_by(
            &self,
            actor: &Actor,
            movement: MovementRegistered,
        ) -> Result<bool, UseCaseError> {
            self.usecase()
                .handle(
                    actor,
                    ApplyMovementRequest {
                        inbox: InboxEntry {
                            event_id: Uuid::now_v7(),
                            subscriber: "finance.MovementRegistered",
                        },
                        movement,
                    },
                )
                .await
                .map(|r| r.applied)
        }

        async fn apply(&self, movement: MovementRegistered) -> Result<bool, UseCaseError> {
            self.apply_by(&Actor::system(None, self.company_id), movement)
                .await
        }
    }

    #[tokio::test]
    async fn a_reversal_applied_before_its_exit_leaves_no_live_sale() {
        let s = setup();
        let mut exit = s.movement(MovementKind::Exit, vec![s.change(None, -6_000_000)]);
        exit.counterparty_id = Some(Uuid::now_v7());
        let mut reversal = s.movement(MovementKind::Reversal, vec![s.change(None, 6_000_000)]);
        reversal.reverses_id = Some(exit.movement_id);
        reversal.reversed_kind = Some(MovementKind::Exit);

        let first = s.apply(reversal).await;
        let second = s.apply(exit).await;

        let live: Vec<_> = s
            .fake
            .state()
            .sales
            .iter()
            .filter(|sale| sale.status() != CommercialStatus::Canceled)
            .map(|sale| sale.id())
            .collect();
        assert!(
            first.is_err() || live.is_empty(),
            "reversal: {first:?}, exit: {second:?}, live sales: {live:?}"
        );
    }

    #[tokio::test]
    async fn a_sale_transfer_worth_less_than_half_a_cent_does_not_fail_the_movement() {
        let s = setup();
        s.fake.add_board_price(
            BoardPrice::restore(
                Uuid::now_v7(),
                s.company_id,
                s.corn,
                at("2026-03-10T08:00:00-03:00"),
                5_900,
                Utc::now(),
            )
            .unwrap(),
        );
        let producer = Uuid::now_v7();
        let mut transfer = s.movement(
            MovementKind::Transfer,
            vec![s.change(None, -4), s.change(Some(producer), 4)],
        );
        transfer.transfer_purpose = Some(TransferPurpose::Sale);

        let result = s.apply(transfer).await;

        assert!(result.is_ok(), "{result:?}");
    }

    #[tokio::test]
    async fn only_the_system_applies_a_movement() {
        let s = setup();
        let user = Actor::user(
            None,
            Uuid::now_v7(),
            s.company_id,
            true,
            std::collections::BTreeSet::new(),
        );
        let mut exit = s.movement(MovementKind::Exit, vec![s.change(None, -6_000_000)]);
        exit.counterparty_id = Some(Uuid::now_v7());

        let result = s.apply_by(&user, exit).await;

        assert!(
            matches!(result, Err(UseCaseError::Forbidden(_))),
            "{result:?}"
        );
        assert!(s.fake.state().sales.is_empty());
    }

    #[tokio::test]
    async fn reversing_a_withdrawal_that_says_it_reverses_an_exit_cancels_it() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());
        let producer = Uuid::now_v7();
        let exit = s.movement(
            MovementKind::Exit,
            vec![s.change(Some(producer), -6_000_000)],
        );
        s.apply(exit.clone()).await.unwrap();
        let withdrawal = s.fake.state().withdrawals[0].clone();
        let mut reversal = s.movement(
            MovementKind::Reversal,
            vec![s.change(Some(producer), 6_000_000)],
        );
        reversal.reverses_id = Some(exit.movement_id);
        reversal.reversed_kind = Some(MovementKind::Exit);

        let result = s.apply(reversal).await;

        assert!(matches!(result, Ok(true)), "{result:?}");
        assert_eq!(
            s.fake.withdrawal(withdrawal.id()).unwrap().status(),
            CommercialStatus::Canceled
        );
        assert!(
            s.fake
                .title_of(TitleOrigin::Withdrawal(withdrawal.id()))
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_withdrawal_carries_the_settings_it_read_and_conflicts_when_they_changed() {
        let s = setup();
        s.fake
            .set_settings(Settings::restore(s.company_id, 1000, Some(250)).unwrap());
        let writer = Arc::new(SettingsChangedBeforeCommit::new(
            s.fake.clone(),
            s.company_id,
        ));

        let result = s
            .usecase_with(writer.clone())
            .handle(
                &Actor::system(None, s.company_id),
                ApplyMovementRequest {
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "finance.MovementRegistered",
                    },
                    movement: s.movement(
                        MovementKind::Exit,
                        vec![s.change(Some(Uuid::now_v7()), -6_000_000)],
                    ),
                },
            )
            .await;

        assert_eq!(writer.carried_settings(), Some(true));
        assert!(
            matches!(
                result,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ),
            "{:?}",
            result.map(|r| r.applied)
        );
        assert!(s.fake.state().withdrawals.is_empty());
        assert!(s.fake.state().inbox.is_empty());
    }

    #[tokio::test]
    async fn a_sale_to_a_producer_carries_the_settings_it_read_and_conflicts_when_they_changed() {
        let s = setup();
        s.fake.add_board_price(
            BoardPrice::restore(
                Uuid::now_v7(),
                s.company_id,
                s.corn,
                at("2026-03-10T08:00:00-03:00"),
                5_900,
                Utc::now(),
            )
            .unwrap(),
        );
        let mut transfer = s.movement(
            MovementKind::Transfer,
            vec![
                s.change(None, -6_000_000),
                s.change(Some(Uuid::now_v7()), 6_000_000),
            ],
        );
        transfer.transfer_purpose = Some(TransferPurpose::Sale);
        let writer = Arc::new(SettingsChangedBeforeCommit::new(
            s.fake.clone(),
            s.company_id,
        ));

        let result = s
            .usecase_with(writer.clone())
            .handle(
                &Actor::system(None, s.company_id),
                ApplyMovementRequest {
                    inbox: InboxEntry {
                        event_id: Uuid::now_v7(),
                        subscriber: "finance.MovementRegistered",
                    },
                    movement: transfer,
                },
            )
            .await;

        assert_eq!(writer.carried_settings(), Some(true));
        assert!(
            matches!(
                result,
                Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
            ),
            "{:?}",
            result.map(|r| r.applied)
        );
        assert!(s.fake.state().sales.is_empty());
        assert!(s.fake.state().titles.is_empty());
    }
}
