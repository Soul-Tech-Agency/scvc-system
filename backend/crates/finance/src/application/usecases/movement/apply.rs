use serde_json::json;
use shared_kernel::events::{
    ActionPerformed, BalanceChange, InboxEntry, MovementRegistered, ORIGIN_GRAIN_DEBT,
};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::product_catalog::GRAIN;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    self, Book, books_json, brokers, settle_books, write_books,
};
use crate::application::usecases::commercial::{
    UndoneSale, sale_title_due_on, title_of, undo_sale, undo_title, withdrawal_title,
};
use crate::application::usecases::company_withdrawal;
use crate::application::usecases::contract_advance::undo_deduction::give_back_deductions;
use crate::application::usecases::freight::freight_json;
use crate::application::usecases::input_purchase::input_purchase_json;
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::period_lock::closed_months;
use crate::application::usecases::purchase::purchase_json;
use crate::application::usecases::purchase_request_expense::input_purchase_changed;
use crate::application::usecases::reversal::{caused_by_event, retire_undone, reversals_json};
use crate::application::usecases::sale::automatic::{LOAD_TO_CONTRACT_ACTIVE, into_only_contract};
use crate::application::usecases::sale::sale_json;
use crate::application::usecases::shortfall_charge::{WaiverDelta, level_contracts, return_waiver};
use crate::application::usecases::withdrawal::partner_contract_link::link_action;
use crate::application::usecases::withdrawal::{of_the_same_ticket, withdrawal_json};
use crate::application::usecases::{
    Ports, Repositories, product_name, require_system, rule, system_category, withholding,
};
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::entities::service_contract::ServiceContract;
use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
use crate::enterprise::entities::waiver_shortfall_charge::{
    LevelingSubject, WaiverChange, WaiverContract,
};
use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};
use crate::enterprise::value_objects::calendar::{date_of, first_of_month};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::company_withdrawal_status::CompanyWithdrawalStatus;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::waiver_shortfall::{LevelingCause, ShortfallOrigin};

const ACTION_SALE: &str = "finance.sale.apply_movement";
const ACTION_WITHDRAWAL: &str = "finance.withdrawal.apply_movement";
const ACTION_PURCHASE: &str = "finance.purchase.apply_movement";
const ACTION_INPUT_PURCHASE: &str = "finance.input_purchase.apply_movement";
const ACTION_FREIGHT: &str = "finance.freight.apply_movement";
const ACTION_COMPANY_WITHDRAWAL: &str = "finance.company_withdrawal.apply_movement";

/// The price a person typed for a sale by transfer: the movement comes from no grain-debt action
/// and from no other origin.
fn typed_price(movement: &MovementRegistered) -> Option<i64> {
    movement.price_per_sack.filter(|price| {
        *price > 0 && movement.grain_debt_action_id.is_none() && movement.origin.is_none()
    })
}

/// ADR 0046 R2.7: a charge takes its price only from a grain-debt action (its action id and its
/// origin `grain_debt`); any other price outside `typed_price` is ignored and logged as a broken
/// contract. A grain-debt
/// action without a price above 0 is a broken contract too, refused so nothing is written.
fn grain_debt_charge(movement: &MovementRegistered) -> Result<Option<(Uuid, i64)>, UseCaseError> {
    match (
        movement.grain_debt_action_id,
        movement.origin.as_deref() == Some(ORIGIN_GRAIN_DEBT),
        movement.price_per_sack,
    ) {
        (Some(action_id), true, Some(price)) if price > 0 => Ok(Some((action_id, price))),
        (Some(_), true, _) => {
            tracing::warn!(
                movement_id = %movement.movement_id,
                "grain-debt charge refused: the movement carries no price_per_sack above 0"
            );
            Err(rule(
                "grain_debt_charge_price_missing",
                "A cobrança da dívida de grão chegou sem um preço por saca maior que zero.",
            ))
        }
        (_, _, Some(_)) if typed_price(movement).is_none() => {
            tracing::warn!(
                movement_id = %movement.movement_id,
                "price_per_sack ignored: the movement is neither a grain-debt action nor a typed sale"
            );
            Ok(None)
        }
        _ => Ok(None),
    }
}

/// The charge of a quirera debt or its undo (SOC-09, user, 2026-12-29): the only sale of a product
/// that isn't grain.
fn charges_a_debt(movement: &MovementRegistered) -> bool {
    movement.grain_debt_action_id.is_some()
        && match movement.kind {
            MovementKind::Transfer => {
                movement.transfer_purpose == Some(TransferPurpose::Sale)
                    && movement.origin.as_deref() == Some(ORIGIN_GRAIN_DEBT)
            }
            MovementKind::Reversal => {
                movement.reverses_transfer_purpose == Some(TransferPurpose::Sale)
            }
            _ => false,
        }
}

fn charge_value_at_least_one_cent(
    movement: &MovementRegistered,
    sale: &Sale,
) -> Result<(), UseCaseError> {
    if sale.value().is_some_and(|value| value >= 1) {
        return Ok(());
    }
    tracing::warn!(
        movement_id = %movement.movement_id,
        "grain-debt charge refused: its value is below 1 cent"
    );
    Err(rule(
        "grain_debt_charge_value_too_small",
        "O valor da cobrança da dívida de grão fica abaixo de R$ 0,01.",
    ))
}

pub struct ApplyMovementRequest {
    pub movement: MovementRegistered,
    pub inbox: InboxEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementOutcome {
    Ignored,
    Duplicate,
    PurchaseMoved(Uuid),
    SaleRegistered(Uuid),
    WithdrawalRegistered(Uuid),
    PurchaseUndone(Uuid),
    SaleUndone(Uuid),
    WithdrawalUndone(Uuid),
    CompanyWithdrawalUndone(Uuid),
    InputPurchaseUndone(Uuid),
    LinkMeasured(Uuid),
}

impl MovementOutcome {
    pub fn name(&self) -> &'static str {
        match self {
            MovementOutcome::Ignored => "ignored",
            MovementOutcome::Duplicate => "duplicate",
            MovementOutcome::PurchaseMoved(_) => "purchase_moved",
            MovementOutcome::SaleRegistered(_) => "sale_registered",
            MovementOutcome::WithdrawalRegistered(_) => "withdrawal_registered",
            MovementOutcome::PurchaseUndone(_) => "purchase_undone",
            MovementOutcome::SaleUndone(_) => "sale_undone",
            MovementOutcome::WithdrawalUndone(_) => "withdrawal_undone",
            MovementOutcome::CompanyWithdrawalUndone(_) => "company_withdrawal_undone",
            MovementOutcome::InputPurchaseUndone(_) => "input_purchase_undone",
            MovementOutcome::LinkMeasured(_) => "link_measured",
        }
    }
}

pub struct ApplyMovementResponse {
    pub data: MovementOutcome,
}

pub struct ApplyMovementUseCase {
    repositories: Repositories,
    ports: Ports,
    loads_to_contracts: bool,
    guide_reversal: bool,
}

impl ApplyMovementUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            loads_to_contracts: LOAD_TO_CONTRACT_ACTIVE,
            guide_reversal: withholding::GUIDE_REVERSAL_ACTIVE,
        }
    }

    /// As the release that writes what leaves a guide as a reversal.
    #[cfg(test)]
    pub fn reversing_guides(mut self) -> Self {
        self.guide_reversal = true;
        self
    }

    #[cfg(test)]
    pub fn with_loads_to_contracts(mut self) -> Self {
        self.loads_to_contracts = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ApplyMovementRequest,
    ) -> Result<ApplyMovementResponse, UseCaseError> {
        require_system(actor)?;

        let movement = &request.movement;
        let own: Vec<&BalanceChange> = movement
            .changes
            .iter()
            .filter(|change| change.company_id == actor.company_id())
            .collect();
        let mut changes = Changes::received(request.inbox);
        let outcome = if movement.category != GRAIN && !charges_a_debt(movement) {
            match (movement.kind, movement.input_purchase_id) {
                (MovementKind::Reversal, Some(id)) => {
                    self.undo_input_purchase(actor, id, &mut changes).await?
                }
                _ => MovementOutcome::Ignored,
            }
        } else {
            match (movement.kind, movement.transfer_purpose) {
                (MovementKind::Transfer, Some(TransferPurpose::Purchase)) => {
                    self.record_purchase_movement(actor, movement, &mut changes)
                        .await?
                }
                (MovementKind::Exit, _) => self.exit(actor, movement, &own, &mut changes).await?,
                (MovementKind::Entry, _) => {
                    self.correct_link(actor, movement, &own, &mut changes)
                        .await?
                }
                (MovementKind::Transfer, Some(TransferPurpose::Sale)) => {
                    self.sale_to_producer(actor, movement, &own, &mut changes)
                        .await?
                }
                (MovementKind::Reversal, _) => {
                    self.reversal(actor, movement, &own, &mut changes).await?
                }
                _ => MovementOutcome::Ignored,
            }
        };

        let applied = self.repositories.unit_of_work.commit(changes).await?;
        Ok(ApplyMovementResponse {
            data: if applied {
                outcome
            } else {
                MovementOutcome::Duplicate
            },
        })
    }

    async fn record_purchase_movement(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let Some(purchase_id) = movement.purchase_id else {
            return Ok(MovementOutcome::Ignored);
        };
        let Some(stored) = self
            .repositories
            .purchases
            .find(actor.company_id(), purchase_id)
            .await?
        else {
            return Ok(MovementOutcome::Ignored);
        };
        if stored.stock_movement_id().is_some() {
            return Ok(MovementOutcome::Ignored);
        }
        let mut purchase = stored.clone();
        purchase.record_movement(movement.movement_id);
        changes.actions.push(
            ActionPerformed::new(actor, ACTION_PURCHASE, "purchase", purchase.id())
                .before(purchase_json(&stored))
                .after(purchase_json(&purchase))
                .personal_fields(withholding::name_paths(&purchase, ""))
                .subject_ids([purchase.producer_id()]),
        );
        changes.purchases.push(Stored::Changed(purchase));
        Ok(MovementOutcome::PurchaseMoved(purchase_id))
    }

    async fn exit(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        own: &[&BalanceChange],
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let Some(change) = own.iter().find(|change| change.delta < 0) else {
            return Ok(MovementOutcome::Ignored);
        };
        match change.owner_id {
            None => {
                if self
                    .repositories
                    .sales
                    .by_movement(actor.company_id(), movement.movement_id)
                    .await?
                    .is_some()
                {
                    return Ok(MovementOutcome::Ignored);
                }
                let sale = Sale::new(SaleDraft {
                    company_id: actor.company_id(),
                    movement_id: movement.movement_id,
                    movement_kind: MovementKind::Exit,
                    ticket_id: movement.source_ticket_id,
                    buyer_id: movement.counterparty_id,
                    product_id: movement.product_id,
                    quantity: -change.delta,
                    occurred_at: movement.occurred_at,
                    harvest_id: change.harvest_id,
                })?;
                let id = sale.id();
                let registered = ActionPerformed::new(actor, ACTION_SALE, "sale", id)
                    .after(sale_json(&sale))
                    .subject_ids(sale.buyer_id());
                let in_contract = if self.loads_to_contracts {
                    into_only_contract(&self.repositories, &self.ports, actor, &sale).await?
                } else {
                    None
                };
                if let Some(mut in_contract) = in_contract {
                    in_contract.inbox = changes.inbox.take();
                    in_contract.actions.insert(0, registered);
                    *changes = in_contract;
                } else {
                    changes.actions.push(registered);
                    changes.sales.push(Stored::New(sale));
                }
                Ok(MovementOutcome::SaleRegistered(id))
            }
            Some(producer_id) => {
                if self
                    .repositories
                    .withdrawals
                    .by_movement(actor.company_id(), movement.movement_id)
                    .await?
                    .is_some()
                {
                    return Ok(MovementOutcome::Ignored);
                }
                let mut withdrawal = Withdrawal::new(WithdrawalDraft {
                    company_id: actor.company_id(),
                    movement_id: movement.movement_id,
                    ticket_id: movement.source_ticket_id,
                    producer_id,
                    product_id: movement.product_id,
                    quantity: -change.delta,
                    occurred_at: movement.occurred_at,
                    harvest_id: change.harvest_id,
                })?;
                withdrawal.cover(movement.covered_quantity);
                let settings = self.repositories.settings.get(actor.company_id()).await?;
                if settings.exempts_shareholder(producer_id) {
                    withdrawal.exempt_as_shareholder()?;
                } else {
                    let balances = self
                        .repositories
                        .service_contracts
                        .waiver_balances(
                            actor.company_id(),
                            producer_id,
                            movement.product_id,
                            withdrawal.withdrawn_on(),
                        )
                        .await?;
                    withdrawal.waive(&balances)?;
                }
                let mut title = None;
                if withdrawal.fee_exemption().is_none()
                    && withdrawal.charged_quantity() > 0
                    && let Some(fee) = settings.drying_cleaning_fee_per_sack()
                {
                    let others = of_the_same_ticket(&self.repositories, &withdrawal).await?;
                    withdrawal.charge_load_fee(fee, &others)?;
                    let category = system_category(
                        &self.repositories,
                        actor,
                        SystemCategory::DryingCleaningFee,
                    )
                    .await?;
                    let name =
                        product_name(&self.ports, actor.company_id(), movement.product_id).await?;
                    title = withdrawal_title(&withdrawal, name.as_deref(), category.id())?;
                }
                changes.actions.push(
                    ActionPerformed::new(actor, ACTION_WITHDRAWAL, "withdrawal", withdrawal.id())
                        .after(json!({
                            "withdrawal": withdrawal_json(&withdrawal),
                            "title_id": title.as_ref().map(|title| title.id()),
                        }))
                        .subject_ids([producer_id]),
                );
                if let Some(title) = title {
                    changes.titles.push(Stored::New(title));
                }
                let id = withdrawal.id();
                changes.withdrawals.push(Stored::New(withdrawal));
                Ok(MovementOutcome::WithdrawalRegistered(id))
            }
        }
    }

    /// An event can't be refused: a bill whose term ends in a closed month is due on the sale's day.
    async fn sale_to_producer(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        own: &[&BalanceChange],
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let Some(received) = own
            .iter()
            .find(|change| change.delta > 0 && change.owner_id.is_some())
        else {
            return Ok(MovementOutcome::Ignored);
        };
        if self
            .repositories
            .sales
            .by_movement(actor.company_id(), movement.movement_id)
            .await?
            .is_some()
        {
            return Ok(MovementOutcome::Ignored);
        }
        let mut sale = Sale::new(SaleDraft {
            company_id: actor.company_id(),
            movement_id: movement.movement_id,
            movement_kind: MovementKind::Transfer,
            ticket_id: movement.source_ticket_id,
            buyer_id: received.owner_id,
            product_id: movement.product_id,
            quantity: received.delta,
            occurred_at: movement.occurred_at,
            harvest_id: received.harvest_id,
        })?;
        let mut title = None;
        let mut reference = None;
        if let Some((action_id, price)) = grain_debt_charge(movement)? {
            sale.price_typed(price, None)?;
            charge_value_at_least_one_cent(movement, &sale)?;
            sale.mark_grain_debt_charge(action_id);
            let category =
                system_category(&self.repositories, actor, SystemCategory::GrainSale).await?;
            let name = product_name(&self.ports, actor.company_id(), movement.product_id).await?;
            title = sale_title_due_on(
                &sale,
                None,
                movement.due_on.unwrap_or(sale.sold_on()),
                name.as_deref(),
                category.id(),
            )?;
        } else {
            let entry = self
                .repositories
                .board_prices
                .in_effect_at(
                    actor.company_id(),
                    movement.product_id,
                    shared_kernel::now(),
                )
                .await?;
            let settings = self.repositories.settings.get(actor.company_id()).await?;
            let markup = settings.withdrawal_markup_per_sack();
            if let Some(price) = typed_price(movement) {
                sale.price_typed(price, None)?;
                reference = entry
                    .as_ref()
                    .map(|entry| entry.price_per_sack().saturating_add(markup));
            } else if let Some(entry) = &entry {
                sale.price_at_board(entry.id(), entry.price_per_sack(), markup)?;
            }
            if sale.value().is_some() {
                let category =
                    system_category(&self.repositories, actor, SystemCategory::GrainSale).await?;
                let name =
                    product_name(&self.ports, actor.company_id(), movement.product_id).await?;
                let due_on = settings.sale_due(sale.sold_on(), sale.sold_on());
                let closed = closed_months(
                    &self.repositories,
                    actor.company_id(),
                    &[first_of_month(due_on)],
                )
                .await?;
                title = sale_title_due_on(
                    &sale,
                    None,
                    if closed.is_empty() {
                        due_on
                    } else {
                        sale.sold_on()
                    },
                    name.as_deref(),
                    category.id(),
                )?;
            }
        }
        let mut after = json!({
            "sale": sale_json(&sale),
            "title_id": title.as_ref().map(|title| title.id()),
            "grain_debt_action_id": sale.grain_debt_action_id(),
        });
        if typed_price(movement).is_some() {
            after["reference_price_per_sack"] = json!(reference);
        }
        changes.actions.push(
            ActionPerformed::new(actor, ACTION_SALE, "sale", sale.id())
                .after(after)
                .subject_ids(sale.buyer_id()),
        );
        if let Some(title) = title {
            changes.titles.push(Stored::New(title));
        }
        let id = sale.id();
        changes.sales.push(Stored::New(sale));
        Ok(MovementOutcome::SaleRegistered(id))
    }

    async fn reversal(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        own: &[&BalanceChange],
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        if let Some(purchase_id) = movement.purchase_id {
            let stored = self
                .repositories
                .purchases
                .find(actor.company_id(), purchase_id)
                .await?
                .ok_or(UseCaseError::NotFound("purchase"))?;
            if stored.is_undone() {
                return Ok(MovementOutcome::Ignored);
            }
            let mut title = title_of(
                &self.repositories,
                actor.company_id(),
                TitleOrigin::Purchase(stored.id()),
            )
            .await?;
            let cause = caused_by_event(
                &self.repositories,
                actor.company_id(),
                ReversalReason::PurchaseUndone,
                date_of(movement.occurred_at),
            )
            .await?;
            if let Some(title) = &mut title {
                give_back_deductions(&self.repositories, actor, cause.created_by, title, changes)
                    .await?;
            }
            let kept = undo_title(title, cause, changes)?;
            let mut purchase = stored.clone();
            purchase.undo(kept, None);
            let months = if kept {
                Vec::new()
            } else {
                withholding::cancel(
                    &self.repositories,
                    actor,
                    &mut purchase,
                    cause,
                    self.guide_reversal,
                    changes,
                )
                .await?
            };
            let commissions = if purchase.status() == CommercialStatus::Canceled {
                vec![CommissionOrigin::Purchase(purchase.id())]
            } else {
                Vec::new()
            };
            let books = self.undo_commission(actor, &commissions, None).await?;
            let mut personal = withholding::name_paths(&stored, "");
            personal.extend(withholding::name_paths(&purchase, "/purchase"));
            changes.actions.push(
                ActionPerformed::new(actor, ACTION_PURCHASE, "purchase", purchase.id())
                    .before(purchase_json(&stored))
                    .after(json!({
                        "purchase": purchase_json(&purchase),
                        "title_kept": kept,
                        "reversals": reversals_json(changes),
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
            changes.monthly_withholdings.extend(months);
            changes.purchases.push(Stored::Changed(purchase));
            write_books(&books, changes);
            return Ok(MovementOutcome::PurchaseUndone(purchase_id));
        }
        let Some(reversed_id) = movement.reverses_id else {
            return Ok(MovementOutcome::Ignored);
        };
        let sale = self
            .repositories
            .sales
            .by_movement(actor.company_id(), reversed_id)
            .await?;
        let withdrawn = self
            .undo_company_withdrawal(actor, reversed_id, changes)
            .await?;
        if let Some(stored) = sale {
            if stored.is_undone() {
                return Ok(withdrawn.unwrap_or(MovementOutcome::Ignored));
            }
            let charge = stored.grain_debt_action_id().is_some();
            let mut cause = caused_by_event(
                &self.repositories,
                actor.company_id(),
                if charge {
                    ReversalReason::SaleCanceled
                } else {
                    ReversalReason::TicketReversed
                },
                date_of(movement.occurred_at),
            )
            .await?;
            if charge {
                cause.created_by = movement.actor_user_id;
            }
            let UndoneSale { sale, commissions } =
                undo_sale(&self.repositories, actor, stored.clone(), cause, changes).await?;
            let books = self
                .undo_commission(actor, &commissions, Some(cause))
                .await?;
            let mut after = sale_json(&sale);
            if let Some(object) = after.as_object_mut() {
                if !books.is_empty() {
                    object.insert("commissions".to_string(), books_json(&books));
                }
                object.insert("reversals".to_string(), reversals_json(changes));
            }
            changes.actions.push(
                ActionPerformed::new(actor, ACTION_SALE, "sale", sale.id())
                    .before(sale_json(&stored))
                    .after(after)
                    .subject_ids(sale.buyer_id().into_iter().chain(brokers(&books))),
            );
            retire_undone(&self.repositories, actor, PaidLoad::Unasked, changes).await?;
            write_books(&books, changes);
            return Ok(MovementOutcome::SaleUndone(sale.id()));
        }
        if let Some(outcome) = withdrawn {
            return Ok(outcome);
        }
        if let Some(stored) = self
            .repositories
            .withdrawals
            .by_movement(actor.company_id(), reversed_id)
            .await?
        {
            let linked = stored.partner_contract_id();
            if stored.is_undone() && linked.is_none() {
                // Nothing to undo, but the write bumps the version: a link that read this
                // withdrawal before the reversal is applied then answers 409 on commit and the
                // retry finds the load reversed (ADR 0019, Decision 3: safe in both orders).
                changes.actions.push(
                    ActionPerformed::new(actor, ACTION_WITHDRAWAL, "withdrawal", stored.id())
                        .before(withdrawal_json(&stored))
                        .after(json!({
                            "withdrawal": withdrawal_json(&stored),
                            "reason": "already_undone",
                        }))
                        .subject_ids([stored.producer_id()]),
                );
                changes.withdrawals.push(Stored::Changed(stored));
                return Ok(MovementOutcome::Ignored);
            }
            let mut withdrawal = stored.clone();
            if !stored.is_undone() {
                let title = title_of(
                    &self.repositories,
                    actor.company_id(),
                    TitleOrigin::Withdrawal(stored.id()),
                )
                .await?;
                let cause = caused_by_event(
                    &self.repositories,
                    actor.company_id(),
                    ReversalReason::WithdrawalUndone,
                    date_of(movement.occurred_at),
                )
                .await?;
                let kept = undo_title(title, cause, changes)?;
                withdrawal.undo(kept);
                return_waiver(
                    &self.repositories,
                    actor,
                    &stored,
                    LevelingCause::WithdrawalReversed,
                    Some(movement.movement_id),
                    changes,
                )
                .await?;
                changes.actions.push(
                    ActionPerformed::new(actor, ACTION_WITHDRAWAL, "withdrawal", withdrawal.id())
                        .before(withdrawal_json(&stored))
                        .after(json!({
                            "withdrawal": withdrawal_json(&withdrawal),
                            "title_kept": kept,
                            "reversals": reversals_json(changes),
                        }))
                        .subject_ids([withdrawal.producer_id()]),
                );
            }
            if let Some(contract_id) = linked {
                withdrawal.unlink();
                let contract = self
                    .repositories
                    .partner_contracts
                    .find(actor.company_id(), contract_id)
                    .await?;
                changes.actions.push(link_action(
                    actor,
                    &withdrawal,
                    Some((
                        contract_id,
                        contract
                            .as_ref()
                            .map_or("", |contract| contract.number().as_str()),
                    )),
                    None,
                    "reversal",
                ));
                if let Some(contract) = contract {
                    changes.partner_contracts.push(Stored::Changed(contract));
                }
            }
            let id = withdrawal.id();
            changes.withdrawals.push(Stored::Changed(withdrawal));
            return Ok(MovementOutcome::WithdrawalUndone(id));
        }
        if let Some(outcome) = self
            .revert_link(actor, movement, reversed_id, changes)
            .await?
        {
            return Ok(outcome);
        }
        if matches!(
            movement.reverses_transfer_purpose,
            Some(TransferPurpose::DebtWaived | TransferPurpose::Correction)
        ) {
            return Ok(MovementOutcome::Ignored);
        }
        if reverses_an_exit_or_a_sale(own)
            && !self
                .ports
                .stock
                .is_loss_or_adjustment(actor.company_id(), reversed_id)
                .await?
        {
            return Err(UseCaseError::NotFound("sale"));
        }
        Ok(MovementOutcome::Ignored)
    }

    /// `None` when the exit has no row, or one that became a sale: the sale is undone on its own.
    /// Call it after reading the sale: one commit cancels the sale and writes the row, so who reads
    /// the sale canceled finds it.
    async fn undo_company_withdrawal(
        &self,
        actor: &Actor,
        movement_id: Uuid,
        changes: &mut Changes,
    ) -> Result<Option<MovementOutcome>, UseCaseError> {
        let Some(stored) = self
            .repositories
            .company_withdrawals
            .by_movement(actor.company_id(), movement_id)
            .await?
        else {
            return Ok(None);
        };
        match stored.status {
            CompanyWithdrawalStatus::Sold => return Ok(None),
            CompanyWithdrawalStatus::Undone => return Ok(Some(MovementOutcome::Ignored)),
            CompanyWithdrawalStatus::Waiting | CompanyWithdrawalStatus::Answered => {}
        }
        let mut withdrawal = stored.clone();
        withdrawal.undo()?;
        changes.actions.push(company_withdrawal::changed(
            actor,
            ACTION_COMPANY_WITHDRAWAL,
            &stored,
            &withdrawal,
        ));
        let id = withdrawal.id;
        changes
            .company_withdrawals
            .push(Stored::Changed(withdrawal));
        Ok(Some(MovementOutcome::CompanyWithdrawalUndone(id)))
    }

    async fn linked(
        &self,
        actor: &Actor,
        ticket_id: Option<Uuid>,
    ) -> Result<Option<(ServiceTicketLink, ServiceContract)>, UseCaseError> {
        let Some(ticket_id) = ticket_id else {
            return Ok(None);
        };
        let Some(link) = self
            .repositories
            .service_contracts
            .links_of_tickets(actor.company_id(), &[ticket_id])
            .await?
            .pop()
        else {
            return Ok(None);
        };
        Ok(self
            .repositories
            .service_contracts
            .find_any(actor.company_id(), &[link.service_contract_id()])
            .await?
            .pop()
            .map(|contract| (link, contract)))
    }

    async fn correct_link(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        own: &[&BalanceChange],
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let Some((link, contract)) = self.linked(actor, movement.source_ticket_id).await? else {
            return Ok(MovementOutcome::Ignored);
        };
        let grams: i64 = own
            .iter()
            .filter(|change| {
                change.delta > 0
                    && change.owner_id == Some(contract.partner_id())
                    && change.product_id == contract.product_id()
            })
            .map(|change| change.delta)
            .sum();
        self.measure(actor, movement, link, &contract, grams, changes)
            .await
    }

    async fn revert_link(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        reversed_id: Uuid,
        changes: &mut Changes,
    ) -> Result<Option<MovementOutcome>, UseCaseError> {
        let Some((link, contract)) = self.linked(actor, movement.source_ticket_id).await? else {
            return Ok(None);
        };
        if link
            .entry_movement_id()
            .is_some_and(|entry| entry != reversed_id)
        {
            return Ok(None);
        }
        Ok(Some(
            self.measure(actor, movement, link, &contract, 0, changes)
                .await?,
        ))
    }

    async fn measure(
        &self,
        actor: &Actor,
        movement: &MovementRegistered,
        link: ServiceTicketLink,
        contract: &ServiceContract,
        grams: i64,
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let entry = (movement.kind == MovementKind::Entry).then_some(movement.movement_id);
        let mut measured = link.clone();
        measured.measure(grams, entry);
        if measured == link {
            return Ok(MovementOutcome::Ignored);
        }
        let json_of = |link: &ServiceTicketLink| {
            json!({
                "service_contract_id": link.service_contract_id(),
                "ticket_id": link.ticket_id(),
                "measured_grams": link.measured_grams(),
                "entry_movement_id": link.entry_movement_id(),
            })
        };
        changes.actions.push(
            ActionPerformed::new(
                actor,
                "finance.service_ticket_link.measure",
                "service_contract",
                contract.id(),
            )
            .before(json_of(&link))
            .after(json!({
                "link": json_of(&measured),
                "movement_id": movement.movement_id,
            }))
            .subject_ids([contract.partner_id()]),
        );
        let delta = measured.measured_grams() - link.measured_grams();
        changes.service.measured.push(measured);
        let change = if delta < 0 {
            WaiverChange::Fell {
                origin: ShortfallOrigin::TicketCorrected,
                ticket_id: link.ticket_id(),
            }
        } else {
            WaiverChange::Rose(LevelingSubject {
                cause: LevelingCause::TicketCorrectedUp,
                ticket_id: Some(link.ticket_id()),
                withdrawal_id: None,
                movement_id: Some(movement.movement_id),
            })
        };
        if delta != 0 {
            level_contracts(
                &self.repositories,
                actor,
                &[WaiverDelta {
                    contract: WaiverContract {
                        company_id: actor.company_id(),
                        service_contract_id: contract.id(),
                        partner_id: contract.partner_id(),
                        product_id: contract.product_id(),
                    },
                    measured: delta,
                    waived: 0,
                }],
                change,
                changes,
            )
            .await?;
        }
        Ok(MovementOutcome::LinkMeasured(link.id()))
    }

    async fn undo_commission(
        &self,
        actor: &Actor,
        origins: &[CommissionOrigin],
        cause: Option<ReversalCause>,
    ) -> Result<Vec<Book>, UseCaseError> {
        let mut books =
            brokerage::undo(&self.repositories, actor.company_id(), origins, cause).await?;
        settle_books(&mut books, &self.repositories, &self.ports, actor).await?;
        Ok(books)
    }

    /// Dated the day of the purchase, whichever of its receipts comes first.
    async fn undo_input_purchase(
        &self,
        actor: &Actor,
        input_purchase_id: Uuid,
        changes: &mut Changes,
    ) -> Result<MovementOutcome, UseCaseError> {
        let Some(stored) = self
            .repositories
            .input_purchases
            .find(actor.company_id(), input_purchase_id)
            .await?
        else {
            return Ok(MovementOutcome::Ignored);
        };
        if stored.is_undone() {
            return Ok(MovementOutcome::Ignored);
        }
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::InputPurchase(stored.id()),
        )
        .await?;
        let cause = caused_by_event(
            &self.repositories,
            actor.company_id(),
            ReversalReason::InputPurchaseUndone,
            stored.purchased_on(),
        )
        .await?;
        let freight_kept = self
            .undo_carrier_freight(actor, &stored, cause, changes)
            .await?;
        let kept = undo_title(title, cause, changes)?;
        let mut purchase = stored.clone();
        purchase.undo(kept);
        changes.actions.push(
            ActionPerformed::new(
                actor,
                ACTION_INPUT_PURCHASE,
                "input_purchase",
                purchase.id(),
            )
            .before(input_purchase_json(&stored))
            .after(json!({
                "input_purchase": input_purchase_json(&purchase),
                "title_kept": kept,
                "freight_kept": freight_kept,
                "reversals": reversals_json(changes),
            }))
            .subject_ids([purchase.supplier_id()]),
        );
        if !kept {
            changes
                .events
                .extend(input_purchase_changed(actor, &purchase, false));
        }
        changes.input_purchases.push(Stored::Changed(purchase));
        Ok(MovementOutcome::InputPurchaseUndone(input_purchase_id))
    }

    /// Removes the freight a carrier was to be paid for, or tells that its payable has money and
    /// both stay.
    async fn undo_carrier_freight(
        &self,
        actor: &Actor,
        purchase: &InputPurchase,
        cause: ReversalCause,
        changes: &mut Changes,
    ) -> Result<bool, UseCaseError> {
        let Some(freight_id) = purchase.freight_id() else {
            return Ok(false);
        };
        let Some(stored) = self
            .repositories
            .freights
            .find(actor.company_id(), freight_id)
            .await?
        else {
            return Ok(false);
        };
        let title = title_of(
            &self.repositories,
            actor.company_id(),
            TitleOrigin::Freight(freight_id),
        )
        .await?;
        if undo_title(title, cause.because(ReversalReason::FreightUndone), changes)? {
            return Ok(true);
        }
        let mut freight = stored.clone();
        freight.remove();
        changes.actions.push(
            ActionPerformed::new(actor, ACTION_FREIGHT, "freight", freight_id)
                .before(freight_json(&stored))
                .after(json!({
                    "freight": freight_json(&freight),
                    "input_purchase_id": purchase.id(),
                    "reversals": reversals_json(changes),
                }))
                .subject_ids([freight.carrier_id()]),
        );
        changes.freights.push(Stored::Changed(freight));
        Ok(false)
    }
}

fn reverses_an_exit_or_a_sale(own: &[&BalanceChange]) -> bool {
    match own {
        [single] => single.delta > 0,
        _ => {
            own.iter()
                .any(|change| change.owner_id.is_none() && change.delta > 0)
                && own
                    .iter()
                    .any(|change| change.owner_id.is_some() && change.delta < 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::events::PurchaseRequestExpenseChanged;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, inbox, moment, sacks};
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        CORRECTION_OF_UNDONE, CORRECTION_OF_UNDONE_LOAD, RemoveSettlementRequest,
        RemoveSettlementUseCase,
    };
    use crate::application::usecases::undo_check::{UndoTargets, check_undo};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::commercial_status::CommercialStatus;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::producer_note::ProducerNote;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    const SUBSCRIBER: &str = "finance.MovementRegistered";

    fn change(kit: &Kit, owner_id: Option<Uuid>, delta: i64) -> BalanceChange {
        BalanceChange {
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            owner_id,
            harvest_id: Some(kit.harvest.id),
            delta,
        }
    }

    fn movement(
        kit: &Kit,
        kind: MovementKind,
        purpose: Option<TransferPurpose>,
        changes: Vec<BalanceChange>,
    ) -> MovementRegistered {
        MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            price_per_sack: None,
            due_on: None,
            residue_of_ticket_id: None,
            reverses_transfer_purpose: None,
            actor_user_id: None,
            covered_quantity: None,
            movement_id: Uuid::now_v7(),
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            category: "grain".to_string(),
            kind,
            transfer_purpose: purpose,
            counterparty_id: None,
            source_ticket_id: None,
            input_purchase_id: None,
            purchase_id: None,
            reverses_id: None,
            occurred_at: moment("2026-03-10T15:00:00Z"),
            changes,
        }
    }

    fn reversal_of(original: &MovementRegistered) -> MovementRegistered {
        MovementRegistered {
            movement_id: Uuid::now_v7(),
            kind: MovementKind::Reversal,
            transfer_purpose: None,
            covered_quantity: None,
            reverses_id: Some(original.movement_id),
            occurred_at: Utc::now(),
            changes: original
                .changes
                .iter()
                .map(|change| BalanceChange {
                    delta: -change.delta,
                    ..change.clone()
                })
                .collect(),
            ..original.clone()
        }
    }

    async fn apply(
        kit: &Kit,
        movement: MovementRegistered,
    ) -> Result<MovementOutcome, UseCaseError> {
        ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.system(),
                ApplyMovementRequest {
                    movement,
                    inbox: inbox(SUBSCRIBER),
                },
            )
            .await
            .map(|response| response.data)
    }

    async fn may_undo(kit: &Kit, original: &MovementRegistered) -> bool {
        let targets = UndoTargets {
            movement_ids: vec![original.movement_id],
            ..UndoTargets::default()
        };
        match check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await
        {
            Ok(_) => true,
            Err(UseCaseError::Detailed(refusal)) if refusal.code == "title_has_settlements" => {
                false
            }
            Err(other) => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn an_exit_from_the_company_stock_is_a_pending_sale_to_the_counterparty() {
        let kit = Kit::new();
        let exit = MovementRegistered {
            counterparty_id: Some(kit.buyer),
            source_ticket_id: Some(Uuid::now_v7()),
            occurred_at: moment("2026-03-11T01:00:00Z"),
            ..movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, None, -sacks(300))],
            )
        };

        let outcome = apply(&kit, exit.clone()).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(outcome, MovementOutcome::SaleRegistered(sale.id()));
        assert_eq!(sale.buyer_id(), Some(kit.buyer));
        assert_eq!(sale.quantity(), sacks(300));
        assert_eq!(sale.sold_on(), date("2026-03-10"));
        assert_eq!(sale.harvest_id(), Some(kit.harvest.id));
        assert_eq!(sale.ticket_id(), exit.source_ticket_id);
        assert_eq!(sale.status(), CommercialStatus::Pending);
        assert_eq!(kit.store.action_names(), ["finance.sale.apply_movement"]);
    }

    #[tokio::test]
    async fn an_exit_from_a_producer_is_a_withdrawal_charged_by_the_fee() {
        let kit = Kit::new();
        kit.settings(Some(350));
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, Some(kit.producer), -sacks(300))],
        );

        apply(&kit, exit).await.unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.producer_id(), kit.producer);
        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        let title = &kit.store.live_titles()[0];
        assert_eq!(title.amount(), 105_000);
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
    }

    #[tokio::test]
    async fn a_load_over_two_harvests_is_charged_as_a_single_withdrawal() {
        let kit = Kit::new();
        kit.settings(Some(100));
        let ticket_id = Uuid::now_v7();
        let part = |ticket_id| MovementRegistered {
            source_ticket_id: Some(ticket_id),
            ..movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, Some(kit.producer), -30_300)],
            )
        };

        apply(&kit, part(ticket_id)).await.unwrap();
        apply(&kit, part(ticket_id)).await.unwrap();
        apply(&kit, part(Uuid::now_v7())).await.unwrap();

        let mut amounts: Vec<i64> = kit
            .store
            .live_titles()
            .iter()
            .map(|title| title.amount())
            .collect();
        amounts.sort_unstable();
        assert_eq!(amounts, [50, 51, 51]);
    }

    async fn service_contract(kit: &Kit, measured_sacks: i64) -> Uuid {
        let mut request = crate::application::usecases::service_contract::fixtures::request(kit);
        request.delivery_from = date("2026-03-01");
        request.delivery_until = date("2026-03-05");
        let contract =
            crate::application::usecases::service_contract::fixtures::registered_with(kit, request)
                .await
                .id();
        measure(kit, contract, measured_sacks);
        contract
    }

    fn measure(kit: &Kit, contract: Uuid, measured_sacks: i64) {
        use crate::enterprise::entities::service_ticket_link::ServiceTicketLink;
        kit.store.seed(|state| {
            state.service_links.push(ServiceTicketLink::new(
                kit.company_id,
                contract,
                Uuid::now_v7(),
                sacks(measured_sacks),
            ))
        });
    }

    fn exit_on(kit: &Kit, at: &str) -> MovementRegistered {
        exit_of(kit, at, 300)
    }

    fn exit_of(kit: &Kit, at: &str, sacks_count: i64) -> MovementRegistered {
        MovementRegistered {
            occurred_at: moment(at),
            ..movement(
                kit,
                MovementKind::Exit,
                None,
                vec![change(kit, Some(kit.producer), -sacks(sacks_count))],
            )
        }
    }

    fn shares(kit: &Kit, index: usize) -> Vec<(Uuid, i64, i16)> {
        kit.store.state().withdrawals[index]
            .waiver()
            .active()
            .iter()
            .map(|share| (share.target_id(), share.quantity(), share.position()))
            .collect()
    }

    #[tokio::test]
    async fn a_withdrawal_inside_the_remaining_and_the_window_is_waived_without_a_fee() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 400).await;

        apply(&kit, exit_on(&kit, "2026-03-20T15:00:00Z"))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.waived_by_service_contract_id(), Some(contract));
        assert_eq!(withdrawal.waived_quantity(), sacks(300));
        assert_eq!(withdrawal.charged_quantity(), 0);
        assert_eq!(shares(&kit, 0), vec![(contract, sacks(300), 1)]);
        assert!(kit.store.titles().is_empty());
        let after = kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(
            after["withdrawal"]["waived_by_service_contract_id"],
            serde_json::json!(contract)
        );
        assert_eq!(
            after["withdrawal"]["waived_quantity"],
            serde_json::json!(sacks(300))
        );
        assert_eq!(
            after["withdrawal"]["charged_quantity"],
            serde_json::json!(0)
        );
        assert_eq!(
            after["withdrawal"]["waiver_allocations"][0]["service_contract_id"],
            serde_json::json!(contract)
        );
    }

    #[tokio::test]
    async fn the_excess_over_the_remaining_pays_the_settings_fee() {
        let kit = Kit::new();
        kit.settings(Some(200));
        let contract = service_contract(&kit, 100).await;

        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 150))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.waived_quantity(), sacks(100));
        assert_eq!(withdrawal.charged_quantity(), sacks(50));
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 200);
        assert_eq!(withdrawal.charge().unwrap().value(), 10_000);
        assert_eq!(withdrawal.waived_by_service_contract_id(), Some(contract));
        assert_eq!(kit.store.live_titles()[0].amount(), 10_000);
    }

    #[tokio::test]
    async fn a_partly_waived_withdrawal_without_a_settings_fee_waits() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 100).await;

        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 150))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
        assert_eq!(withdrawal.charge(), None);
        assert_eq!(shares(&kit, 0), vec![(contract, sacks(100), 1)]);
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn the_waiver_spills_over_to_the_next_contract_oldest_first() {
        let kit = Kit::new();
        let older = service_contract(&kit, 40).await;
        let newer = service_contract(&kit, 100).await;

        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 70))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(
            shares(&kit, 0),
            vec![(older, sacks(40), 1), (newer, sacks(30), 2)]
        );
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.waived_by_service_contract_id(), Some(older));
    }

    #[tokio::test]
    async fn a_withdrawal_above_every_remaining_is_charged_only_the_rest() {
        let kit = Kit::new();
        kit.settings(Some(200));
        service_contract(&kit, 40).await;
        service_contract(&kit, 100).await;

        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 160))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.waived_quantity(), sacks(140));
        assert_eq!(withdrawal.charged_quantity(), sacks(20));
        assert_eq!(withdrawal.charge().unwrap().value(), 4_000);
    }

    #[tokio::test]
    async fn a_second_withdrawal_takes_only_what_the_first_left() {
        let kit = Kit::new();
        kit.settings(Some(200));
        let contract = service_contract(&kit, 100).await;

        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 70))
            .await
            .unwrap();
        apply(&kit, exit_of(&kit, "2026-03-03T15:00:00Z", 70))
            .await
            .unwrap();

        assert_eq!(shares(&kit, 1), vec![(contract, sacks(30), 1)]);
        assert_eq!(
            kit.store.state().withdrawals[1].charge().unwrap().value(),
            8_000
        );
    }

    #[tokio::test]
    async fn the_window_includes_thirty_days_after_the_period_and_not_one_more() {
        let kit = Kit::new();
        kit.settings(Some(350));
        let contract = service_contract(&kit, 1_000).await;

        apply(&kit, exit_on(&kit, "2026-04-04T15:00:00Z"))
            .await
            .unwrap();
        apply(&kit, exit_on(&kit, "2026-04-05T15:00:00Z"))
            .await
            .unwrap();
        apply(&kit, exit_on(&kit, "2026-02-28T15:00:00Z"))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(
            state.withdrawals[0].waived_by_service_contract_id(),
            Some(contract)
        );
        assert_eq!(state.withdrawals[1].waived_by_service_contract_id(), None);
        assert_eq!(state.withdrawals[1].charge().unwrap().value(), 105_000);
        assert_eq!(state.withdrawals[2].waived_by_service_contract_id(), None);
    }

    #[tokio::test]
    async fn the_window_is_read_on_the_brasilia_date() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 1_000).await;

        apply(&kit, exit_on(&kit, "2026-04-05T02:30:00Z"))
            .await
            .unwrap();

        assert_eq!(
            kit.store.state().withdrawals[0].waived_by_service_contract_id(),
            Some(contract)
        );
    }

    #[tokio::test]
    async fn another_harvest_is_waived_and_another_product_pays() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 1_000).await;
        let mut other_harvest = exit_on(&kit, "2026-03-02T15:00:00Z");
        other_harvest.changes[0].harvest_id = Some(Uuid::now_v7());
        let other_product = MovementRegistered {
            product_id: Uuid::now_v7(),
            ..exit_on(&kit, "2026-03-02T15:00:00Z")
        };

        apply(&kit, other_harvest).await.unwrap();
        apply(&kit, other_product).await.unwrap();

        let state = kit.store.state();
        assert_eq!(
            state.withdrawals[0].waived_by_service_contract_id(),
            Some(contract)
        );
        assert_eq!(state.withdrawals[1].waived_by_service_contract_id(), None);
        assert_eq!(state.withdrawals[1].status(), CommercialStatus::Pending);
    }

    #[tokio::test]
    async fn a_closed_contract_still_waives_and_a_removed_one_never() {
        let kit = Kit::new();
        kit.settings(Some(350));
        let contract = service_contract(&kit, 1_000).await;
        kit.store.seed(|state| state.service_contracts[0].close());

        apply(&kit, exit_on(&kit, "2026-03-10T15:00:00Z"))
            .await
            .unwrap();
        kit.store.seed(|state| state.service_contracts[0].remove());
        apply(&kit, exit_on(&kit, "2026-03-11T15:00:00Z"))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(
            state.withdrawals[0].waived_by_service_contract_id(),
            Some(contract)
        );
        assert_eq!(state.withdrawals[1].waived_by_service_contract_id(), None);
        assert_eq!(state.withdrawals[1].charge().unwrap().value(), 105_000);
    }

    #[tokio::test]
    async fn nothing_measured_waives_nothing() {
        let kit = Kit::new();
        service_contract(&kit, 0).await;

        apply(&kit, exit_on(&kit, "2026-03-02T15:00:00Z"))
            .await
            .unwrap();

        let withdrawal = kit.store.state().withdrawals[0].clone();
        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
        assert_eq!(withdrawal.waived_by_service_contract_id(), None);
        assert!(withdrawal.waiver().active().is_empty());
    }

    fn entry_of(kit: &Kit, ticket_id: Uuid, grams: i64) -> MovementRegistered {
        MovementRegistered {
            source_ticket_id: Some(ticket_id),
            ..movement(
                kit,
                MovementKind::Entry,
                None,
                vec![change(kit, Some(kit.producer), grams)],
            )
        }
    }

    fn charged(kit: &Kit) -> Vec<(i64, &'static str)> {
        kit.store
            .state()
            .shortfall_charges
            .iter()
            .map(|charge| (charge.quantity(), charge.status().as_str()))
            .collect()
    }

    async fn waived_and_measured(kit: &Kit) -> (Uuid, Uuid) {
        let contract = service_contract(kit, 300).await;
        apply(kit, exit_on(kit, "2026-03-02T15:00:00Z"))
            .await
            .unwrap();
        let ticket_id = kit.store.state().service_links[0].ticket_id();
        (contract, ticket_id)
    }

    #[tokio::test]
    async fn a_correction_down_charges_the_shortfall_and_records_the_entry() {
        let kit = Kit::new();
        let (_, ticket_id) = waived_and_measured(&kit).await;
        let entry = entry_of(&kit, ticket_id, sacks(250));

        let outcome = apply(&kit, entry.clone()).await.unwrap();

        let state = kit.store.state();
        assert_eq!(
            outcome,
            MovementOutcome::LinkMeasured(state.service_links[0].id())
        );
        assert_eq!(state.service_links[0].measured_grams(), sacks(250));
        assert_eq!(
            state.service_links[0].entry_movement_id(),
            Some(entry.movement_id)
        );
        let charge = &state.shortfall_charges[0];
        assert_eq!(charge.quantity(), sacks(50));
        assert_eq!(charge.origin().as_str(), "ticket_corrected");
        assert_eq!(charge.ticket_id(), ticket_id);
        assert_eq!(charge.created_by(), None);
        assert!(
            state
                .actions
                .iter()
                .any(|action| action.action == "finance.service_ticket_link.measure")
        );
    }

    #[tokio::test]
    async fn a_reverted_ticket_measures_zero_and_its_repost_at_the_same_weight_cancels_the_charges()
    {
        let kit = Kit::new();
        let (_, ticket_id) = waived_and_measured(&kit).await;
        let entry = entry_of(&kit, ticket_id, sacks(300));
        apply(&kit, entry.clone()).await.unwrap();
        assert!(kit.store.state().shortfall_charges.is_empty());

        apply(&kit, reversal_of(&entry)).await.unwrap();
        assert_eq!(charged(&kit), [(sacks(300), "pending")]);
        assert_eq!(kit.store.state().service_links[0].measured_grams(), 0);
        assert_eq!(
            kit.store.state().service_links[0].entry_movement_id(),
            Some(entry.movement_id)
        );

        apply(&kit, entry_of(&kit, ticket_id, sacks(300)))
            .await
            .unwrap();
        assert_eq!(charged(&kit), [(sacks(300), "canceled")]);
        let state = kit.store.state();
        let subject = state.shortfall_charges[0].cancel_subject().unwrap();
        assert_eq!(subject.cause.as_str(), "ticket_corrected_up");
        assert_eq!(subject.ticket_id, Some(ticket_id));
    }

    #[tokio::test]
    async fn a_repost_at_a_lower_weight_reduces_the_charge() {
        let kit = Kit::new();
        let (_, ticket_id) = waived_and_measured(&kit).await;
        let entry = entry_of(&kit, ticket_id, sacks(300));
        apply(&kit, entry.clone()).await.unwrap();
        apply(&kit, reversal_of(&entry)).await.unwrap();

        apply(&kit, entry_of(&kit, ticket_id, sacks(280)))
            .await
            .unwrap();

        assert_eq!(charged(&kit), [(sacks(20), "pending")]);
        let state = kit.store.state();
        assert_eq!(state.shortfall_charges[0].original_quantity(), sacks(300));
        assert_eq!(state.shortfall_reductions[0].quantity_after, sacks(20));
        assert_eq!(
            state.shortfall_reductions[0].cause.as_str(),
            "ticket_corrected_up"
        );
    }

    #[tokio::test]
    async fn the_reversal_of_an_older_entry_or_an_unlinked_ticket_changes_nothing() {
        let kit = Kit::new();
        let (_, ticket_id) = waived_and_measured(&kit).await;
        let old = entry_of(&kit, ticket_id, sacks(300));
        apply(&kit, entry_of(&kit, ticket_id, sacks(300)))
            .await
            .unwrap();

        let stale = apply(&kit, reversal_of(&old)).await.unwrap();
        let unlinked = apply(&kit, entry_of(&kit, Uuid::now_v7(), sacks(10)))
            .await
            .unwrap();

        assert_eq!(stale, MovementOutcome::Ignored);
        assert_eq!(unlinked, MovementOutcome::Ignored);
        assert_eq!(
            kit.store.state().service_links[0].measured_grams(),
            sacks(300)
        );
        assert!(kit.store.state().shortfall_charges.is_empty());
    }

    #[tokio::test]
    async fn an_entry_of_another_owner_measures_zero() {
        let kit = Kit::new();
        let (_, ticket_id) = waived_and_measured(&kit).await;
        let entry = MovementRegistered {
            source_ticket_id: Some(ticket_id),
            ..movement(
                &kit,
                MovementKind::Entry,
                None,
                vec![change(&kit, Some(kit.buyer), sacks(300))],
            )
        };

        apply(&kit, entry).await.unwrap();

        assert_eq!(charged(&kit), [(sacks(300), "pending")]);
    }

    #[tokio::test]
    async fn a_reverted_waived_withdrawal_cancels_the_pending_charge_with_its_reversal() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 300).await;
        let exit = exit_on(&kit, "2026-03-02T15:00:00Z");
        apply(&kit, exit.clone()).await.unwrap();
        let ticket_id = kit.store.state().service_links[0].ticket_id();
        apply(&kit, entry_of(&kit, ticket_id, sacks(200)))
            .await
            .unwrap();
        assert_eq!(charged(&kit), [(sacks(100), "pending")]);
        let reversal = reversal_of(&exit);

        apply(&kit, reversal.clone()).await.unwrap();

        assert_eq!(charged(&kit), [(sacks(100), "canceled")]);
        let state = kit.store.state();
        let subject = state.shortfall_charges[0].cancel_subject().unwrap();
        assert_eq!(subject.cause.as_str(), "withdrawal_reversed");
        assert_eq!(subject.withdrawal_id, Some(state.withdrawals[0].id()));
        assert_eq!(subject.movement_id, Some(reversal.movement_id));
        assert_eq!(state.shortfall_charges[0].service_contract_id(), contract);
    }

    #[tokio::test]
    async fn a_reverted_waived_withdrawal_keeps_its_allocations_and_returns_its_sacks() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 300).await;
        let first = exit_on(&kit, "2026-03-02T15:00:00Z");
        apply(&kit, first.clone()).await.unwrap();

        apply(&kit, reversal_of(&first)).await.unwrap();
        apply(&kit, exit_on(&kit, "2026-03-03T15:00:00Z"))
            .await
            .unwrap();

        assert_eq!(shares(&kit, 0), vec![(contract, sacks(300), 1)]);
        assert_eq!(shares(&kit, 1), vec![(contract, sacks(300), 1)]);
        let state = kit.store.state();
        assert!(state.withdrawals[0].is_undone());
        assert_eq!(state.withdrawals[1].charged_quantity(), 0);
    }

    #[tokio::test]
    async fn the_remaining_of_another_company_is_never_used() {
        let kit = Kit::new();
        let contract = service_contract(&kit, 1_000).await;
        kit.store.seed(|state| {
            let link = state.service_links.pop().unwrap();
            state.service_links.push(
                crate::enterprise::entities::service_ticket_link::ServiceTicketLink::new(
                    Uuid::now_v7(),
                    contract,
                    link.ticket_id(),
                    link.measured_grams(),
                ),
            );
        });

        apply(&kit, exit_on(&kit, "2026-03-02T15:00:00Z"))
            .await
            .unwrap();

        assert_eq!(
            kit.store.state().withdrawals[0].waived_by_service_contract_id(),
            None
        );
    }

    #[tokio::test]
    async fn a_member_cancel_of_a_waived_withdrawal_returns_its_sacks_and_keeps_its_allocations() {
        use crate::application::usecases::withdrawal::cancel::{
            CancelWithdrawalRequest, CancelWithdrawalUseCase,
        };
        let kit = Kit::new();
        kit.settings(Some(200));
        let contract = service_contract(&kit, 100).await;
        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 100))
            .await
            .unwrap();
        let first = kit.store.state().withdrawals[0].id();

        CancelWithdrawalUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["withdrawal:update"]),
                CancelWithdrawalRequest { id: first },
            )
            .await
            .unwrap();
        apply(&kit, exit_of(&kit, "2026-03-03T15:00:00Z", 100))
            .await
            .unwrap();

        assert_eq!(shares(&kit, 0), vec![(contract, sacks(100), 1)]);
        assert_eq!(shares(&kit, 1), vec![(contract, sacks(100), 1)]);
        assert!(kit.store.live_titles().is_empty());
        let state = kit.store.state();
        assert_eq!(state.withdrawals[0].status(), CommercialStatus::Canceled);
        assert_eq!(state.withdrawals[0].waived_quantity(), sacks(100));
        assert_eq!(state.withdrawals[1].charged_quantity(), 0);
        assert_eq!(state.withdrawals[1].charge().unwrap().value(), 0);
    }

    #[tokio::test]
    async fn a_fee_set_later_on_a_partly_waived_withdrawal_values_only_the_charged_quantity() {
        use crate::application::usecases::withdrawal::update::{
            UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
        };
        let kit = Kit::new();
        let contract = service_contract(&kit, 100).await;
        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 150))
            .await
            .unwrap();
        let id = kit.store.state().withdrawals[0].id();

        let updated = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["withdrawal:update"]),
                UpdateWithdrawalRequest {
                    id,
                    fee_per_sack: Some(200),
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(updated.status(), CommercialStatus::Priced);
        assert_eq!(updated.charge().unwrap().value(), 10_000);
        assert_eq!(updated.waived_quantity(), sacks(100));
        assert_eq!(shares(&kit, 0), vec![(contract, sacks(100), 1)]);
        assert_eq!(kit.store.live_titles()[0].amount(), 10_000);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.before.unwrap()["waived_quantity"],
            serde_json::json!(sacks(100))
        );
        assert_eq!(
            action.after.unwrap()["withdrawal"]["charged_quantity"],
            serde_json::json!(sacks(50))
        );
    }

    #[tokio::test]
    async fn a_contract_measured_below_its_waived_sacks_is_skipped_and_the_next_one_covers() {
        let kit = Kit::new();
        let short = service_contract(&kit, 100).await;
        let next = service_contract(&kit, 100).await;
        apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 100))
            .await
            .unwrap();
        kit.store.seed(|state| {
            state
                .service_links
                .retain(|link| link.service_contract_id() != short);
            state.service_links.push(
                crate::enterprise::entities::service_ticket_link::ServiceTicketLink::new(
                    kit.company_id,
                    short,
                    Uuid::now_v7(),
                    sacks(60),
                ),
            );
        });

        apply(&kit, exit_of(&kit, "2026-03-03T15:00:00Z", 30))
            .await
            .unwrap();

        assert_eq!(shares(&kit, 1), vec![(next, sacks(30), 1)]);
    }

    mod beyond_the_balance {
        use super::*;
        use crate::application::usecases::withdrawal::cancel::{
            CancelWithdrawalRequest, CancelWithdrawalUseCase,
        };
        use crate::application::usecases::withdrawal::update::{
            UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
        };
        use crate::enterprise::entities::settings::Settings;

        fn exit(kit: &Kit, taken: i64, covered: i64) -> MovementRegistered {
            MovementRegistered {
                covered_quantity: Some(sacks(covered)),
                ..exit_of(kit, "2026-03-02T15:00:00Z", taken)
            }
        }

        fn withdrawal(kit: &Kit, index: usize) -> Withdrawal {
            kit.store.state().withdrawals[index].clone()
        }

        fn bills(kit: &Kit) -> Vec<i64> {
            let mut amounts: Vec<i64> = kit
                .store
                .active_titles()
                .iter()
                .map(|title| title.amount())
                .collect();
            amounts.sort_unstable();
            amounts
        }

        async fn set_fee(kit: &Kit, index: usize, fee: i64) {
            UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withdrawal:update"]),
                    UpdateWithdrawalRequest {
                        id: withdrawal(kit, index).id(),
                        fee_per_sack: Some(fee),
                    },
                )
                .await
                .unwrap();
        }

        #[tokio::test]
        async fn the_fee_is_only_on_the_grain_that_was_his() {
            let kit = Kit::new();
            kit.settings(Some(200));

            apply(&kit, exit(&kit, 500, 400)).await.unwrap();

            let stored = withdrawal(&kit, 0);
            assert_eq!(stored.quantity(), sacks(500));
            assert_eq!(stored.charge().unwrap().fee_per_sack(), 200);
            assert_eq!(stored.uncovered_quantity(), sacks(100));
            assert_eq!(bills(&kit), [80_000]);
            let after = kit.store.actions().pop().unwrap().after.unwrap();
            assert_eq!(after["withdrawal"]["quantity"], sacks(500));
            assert_eq!(after["withdrawal"]["covered_quantity"], sacks(400));
            assert_eq!(after["withdrawal"]["charged_quantity"], sacks(400));
        }

        #[tokio::test]
        async fn grain_that_was_never_his_makes_no_bill_and_never_waits_for_a_fee() {
            for fee in [None, Some(200)] {
                let kit = Kit::new();
                kit.settings(fee);

                apply(&kit, exit(&kit, 100, 0)).await.unwrap();

                let stored = withdrawal(&kit, 0);
                assert_eq!(stored.status(), CommercialStatus::Priced);
                assert_eq!(stored.charge().unwrap().value(), 0);
                assert_eq!(stored.uncovered_quantity(), sacks(100));
                assert!(kit.store.titles().is_empty());
            }
        }

        #[tokio::test]
        async fn an_event_without_the_covered_quantity_charges_the_whole_withdrawal() {
            let kit = Kit::new();
            kit.settings(Some(200));

            apply(&kit, exit_of(&kit, "2026-03-02T15:00:00Z", 500))
                .await
                .unwrap();

            assert_eq!(withdrawal(&kit, 0).covered_quantity(), None);
            assert_eq!(bills(&kit), [100_000]);
        }

        #[tokio::test]
        async fn each_covered_part_of_a_load_is_charged_once() {
            for same_ticket in [true, false] {
                let kit = Kit::new();
                kit.settings(Some(200));
                let ticket_id = Uuid::now_v7();

                for (taken, covered) in [(300, 300), (200, 100), (50, 0)] {
                    let part = MovementRegistered {
                        source_ticket_id: Some(if same_ticket {
                            ticket_id
                        } else {
                            Uuid::now_v7()
                        }),
                        ..exit(&kit, taken, covered)
                    };
                    apply(&kit, part).await.unwrap();
                }

                assert_eq!(bills(&kit), [20_000, 60_000]);
                set_fee(&kit, 1, 300).await;
                assert_eq!(bills(&kit), [30_000, 60_000]);
            }
        }

        #[tokio::test]
        async fn the_service_contracts_waiver_is_used_only_by_the_covered_sacks() {
            let kit = Kit::new();
            kit.settings(Some(200));
            let contract = service_contract(&kit, 450).await;

            apply(&kit, exit(&kit, 500, 400)).await.unwrap();
            apply(&kit, exit(&kit, 200, 150)).await.unwrap();

            assert_eq!(shares(&kit, 0), vec![(contract, sacks(400), 1)]);
            assert_eq!(withdrawal(&kit, 0).charged_quantity(), 0);
            assert_eq!(withdrawal(&kit, 0).uncovered_quantity(), sacks(100));
            assert_eq!(shares(&kit, 1), vec![(contract, sacks(50), 1)]);
            assert_eq!(withdrawal(&kit, 1).charged_quantity(), sacks(100));
            assert_eq!(bills(&kit), [20_000]);
        }

        #[tokio::test]
        async fn a_fee_changed_afterwards_leaves_the_uncovered_grain_out() {
            let kit = Kit::new();
            kit.settings(Some(200));
            apply(&kit, exit(&kit, 500, 400)).await.unwrap();
            apply(&kit, exit(&kit, 100, 0)).await.unwrap();

            set_fee(&kit, 0, 300).await;
            set_fee(&kit, 1, 300).await;

            assert_eq!(bills(&kit), [120_000]);
            assert_eq!(withdrawal(&kit, 0).uncovered_quantity(), sacks(100));
            assert_eq!(withdrawal(&kit, 1).charge().unwrap().fee_per_sack(), 0);
        }

        #[tokio::test]
        async fn a_shareholder_pays_nothing_and_a_fee_typed_by_hand_is_on_what_was_his() {
            let kit = Kit::new();
            let mut settings = Settings::defaults(kit.company_id);
            settings.set_drying_cleaning_fee(200).unwrap();
            settings.set_shareholders(vec![kit.producer]);
            kit.store.seed(|state| state.settings = vec![settings]);

            apply(&kit, exit(&kit, 500, 400)).await.unwrap();
            assert!(kit.store.titles().is_empty());
            assert_eq!(withdrawal(&kit, 0).uncovered_quantity(), sacks(100));

            set_fee(&kit, 0, 200).await;
            assert_eq!(bills(&kit), [80_000]);
        }

        #[tokio::test]
        async fn not_charging_and_undoing_give_back_the_whole_bill_and_the_waiver() {
            for by_the_member in [true, false] {
                let kit = Kit::new();
                kit.settings(Some(200));
                let contract = service_contract(&kit, 100).await;
                let taken = exit(&kit, 500, 400);
                apply(&kit, taken.clone()).await.unwrap();
                assert_eq!(bills(&kit), [60_000]);

                if by_the_member {
                    CancelWithdrawalUseCase::new(kit.repositories.clone())
                        .handle(
                            &kit.member(&["withdrawal:update"]),
                            CancelWithdrawalRequest {
                                id: withdrawal(&kit, 0).id(),
                            },
                        )
                        .await
                        .unwrap();
                } else {
                    apply(&kit, reversal_of(&taken)).await.unwrap();
                }

                assert_eq!(withdrawal(&kit, 0).status(), CommercialStatus::Canceled);
                assert!(bills(&kit).is_empty());
                assert_eq!(kit.store.live_titles().len(), 1);
                apply(&kit, exit(&kit, 100, 100)).await.unwrap();
                assert_eq!(shares(&kit, 1), vec![(contract, sacks(100), 1)]);
                assert!(bills(&kit).is_empty());
            }
        }
    }

    mod shareholder_fee_free {
        use super::*;
        use crate::application::usecases::settings::update::{
            UpdateSettingsRequest, UpdateSettingsUseCase,
        };
        use crate::application::usecases::withdrawal::cancel::{
            CancelWithdrawalRequest, CancelWithdrawalUseCase,
        };
        use crate::application::usecases::withdrawal::update::{
            UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
        };
        use crate::enterprise::entities::settings::Settings;
        use crate::enterprise::value_objects::fee_exemption::FeeExemption;

        fn settings(kit: &Kit, fee: Option<i64>, shareholders: Vec<Uuid>, on: bool) {
            let mut settings = Settings::defaults(kit.company_id);
            if let Some(fee) = fee {
                settings.set_drying_cleaning_fee(fee).unwrap();
            }
            settings.set_shareholders(shareholders);
            settings.set_shareholder_withdrawals_fee_free(on);
            kit.store.seed(|state| {
                state
                    .settings
                    .retain(|stored| stored.company_id() != kit.company_id);
                state.settings.push(settings);
            });
        }

        fn exit(kit: &Kit, producer: Uuid, sacks_count: i64) -> MovementRegistered {
            movement(
                kit,
                MovementKind::Exit,
                None,
                vec![change(kit, Some(producer), -sacks(sacks_count))],
            )
        }

        fn last(kit: &Kit) -> crate::enterprise::entities::withdrawal::Withdrawal {
            kit.store.state().withdrawals.last().unwrap().clone()
        }

        #[tokio::test]
        async fn a_shareholder_pays_no_fee_whatever_the_old_switch_says() {
            let kit = Kit::new();

            for on in [false, true] {
                settings(&kit, Some(150), vec![kit.producer], on);
                apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();

                let withdrawal = last(&kit);
                assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
                assert_eq!(withdrawal.charge().unwrap().value(), 0);
            }
            assert!(kit.store.live_titles().is_empty());
        }

        #[tokio::test]
        async fn a_shareholders_withdrawal_is_priced_at_zero_with_no_receivable_and_the_mark_audited()
         {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![kit.producer], false);

            let outcome = apply(&kit, exit(&kit, kit.producer, 600)).await.unwrap();

            let withdrawal = last(&kit);
            assert_eq!(
                outcome,
                MovementOutcome::WithdrawalRegistered(withdrawal.id())
            );
            assert_eq!(withdrawal.status(), CommercialStatus::Priced);
            assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
            assert_eq!(withdrawal.charge().unwrap().value(), 0);
            assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
            assert!(kit.store.titles().is_empty());
            let action = kit.store.actions().pop().unwrap();
            assert_eq!(action.action, ACTION_WITHDRAWAL);
            assert_eq!(action.subject_ids, [kit.producer]);
            let after = action.after.unwrap();
            assert_eq!(after["withdrawal"]["fee_exemption"], "shareholder");
            assert_eq!(after["title_id"], serde_json::Value::Null);
        }

        #[tokio::test]
        async fn a_producer_who_isnt_a_shareholder_pays_the_fee() {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![kit.buyer], false);

            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();

            let withdrawal = last(&kit);
            assert_eq!(withdrawal.fee_exemption(), None);
            assert_eq!(withdrawal.charge().unwrap().value(), 15_000);
            assert_eq!(kit.store.live_titles()[0].amount(), 15_000);
            let after = kit.store.actions().pop().unwrap().after.unwrap();
            assert_eq!(
                after["withdrawal"]["fee_exemption"],
                serde_json::Value::Null
            );
        }

        #[tokio::test]
        async fn without_a_settings_fee_a_shareholders_withdrawal_is_priced_at_zero_not_pending() {
            let kit = Kit::new();
            settings(&kit, None, vec![kit.producer], false);

            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();

            let withdrawal = last(&kit);
            assert_eq!(withdrawal.status(), CommercialStatus::Priced);
            assert_eq!(withdrawal.charge().unwrap().value(), 0);
            assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
        }

        #[tokio::test]
        async fn a_shareholder_with_a_service_contract_takes_no_waiver_and_leaves_its_remaining() {
            let kit = Kit::new();
            let contract = service_contract(&kit, 300).await;
            settings(&kit, Some(150), vec![kit.producer], false);

            let first = exit_of(&kit, "2026-03-02T15:00:00Z", 300);
            apply(&kit, first.clone()).await.unwrap();

            let withdrawal = last(&kit);
            assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
            assert!(withdrawal.waiver().active().is_empty());
            assert_eq!(withdrawal.waived_quantity(), 0);
            assert_eq!(withdrawal.waived_by_service_contract_id(), None);
            let balances = kit
                .repositories
                .service_contracts
                .waiver_balances(
                    kit.company_id,
                    kit.producer,
                    kit.soybean.id,
                    withdrawal.withdrawn_on(),
                )
                .await
                .unwrap();
            assert_eq!(balances[0].service_contract_id, contract);
            assert_eq!(balances[0].remaining, sacks(300));

            apply(&kit, reversal_of(&first)).await.unwrap();
            assert_eq!(
                kit.store.state().withdrawals[0].status(),
                CommercialStatus::Canceled
            );
            assert!(kit.store.state().shortfall_charges.is_empty());
        }

        #[tokio::test]
        async fn a_shareholder_added_or_removed_later_changes_only_the_withdrawals_created_after() {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![], false);
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            let before = last(&kit);

            settings(&kit, Some(150), vec![kit.producer], false);
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            let exempt = last(&kit);
            settings(&kit, Some(150), vec![], false);
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            let after = last(&kit);

            let state = kit.store.state();
            assert_eq!(state.withdrawals[0], before);
            assert_eq!(before.charge().unwrap().value(), 15_000);
            assert_eq!(state.withdrawals[1], exempt);
            assert_eq!(exempt.fee_exemption(), Some(FeeExemption::Shareholder));
            assert_eq!(after.fee_exemption(), None);
            assert_eq!(after.charge().unwrap().value(), 15_000);
        }

        #[tokio::test]
        async fn a_settings_fee_set_afterwards_prices_only_the_pending_withdrawals() {
            let kit = Kit::new();
            settings(&kit, None, vec![kit.producer], false);
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            apply(&kit, exit(&kit, kit.buyer, 100)).await.unwrap();

            UpdateSettingsUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSettingsRequest {
                        withdrawal_markup_per_sack: None,
                        drying_cleaning_fee_per_sack: Some(150),
                        shareholder_ids: None,
                        buyer_payment_business_days: None,
                        producer_payment_business_days: None,
                        shortfall_charge_term_business_days: None,
                        shareholder_withdrawals_fee_free: None,
                    },
                )
                .await
                .unwrap();

            let titles = kit.store.live_titles().len();
            let state = kit.store.state();
            assert_eq!(state.withdrawals[0].charge().unwrap().value(), 0);
            assert_eq!(
                state.withdrawals[0].fee_exemption(),
                Some(FeeExemption::Shareholder)
            );
            assert_eq!(state.withdrawals[1].charge().unwrap().value(), 15_000);
            assert_eq!(titles, 1);
        }

        #[tokio::test]
        async fn a_fee_typed_by_hand_creates_the_receivable_keeps_the_mark_and_zero_removes_it() {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![kit.producer], false);
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            let id = last(&kit).id();
            let usecase = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone());
            let member = kit.member(&["withdrawal:update"]);

            let charged = usecase
                .handle(
                    &member,
                    UpdateWithdrawalRequest {
                        id,
                        fee_per_sack: Some(200),
                    },
                )
                .await
                .unwrap()
                .data;
            let action = kit.store.actions().pop().unwrap();
            let titles = kit.store.live_titles();
            let zeroed = usecase
                .handle(
                    &member,
                    UpdateWithdrawalRequest {
                        id,
                        fee_per_sack: Some(0),
                    },
                )
                .await
                .unwrap()
                .data;

            assert_eq!(charged.charge().unwrap().value(), 20_000);
            assert_eq!(charged.fee_exemption(), Some(FeeExemption::Shareholder));
            assert_eq!(titles.len(), 1);
            assert_eq!(titles[0].amount(), 20_000);
            assert_eq!(action.action, "finance.withdrawal.update");
            assert_eq!(action.subject_ids, [kit.producer]);
            assert_eq!(action.before.unwrap()["fee_exemption"], "shareholder");
            assert_eq!(
                action.after.unwrap()["withdrawal"]["fee_exemption"],
                "shareholder"
            );
            assert_eq!(zeroed.charge().unwrap().value(), 0);
            assert_eq!(zeroed.fee_exemption(), Some(FeeExemption::Shareholder));
            assert!(kit.store.live_titles().is_empty());
        }

        #[tokio::test]
        async fn reversing_a_shareholders_withdrawal_with_a_settled_hand_typed_fee_ends_it_reverted()
         {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![kit.producer], false);
            let original = exit(&kit, kit.producer, 100);
            apply(&kit, original.clone()).await.unwrap();
            let id = last(&kit).id();
            UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["withdrawal:update"]),
                    UpdateWithdrawalRequest {
                        id,
                        fee_per_sack: Some(200),
                    },
                )
                .await
                .unwrap();
            let mut settled = kit.store.live_titles()[0].clone();
            settled.settle(1, 1_000).unwrap();
            kit.store_title(&settled);

            let outcome = apply(&kit, reversal_of(&original)).await.unwrap();

            let live = kit.store.live_titles();
            let state = kit.store.state();
            assert!(matches!(outcome, MovementOutcome::WithdrawalUndone(_)));
            assert_eq!(state.withdrawals[0].status(), CommercialStatus::Reverted);
            assert_eq!(
                state.withdrawals[0].fee_exemption(),
                Some(FeeExemption::Shareholder)
            );
            assert_eq!(live.len(), 1);
            assert_eq!(live[0].settled(), 1_000);
            assert!(state.shortfall_charges.is_empty());
        }

        #[tokio::test]
        async fn reversing_or_canceling_a_shareholders_withdrawal_ends_it_canceled_with_nothing_to_remove()
         {
            let kit = Kit::new();
            settings(&kit, Some(150), vec![kit.producer], false);
            let reversed = exit(&kit, kit.producer, 100);
            apply(&kit, reversed.clone()).await.unwrap();
            apply(&kit, exit(&kit, kit.producer, 100)).await.unwrap();
            let canceled = last(&kit).id();

            let outcome = apply(&kit, reversal_of(&reversed)).await.unwrap();
            CancelWithdrawalUseCase::new(kit.repositories.clone())
                .handle(
                    &kit.member(&["withdrawal:update"]),
                    CancelWithdrawalRequest { id: canceled },
                )
                .await
                .unwrap();

            assert!(kit.store.titles().is_empty());
            let state = kit.store.state();
            assert!(matches!(outcome, MovementOutcome::WithdrawalUndone(_)));
            assert_eq!(state.withdrawals[0].status(), CommercialStatus::Canceled);
            assert_eq!(state.withdrawals[1].status(), CommercialStatus::Canceled);
            assert!(
                state
                    .withdrawals
                    .iter()
                    .all(|withdrawal| withdrawal.fee_exemption()
                        == Some(FeeExemption::Shareholder))
            );
            assert!(state.shortfall_charges.is_empty());
        }
    }

    #[tokio::test]
    async fn without_a_fee_the_withdrawal_waits() {
        let kit = Kit::new();
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, Some(kit.producer), -sacks(300))],
        );

        apply(&kit, exit).await.unwrap();

        assert_eq!(
            kit.store.state().withdrawals[0].status(),
            CommercialStatus::Pending
        );
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn a_sale_transfer_to_a_producer_takes_the_last_lousa_plus_the_markup() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        kit.board_price(kit.soybean.id, "2026-03-10T17:00:00Z", 12_150);
        let transfer = movement(
            &kit,
            MovementKind::Transfer,
            Some(TransferPurpose::Sale),
            vec![
                change(&kit, None, -sacks(10)),
                change(&kit, Some(kit.producer), sacks(10)),
            ],
        );

        apply(&kit, transfer).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.buyer_id(), Some(kit.producer));
        assert_eq!(sale.items()[0].price_per_sack(), Some(13_150));
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(kit.store.live_titles()[0].amount(), 131_500);
    }

    fn typed_sale(kit: &Kit, price: i64) -> MovementRegistered {
        MovementRegistered {
            price_per_sack: Some(price),
            ..movement(
                kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Sale),
                vec![
                    change(kit, None, -sacks(50)),
                    change(kit, Some(kit.producer), sacks(50)),
                ],
            )
        }
    }

    #[tokio::test]
    async fn a_sale_transfer_with_a_typed_price_charges_it_and_keeps_the_reference() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 6_000);

        apply(&kit, typed_sale(&kit, 6_500)).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.items()[0].price_per_sack(), Some(6_500));
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.grain_debt_action_id(), None);
        assert_eq!(kit.store.live_titles()[0].amount(), 325_000);
        let after = kit.store.actions().pop().unwrap().after.unwrap();
        assert_eq!(after["reference_price_per_sack"], 7_000);
    }

    #[tokio::test]
    async fn a_sale_to_a_producer_is_due_by_the_companys_term_for_buyers() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), Some(30));

        apply(&kit, typed_sale(&kit, 6_500)).await.unwrap();

        assert_eq!(
            kit.store.live_titles()[0].installments()[0].due_on(),
            date("2026-03-12")
        );
    }

    #[tokio::test]
    async fn a_sale_to_a_producer_whose_term_ends_in_a_closed_month_is_due_on_its_day() {
        let kit = Kit::new();
        kit.payment_terms(Some(30), None);
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        apply(&kit, typed_sale(&kit, 6_500)).await.unwrap();

        assert_eq!(
            kit.store.live_titles()[0].installments()[0].due_on(),
            date("2026-03-10")
        );
    }

    #[tokio::test]
    async fn a_typed_sale_transfer_needs_no_lousa() {
        let kit = Kit::new();

        apply(&kit, typed_sale(&kit, 6_500)).await.unwrap();

        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Priced
        );
        assert_eq!(kit.store.live_titles()[0].amount(), 325_000);
    }

    #[tokio::test]
    async fn the_reversal_of_a_typed_sale_undoes_it() {
        let kit = Kit::new();
        let sold = typed_sale(&kit, 6_500);
        apply(&kit, sold.clone()).await.unwrap();

        apply(&kit, reversal_of(&sold)).await.unwrap();

        assert!(kit.store.state().sales[0].is_undone());
        let titles = kit.store.live_titles();
        assert_eq!(titles.len(), 1);
        assert!(titles[0].is_reversed());
        assert_eq!(titles[0].open_amount(), 0);
    }

    fn charge(kit: &Kit, price: Option<i64>, due_on: Option<&str>) -> MovementRegistered {
        MovementRegistered {
            origin: Some(ORIGIN_GRAIN_DEBT.to_string()),
            grain_debt_action_id: Some(Uuid::now_v7()),
            price_per_sack: price,
            due_on: due_on.map(date),
            ..movement(
                kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Sale),
                vec![
                    change(kit, None, -sacks(10)),
                    change(kit, Some(kit.producer), sacks(10)),
                ],
            )
        }
    }

    #[test]
    fn the_grain_debt_origin_is_the_stored_text() {
        assert_eq!(ORIGIN_GRAIN_DEBT, "grain_debt");
    }

    #[tokio::test]
    async fn a_grain_debt_charge_is_priced_at_its_typed_price_with_no_markup() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let movement = charge(&kit, Some(9_000), None);
        let action_id = movement.grain_debt_action_id;

        apply(&kit, movement).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.items()[0].price_per_sack(), Some(9_000));
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.grain_debt_action_id(), action_id);
        let title = &kit.store.live_titles()[0];
        assert_eq!(title.amount(), 90_000);
        assert_eq!(title.installments()[0].due_on(), date("2026-03-10"));
        assert_eq!(title.origin(), TitleOrigin::Sale(sale.id()));
    }

    #[tokio::test]
    async fn a_grain_debt_charge_is_due_on_the_date_it_carries() {
        let kit = Kit::new();

        apply(&kit, charge(&kit, Some(9_000), Some("2026-04-30")))
            .await
            .unwrap();

        assert_eq!(
            kit.store.live_titles()[0].installments()[0].due_on(),
            date("2026-04-30")
        );
    }

    #[tokio::test]
    async fn a_charge_needs_a_lousa_never() {
        let kit = Kit::new();

        apply(&kit, charge(&kit, Some(9_000), None)).await.unwrap();

        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_grain_debt_charge_without_a_date_stays_due_on_its_day_whatever_the_term() {
        let kit = Kit::new();
        kit.payment_terms(Some(2), None);

        apply(&kit, charge(&kit, Some(9_000), None)).await.unwrap();

        assert_eq!(
            kit.store.live_titles()[0].installments()[0].due_on(),
            date("2026-03-10")
        );
    }

    #[tokio::test]
    async fn a_typed_price_without_the_action_or_the_origin_is_ignored_for_the_lousa() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        for movement in [
            MovementRegistered {
                grain_debt_action_id: None,
                ..charge(&kit, Some(1), None)
            },
            MovementRegistered {
                origin: None,
                ..charge(&kit, Some(1), None)
            },
            MovementRegistered {
                origin: Some("ticket_residue".to_string()),
                ..charge(&kit, Some(1), None)
            },
        ] {
            apply(&kit, movement).await.unwrap();
        }

        let state = kit.store.state();
        assert_eq!(state.sales.len(), 3);
        for sale in &state.sales {
            assert_eq!(sale.items()[0].price_per_sack(), Some(13_000));
            assert_eq!(sale.grain_debt_action_id(), None);
        }
    }

    /// As the stock sends it: on the day of the original, with who undid it.
    fn undone_by(user_id: Uuid, original: &MovementRegistered) -> MovementRegistered {
        MovementRegistered {
            occurred_at: original.occurred_at,
            reverses_transfer_purpose: original.transfer_purpose,
            actor_user_id: Some(user_id),
            ..reversal_of(original)
        }
    }

    #[tokio::test]
    async fn the_reversal_of_a_charge_cancels_its_sale_and_keeps_its_bill_as_reversed() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        apply(&kit, movement.clone()).await.unwrap();
        assert!(may_undo(&kit, &movement).await);
        let owner = Uuid::now_v7();

        let outcome = apply(&kit, undone_by(owner, &movement)).await.unwrap();

        let state = kit.store.state();
        assert_eq!(outcome, MovementOutcome::SaleUndone(state.sales[0].id()));
        assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
        assert_eq!(state.titles.len(), 1);
        assert!(state.titles[0].is_reversed() && !state.titles[0].is_removed());
        assert_eq!(state.titles[0].open_amount(), 0);
        assert_eq!(state.offsets.len(), 1);
        let reversal = &state.offsets[0];
        assert_eq!(reversal.amount(), 90_000);
        assert_eq!(reversal.settled_on(), date("2026-03-10"));
        assert_eq!(reversal.reason_code(), Some(ReversalReason::SaleCanceled));
        assert_eq!(reversal.created_by(), Some(owner));
        let after = state.actions.last().unwrap().after.clone().unwrap();
        assert_eq!(after["reversals"][0]["created_by"], json!(owner));
    }

    #[tokio::test]
    async fn a_charge_received_meanwhile_ends_canceled_when_its_last_payment_is_reversed() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        apply(&kit, movement.clone()).await.unwrap();
        let bill = kit.store.live_titles()[0].clone();
        let first = receive(&kit, &bill, 1_000).await;
        let last = receive(&kit, &bill, 2_000).await;
        assert!(!may_undo(&kit, &movement).await);
        let status = || kit.store.state().sales[0].status();

        apply(&kit, undone_by(Uuid::now_v7(), &movement))
            .await
            .unwrap();
        assert_eq!(status(), CommercialStatus::Reverted);
        assert_eq!(bill_of(&kit, bill.origin()).open_amount(), 87_000);
        assert!(kit.store.state().offsets.is_empty());

        reverse_payment(&kit, first).await.unwrap();
        assert_eq!(status(), CommercialStatus::Reverted);
        assert!(!bill_of(&kit, bill.origin()).is_reversed());

        reverse_payment(&kit, last).await.unwrap();
        assert_eq!(status(), CommercialStatus::Canceled);
        let titles = kit.store.titles();
        assert_eq!(titles.len(), 1);
        assert!(titles[0].is_reversed() && !titles[0].is_removed());
        assert_eq!(titles[0].open_amount(), 0);
        assert_eq!(
            kit.store.state().offsets[0].reason_code(),
            Some(ReversalReason::SaleCanceled)
        );
    }

    #[tokio::test]
    async fn a_charges_reversal_waits_for_its_charge_and_delivered_again_changes_nothing() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        let reversal = undone_by(Uuid::now_v7(), &movement);

        assert!(matches!(
            apply(&kit, reversal.clone()).await,
            Err(UseCaseError::NotFound("sale"))
        ));
        assert_eq!(kit.store.commits(), 0);

        apply(&kit, movement).await.unwrap();
        apply(&kit, reversal.clone()).await.unwrap();
        let titles = kit.store.titles();
        assert_eq!(
            apply(&kit, reversal).await.unwrap(),
            MovementOutcome::Ignored
        );
        assert_eq!(kit.store.titles(), titles);
        assert_eq!(kit.store.state().offsets.len(), 1);
        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Canceled
        );
    }

    #[tokio::test]
    async fn a_charges_reversal_ignores_a_closed_harvest_and_leaves_a_month_closed_since() {
        use crate::application::usecases::harvest_closing::close::{
            CloseHarvestRequest, CloseHarvestUseCase,
        };

        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        apply(&kit, movement.clone()).await.unwrap();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(10),
        );
        CloseHarvestUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                CloseHarvestRequest {
                    harvest_id: Some(kit.harvest.id),
                    products: Vec::new(),
                },
            )
            .await
            .unwrap();
        assert!(may_undo(&kit, &movement).await);
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        apply(&kit, undone_by(Uuid::now_v7(), &movement))
            .await
            .unwrap();

        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
        assert_eq!(state.offsets[0].settled_on(), date("2026-04-01"));
        assert_eq!(
            state.offsets[0].reason(),
            Some("Venda cancelada (mês fechado: lançado em 01/04/2026)")
        );
    }

    #[tokio::test]
    async fn the_reversal_of_a_waiver_or_an_offset_is_applied_once_and_writes_nothing() {
        let kit = Kit::new();
        let of_another_harvest = BalanceChange {
            harvest_id: Some(kit.old_harvest.id),
            ..change(&kit, Some(kit.producer), -sacks(10))
        };
        for (purpose, given) in [
            (TransferPurpose::DebtWaived, change(&kit, None, -sacks(10))),
            (TransferPurpose::Correction, of_another_harvest),
        ] {
            let original = movement(
                &kit,
                MovementKind::Transfer,
                Some(purpose),
                vec![given, change(&kit, Some(kit.producer), sacks(10))],
            );
            let reversal = MovementRegistered {
                reverses_transfer_purpose: Some(purpose),
                ..reversal_of(&original)
            };

            assert_eq!(
                apply(&kit, original).await.unwrap(),
                MovementOutcome::Ignored
            );
            assert_eq!(
                apply(&kit, reversal).await.unwrap(),
                MovementOutcome::Ignored
            );
        }

        assert!(kit.store.state().sales.is_empty());
        assert!(kit.store.live_titles().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_charges_title_is_never_removed_or_purged_through_the_title_routes() {
        use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
        use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};

        let kit = Kit::new();
        apply(&kit, charge(&kit, Some(9_000), None)).await.unwrap();
        let title = kit.store.live_titles()[0].clone();

        let removed = RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), RemoveTitleRequest { id: title.id() })
            .await;
        let purged = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
            .await;

        for result in [removed.map(|_| ()), purged.map(|_| ())] {
            assert!(matches!(
                result,
                Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                    code: "title_generated",
                    ..
                }))
            ));
        }
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_charge_records_its_action_and_the_buyer_on_the_sale_action() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        let action_id = movement.grain_debt_action_id.unwrap();

        apply(&kit, movement).await.unwrap();

        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.entity, "sale");
        assert_eq!(
            action.after.unwrap()["grain_debt_action_id"],
            json!(action_id)
        );
        assert_eq!(action.subject_ids, vec![kit.producer]);
    }

    #[tokio::test]
    async fn a_charge_with_a_price_that_is_not_positive_writes_nothing() {
        for price in [0, -1] {
            let kit = Kit::new();

            let result = apply(&kit, charge(&kit, Some(price), None)).await;

            assert!(matches!(result, Err(UseCaseError::Domain(_))));
            assert!(kit.store.state().sales.is_empty());
            assert!(kit.store.live_titles().is_empty());
        }
    }

    #[tokio::test]
    async fn a_charge_without_a_typed_price_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);

        let result = apply(&kit, charge(&kit, None, None)).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "grain_debt_charge_price_missing",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.state().sales.is_empty());
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_charge_worth_less_than_a_cent_is_refused_and_writes_nothing() {
        let kit = Kit::new();
        let movement = MovementRegistered {
            changes: vec![change(&kit, None, -1), change(&kit, Some(kit.producer), 1)],
            ..charge(&kit, Some(1), None)
        };

        let result = apply(&kit, movement).await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                code: "grain_debt_charge_value_too_small",
                ..
            }))
        ));
        assert_eq!(kit.store.commits(), 0);
        assert!(kit.store.state().sales.is_empty());
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_charge_worth_exactly_one_cent_is_accepted_with_its_receivable() {
        let kit = Kit::new();
        let movement = MovementRegistered {
            changes: vec![change(&kit, None, -1), change(&kit, Some(kit.producer), 1)],
            ..charge(&kit, Some(sacks(1)), None)
        };

        apply(&kit, movement).await.unwrap();

        let live = kit.store.live_titles();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].amount(), 1);
    }

    #[tokio::test]
    async fn a_refused_charge_records_no_action_and_no_event() {
        let kit = Kit::new();

        let result = apply(&kit, charge(&kit, Some(0), None)).await;

        assert!(result.is_err());
        let state = kit.store.state();
        assert!(state.actions.is_empty());
        assert!(state.events.is_empty());
    }

    #[tokio::test]
    async fn a_charge_delivered_twice_creates_one_sale_and_one_receivable() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);

        apply(&kit, movement.clone()).await.unwrap();
        let second = apply(&kit, movement).await;

        assert!(second.is_ok());
        assert_eq!(kit.store.state().sales.len(), 1);
        assert_eq!(kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_reversal_event_without_the_new_fields_undoes_a_charge_by_its_sale() {
        let kit = Kit::new();
        let movement = charge(&kit, Some(9_000), None);
        apply(&kit, movement.clone()).await.unwrap();
        let reversal = MovementRegistered {
            reverses_transfer_purpose: None,
            grain_debt_action_id: None,
            origin: None,
            ..reversal_of(&movement)
        };

        apply(&kit, reversal).await.unwrap();

        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
        assert!(state.titles[0].is_reversed() && !state.titles[0].is_removed());
        assert_eq!(
            state.offsets[0].reason_code(),
            Some(ReversalReason::SaleCanceled)
        );
        assert_eq!(state.offsets[0].created_by(), None);
    }

    #[tokio::test]
    async fn the_reversal_of_an_ordinary_sale_still_cancels_it_and_reverses_its_receivable() {
        let kit = Kit::new();
        kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
        let sale = movement(
            &kit,
            MovementKind::Transfer,
            Some(TransferPurpose::Sale),
            vec![
                change(&kit, None, -sacks(10)),
                change(&kit, Some(kit.producer), sacks(10)),
            ],
        );
        apply(&kit, sale.clone()).await.unwrap();

        apply(&kit, undone_by(Uuid::now_v7(), &sale)).await.unwrap();

        let titles = kit.store.live_titles();
        assert_eq!(titles.len(), 1);
        assert!(titles[0].is_reversed());
        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
        assert_eq!(
            state.offsets[0].reason_code(),
            Some(ReversalReason::TicketReversed)
        );
        assert_eq!(state.offsets[0].created_by(), None);
    }

    #[tokio::test]
    async fn the_purchase_transfer_records_the_movement_on_the_purchase() {
        let kit = Kit::new();
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let transfer = MovementRegistered {
            purchase_id: Some(purchase.id()),
            ..movement(
                &kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Purchase),
                vec![
                    change(&kit, Some(kit.producer), -sacks(10)),
                    change(&kit, None, sacks(10)),
                ],
            )
        };

        apply(&kit, transfer.clone()).await.unwrap();

        assert_eq!(
            kit.store.state().purchases[0].stock_movement_id(),
            Some(transfer.movement_id)
        );
        assert!(kit.store.state().sales.is_empty());
    }

    #[tokio::test]
    async fn reversing_a_purchase_keeps_its_settled_payable() {
        let kit = Kit::new();
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        purchase
            .price_by_contract(Uuid::now_v7(), 6_000, None)
            .unwrap();
        let mut payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 60_000,
            }],
        })
        .unwrap();
        payable.settle(1, 10_000).unwrap();
        kit.store.seed(|state| {
            state.purchases.push(purchase.clone());
            state.titles.push(payable.clone());
        });
        let transfer = MovementRegistered {
            purchase_id: Some(purchase.id()),
            ..movement(
                &kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Purchase),
                vec![
                    change(&kit, Some(kit.producer), -sacks(10)),
                    change(&kit, None, sacks(10)),
                ],
            )
        };

        apply(&kit, reversal_of(&transfer)).await.unwrap();

        assert_eq!(
            kit.store.state().purchases[0].status(),
            CommercialStatus::Reverted
        );
        let live = kit.store.live_titles();
        assert_eq!(live.len(), 1);
        assert_eq!((live[0].id(), live[0].settled()), (payable.id(), 10_000));
        assert!(!live[0].is_reversed());
        assert_eq!(live[0].version(), payable.version() + 1);
    }

    #[tokio::test]
    async fn reversing_a_purchase_cancels_its_withholdings_and_takes_them_off_its_month() {
        use crate::application::usecases::purchase::SpotPriceInput;
        use crate::application::usecases::purchase::register::{
            RegisterPurchaseRequest, RegisterPurchaseUseCase,
        };
        use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(500),
        );
        kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", 6_000);
        kit.withholding_tax("Funrural", 163, true);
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
            .data;
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
        let transfer = MovementRegistered {
            purchase_id: Some(purchase.id()),
            ..movement(
                &kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Purchase),
                vec![
                    change(&kit, Some(kit.producer), -sacks(500)),
                    change(&kit, None, sacks(500)),
                ],
            )
        };

        apply(&kit, reversal_of(&transfer)).await.unwrap();

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.status(), CommercialStatus::Canceled);
        assert_eq!(
            stored.withholdings()[0].status(),
            WithholdingStatus::Canceled
        );
        assert!(kit.store.active_titles().is_empty());
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(action.subject_ids, [kit.producer, kit.government]);
        assert_eq!(
            action.personal_fields,
            ["/withholdings/0/name", "/purchase/withholdings/0/name"]
        );
    }

    fn withholding_kit() -> Kit {
        let kit = Kit::new();
        kit.stock.set(
            kit.company_id,
            kit.soybean.id,
            Some(kit.producer),
            Some(kit.harvest.id),
            sacks(1_000),
        );
        kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", 6_000);
        kit.withholding_tax("Funrural", 163, true);
        kit
    }

    async fn withheld_purchase(kit: &Kit, purchased_on: &str) -> Purchase {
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

    fn purchase_transfer(kit: &Kit, purchase: &Purchase) -> MovementRegistered {
        MovementRegistered {
            purchase_id: Some(purchase.id()),
            ..movement(
                kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Purchase),
                vec![
                    change(kit, Some(kit.producer), -sacks(500)),
                    change(kit, None, sacks(500)),
                ],
            )
        }
    }

    #[tokio::test]
    async fn reversing_a_purchase_whose_payable_has_a_settlement_keeps_its_withholdings_in_the_month()
     {
        use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

        let kit = withholding_kit();
        let purchase = withheld_purchase(&kit, "2026-03-10").await;
        let mut payable = kit.payable_of(purchase.id());
        payable.settle(1, 1_000).unwrap();
        kit.store_title(&payable);

        apply(&kit, reversal_of(&purchase_transfer(&kit, &purchase)))
            .await
            .unwrap();

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.status(), CommercialStatus::Reverted);
        assert_eq!(
            stored.withholdings()[0].status(),
            WithholdingStatus::Withheld
        );
        assert_eq!(stored.withholdings()[0].amount(), Some(48_900));
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
        assert_eq!(kit.payable_of(purchase.id()).amount(), 2_951_100);
    }

    #[tokio::test]
    async fn a_purchase_undone_after_its_month_closed_keeps_the_funrural_there_and_shows_it_waits()
    {
        use crate::enterprise::value_objects::competence::PendingReason;
        use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

        let kit = withholding_kit();
        let purchase = withheld_purchase(&kit, "2026-03-10").await;
        kit.store.close_month(kit.company_id, date("2026-03-01"));

        apply(&kit, reversal_of(&purchase_transfer(&kit, &purchase)))
            .await
            .unwrap();

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.status(), CommercialStatus::Canceled);
        assert_eq!(
            stored.withholdings()[0].status(),
            WithholdingStatus::Withheld
        );
        let pending = stored.competence().pending().unwrap();
        assert_eq!(
            (pending.month(), pending.reason()),
            (date("2026-03-01"), PendingReason::HeldPeriodClosed)
        );
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn recording_the_movement_on_a_withheld_purchase_marks_its_copied_tax_names_as_personal()
    {
        use crate::application::usecases::fixtures::assert_typed_text_is_personal;

        let kit = withholding_kit();
        let purchase = withheld_purchase(&kit, "2026-03-10").await;

        apply(&kit, purchase_transfer(&kit, &purchase))
            .await
            .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == "finance.purchase.apply_movement")
            .unwrap();
        assert_eq!(action.subject_ids, [kit.producer]);
        assert_typed_text_is_personal(&action, &["Funrural"]);
        assert_eq!(kit.month_payables()[0].amount(), 48_900);
    }

    #[tokio::test]
    async fn an_undone_purchase_leaves_its_guide_by_a_reversal_dated_as_the_producers() {
        let kit = withholding_kit();
        withheld_purchase(&kit, "2026-03-10").await;
        let second = withheld_purchase(&kit, "2026-03-25").await;

        ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .reversing_guides()
            .handle(
                &kit.system(),
                ApplyMovementRequest {
                    movement: reversal_of(&purchase_transfer(&kit, &second)),
                    inbox: inbox(SUBSCRIBER),
                },
            )
            .await
            .unwrap();

        let guide = kit.month_payables()[0].clone();
        assert_eq!((guide.amount(), guide.settled()), (97_800, 48_900));
        let state = kit.store.state();
        let reversals: Vec<_> = state
            .offsets
            .iter()
            .map(|offset| (offset.settled_on(), offset.created_by()))
            .collect();
        assert_eq!(reversals.len(), 2);
        assert_eq!(reversals[0], reversals[1]);
    }

    #[tokio::test]
    async fn a_purchase_reversal_delivered_twice_takes_its_withholdings_off_its_month_once() {
        let kit = withholding_kit();
        withheld_purchase(&kit, "2026-03-10").await;
        let second = withheld_purchase(&kit, "2026-03-25").await;
        assert_eq!(kit.month_payables()[0].amount(), 97_800);
        let reversal = reversal_of(&purchase_transfer(&kit, &second));
        let entry = inbox(SUBSCRIBER);
        let usecase = ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let handle = |movement: MovementRegistered, inbox: InboxEntry| {
            let usecase = &usecase;
            let kit = &kit;
            async move {
                usecase
                    .handle(&kit.system(), ApplyMovementRequest { movement, inbox })
                    .await
                    .unwrap()
                    .data
            }
        };

        assert!(matches!(
            handle(reversal.clone(), entry).await,
            MovementOutcome::PurchaseUndone(_)
        ));
        assert_eq!(
            handle(reversal.clone(), entry).await,
            MovementOutcome::Duplicate
        );
        handle(reversal, inbox(SUBSCRIBER)).await;

        assert_eq!(kit.month_payables()[0].amount(), 48_900);
        assert_eq!(
            kit.store
                .action_names()
                .iter()
                .filter(|name| name.as_str() == "finance.purchase.apply_movement")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn reversing_a_priced_sale_cancels_it_and_reverses_its_receivable() {
        let kit = Kit::new();
        let exit = MovementRegistered {
            counterparty_id: Some(kit.buyer),
            ..movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, None, -sacks(100))],
            )
        };
        apply(&kit, exit.clone()).await.unwrap();
        let sale_id = kit.store.state().sales[0].id();
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale_id,
                    buyer_id: None,
                    price_per_sack: Some(6_500),
                    contract_id: None,
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();

        let outcome = apply(&kit, reversal_of(&exit)).await.unwrap();

        assert_eq!(outcome, MovementOutcome::SaleUndone(sale_id));
        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Canceled
        );
        let titles = kit.store.live_titles();
        assert_eq!(titles.len(), 1);
        assert!(titles[0].is_reversed());
        assert_eq!((titles[0].amount(), titles[0].open_amount()), (650_000, 0));
    }

    #[tokio::test]
    async fn reversing_a_sale_priced_by_a_fixation_takes_its_value_off_the_receivable() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        kit.fixation(&contract, 1_000, 13_000, "2026-03-01");
        let mut exits = Vec::new();
        for sacks_count in [600, 400] {
            let exit = MovementRegistered {
                counterparty_id: Some(kit.buyer),
                ..movement(
                    &kit,
                    MovementKind::Exit,
                    None,
                    vec![change(&kit, None, -sacks(sacks_count))],
                )
            };
            apply(&kit, exit.clone()).await.unwrap();
            let sale_id = kit.store.state().sales.last().unwrap().id();
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale_id,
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
            exits.push(exit);
        }
        assert_eq!(kit.store.live_titles()[0].amount(), 13_000_000);

        apply(&kit, reversal_of(&exits[1])).await.unwrap();

        let receivable = kit.store.live_titles()[0].clone();
        assert_eq!(receivable.amount(), 13_000_000);
        assert_eq!(receivable.open_amount(), 7_800_000);
        assert!(!receivable.is_reversed());
        assert_eq!(
            kit.store.state().sales[1].status(),
            CommercialStatus::Canceled
        );
    }

    #[tokio::test]
    async fn undoing_an_exit_that_was_no_sale_ends_its_withdrawal_once() {
        use crate::application::usecases::company_withdrawal::TypedAnswer;
        use crate::application::usecases::fixtures::assert_typed_text_is_personal;
        use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};

        for answered in [false, true] {
            let kit = Kit::new();
            let exit = movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, None, -sacks(100))],
            );
            apply(&kit, exit.clone()).await.unwrap();
            let sale = kit.store.state().sales[0].clone();
            let mut cancel = CancelSaleUseCase::new(kit.repositories.clone());
            if answered {
                cancel = cancel.answering(
                    kit.ports.clone(),
                    TypedAnswer {
                        purpose: Some("sample".to_string()),
                        reason: Some("Prova da carga".to_string()),
                        recipient_id: Some(kit.buyer),
                    },
                );
            }
            cancel
                .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                .await
                .unwrap();
            let left = kit.store.state().company_withdrawals[0].clone();
            assert!(may_undo(&kit, &exit).await);

            let undone = apply(&kit, reversal_of(&exit)).await.unwrap();

            assert_eq!(undone, MovementOutcome::CompanyWithdrawalUndone(left.id));
            let ended = kit.store.state().company_withdrawals.clone();
            assert_eq!(ended[0].status, CompanyWithdrawalStatus::Undone);
            assert_eq!(ended[0].answer, left.answer);
            let action = kit.store.actions().pop().unwrap();
            assert_eq!(action.action, "finance.company_withdrawal.apply_movement");
            if answered {
                assert_typed_text_is_personal(&action, &["Prova da carga"]);
                assert!(action.subject_ids.contains(&kit.buyer));
            }
            let actions = kit.store.actions().len();

            assert_eq!(
                apply(&kit, reversal_of(&exit)).await.unwrap(),
                MovementOutcome::Ignored
            );
            assert_eq!(kit.store.state().company_withdrawals, ended);
            assert_eq!(kit.store.actions().len(), actions);
            assert_eq!(
                kit.store.state().sales[0].status(),
                CommercialStatus::Canceled
            );
        }
    }

    #[tokio::test]
    async fn a_reversal_whose_sale_is_not_there_yet_fails_to_be_retried() {
        let kit = Kit::new();
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, None, -sacks(1))],
        );
        let entry = movement(
            &kit,
            MovementKind::Entry,
            None,
            vec![change(&kit, None, sacks(1))],
        );

        assert!(matches!(
            apply(&kit, reversal_of(&exit)).await,
            Err(UseCaseError::NotFound("sale"))
        ));
        assert_eq!(
            apply(&kit, reversal_of(&entry)).await.unwrap(),
            MovementOutcome::Ignored
        );
        assert_eq!(kit.store.commits(), 1);
    }

    #[tokio::test]
    async fn the_reversal_of_a_loss_or_an_adjustment_waits_for_no_sale() {
        let kit = Kit::new();
        for owner_id in [None, Some(kit.producer)] {
            let loss = movement(
                &kit,
                MovementKind::Loss,
                None,
                vec![change(&kit, owner_id, -sacks(1))],
            );
            let undone = reversal_of(&loss);
            assert!(matches!(
                apply(&kit, undone.clone()).await,
                Err(UseCaseError::NotFound("sale"))
            ));

            kit.stock.lose_or_adjust(kit.company_id, loss.movement_id);

            assert_eq!(apply(&kit, undone).await.unwrap(), MovementOutcome::Ignored);
        }
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn the_reversal_of_an_input_purchase_entry_cancels_it() {
        let kit = Kit::new();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 600_000).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Compra de insumos",
            category_id: kit.category("Combustível").id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 600_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable);
        });
        let reversal = MovementRegistered {
            category: "fuel".to_string(),
            product_id: kit.diesel.id,
            input_purchase_id: Some(purchase.id()),
            occurred_at: moment("2026-04-20T15:00:00Z"),
            ..movement(&kit, MovementKind::Reversal, None, vec![])
        };

        apply(&kit, reversal.clone()).await.unwrap();
        let again = apply(
            &kit,
            MovementRegistered {
                movement_id: Uuid::now_v7(),
                ..reversal
            },
        )
        .await
        .unwrap();

        assert_eq!(
            kit.store.state().input_purchases[0].status(),
            InputPurchaseStatus::Canceled
        );
        assert_eq!(again, MovementOutcome::Ignored);
        let state = kit.store.state();
        assert!(state.titles[0].is_reversed());
        assert_eq!(state.offsets.len(), 1);
        assert_eq!(
            state.offsets[0].reason_code(),
            Some(ReversalReason::InputPurchaseUndone)
        );
        assert_eq!(state.offsets[0].settled_on(), purchase.purchased_on());
    }

    async fn undo_a_purchase_with_a_carrier(paid: bool) -> Kit {
        let kit = Kit::new();
        let freight = kit.freight(true);
        let request = kit.purchase_request("012/2026", "bought");
        if paid {
            kit.pay(&kit.store.live_titles()[0], 1);
        }
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 600_000).unwrap()],
        })
        .unwrap();
        purchase.add_freight(80_000).unwrap();
        purchase.link_freight(freight.id());
        purchase.name_purchase_request(Some(request));
        let supplier_payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Compra de insumos",
            category_id: kit.category("Combustível").id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 600_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(supplier_payable.clone());
        });
        let reversal = MovementRegistered {
            category: "fuel".to_string(),
            product_id: kit.diesel.id,
            input_purchase_id: Some(purchase.id()),
            ..movement(&kit, MovementKind::Reversal, None, vec![])
        };
        apply(&kit, reversal).await.unwrap();
        kit
    }

    fn undone_with(kit: &Kit, freight_kept: bool) {
        assert_eq!(
            kit.store.state().input_purchases[0].status(),
            InputPurchaseStatus::Canceled
        );
        let told: Vec<PurchaseRequestExpenseChanged> = kit
            .store
            .events()
            .iter()
            .filter(|event| event.event_type == "PurchaseRequestExpenseChanged")
            .map(|event| event.decode().unwrap())
            .collect();
        assert_eq!(told.len(), 1);
        assert!(!told[0].recorded);
        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == ACTION_INPUT_PURCHASE)
            .unwrap();
        let after = action.after.unwrap();
        assert_eq!(after["title_kept"], false);
        assert_eq!(after["freight_kept"], freight_kept);
    }

    #[tokio::test]
    async fn undoing_an_input_purchase_removes_its_unpaid_carrier_freight() {
        let kit = undo_a_purchase_with_a_carrier(false).await;

        assert!(kit.store.active_titles().is_empty());
        assert_eq!(kit.store.live_titles().len(), 2);
        assert!(kit.store.state().freights[0].is_removed());
        undone_with(&kit, false);
    }

    #[tokio::test]
    async fn a_paid_carrier_freight_stays_and_its_undone_purchase_frees_the_request() {
        let kit = undo_a_purchase_with_a_carrier(true).await;

        let live = kit.store.active_titles();
        assert_eq!(live.len(), 1);
        let freight = kit.store.state().freights[0].clone();
        assert_eq!(live[0].origin(), TitleOrigin::Freight(freight.id()));
        assert!(!freight.is_removed());
        undone_with(&kit, true);
    }

    #[tokio::test]
    async fn the_audit_of_an_undone_input_purchase_keeps_its_invoice_number_unmarked() {
        let kit = Kit::new();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: Some("4521"),
            purchased_on: date("2026-03-10"),
            category_id: kit.category("Combustível").id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 600_000).unwrap()],
        })
        .unwrap();
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));

        apply(
            &kit,
            MovementRegistered {
                category: "fuel".to_string(),
                product_id: kit.diesel.id,
                input_purchase_id: Some(purchase.id()),
                ..movement(&kit, MovementKind::Reversal, None, vec![])
            },
        )
        .await
        .unwrap();

        let action = kit
            .store
            .actions()
            .into_iter()
            .find(|action| action.action == ACTION_INPUT_PURCHASE)
            .unwrap();
        assert!(action.personal_fields.is_empty());
        assert_eq!(action.before.as_ref().unwrap()["invoice_number"], "4521");
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn other_movements_change_nothing_and_a_repeated_event_is_a_duplicate() {
        let kit = Kit::new();
        let correction = movement(
            &kit,
            MovementKind::Transfer,
            Some(TransferPurpose::Correction),
            vec![
                change(&kit, None, -sacks(1)),
                change(&kit, Some(kit.producer), sacks(1)),
            ],
        );
        let diesel_exit = MovementRegistered {
            category: "fuel".to_string(),
            ..movement(&kit, MovementKind::Exit, None, vec![change(&kit, None, -1)])
        };
        let usecase = ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let entry = inbox(SUBSCRIBER);

        for event in [correction, diesel_exit] {
            assert_eq!(apply(&kit, event).await.unwrap(), MovementOutcome::Ignored);
        }
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, None, -sacks(1))],
        );
        let first = usecase
            .handle(
                &kit.system(),
                ApplyMovementRequest {
                    movement: exit.clone(),
                    inbox: entry,
                },
            )
            .await
            .unwrap()
            .data;
        let second = usecase
            .handle(
                &kit.system(),
                ApplyMovementRequest {
                    movement: exit,
                    inbox: entry,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(matches!(first, MovementOutcome::SaleRegistered(_)));
        assert_eq!(second, MovementOutcome::Duplicate);
        assert_eq!(kit.store.state().sales.len(), 1);
    }

    #[tokio::test]
    async fn the_residue_of_a_ticket_and_its_reversal_write_nothing() {
        let kit = Kit::new();
        let residue = MovementRegistered {
            category: "animal_feed".to_string(),
            residue_of_ticket_id: Some(Uuid::now_v7()),
            ..movement(
                &kit,
                MovementKind::Entry,
                None,
                vec![change(&kit, None, sacks(10))],
            )
        };
        let reversal = reversal_of(&residue);

        for event in [residue, reversal] {
            assert_eq!(apply(&kit, event).await.unwrap(), MovementOutcome::Ignored);
        }
        assert!(kit.store.titles().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    fn quirera_charge(kit: &Kit) -> MovementRegistered {
        let line = |owner_id, delta| BalanceChange {
            harvest_id: None,
            ..change(kit, owner_id, delta)
        };
        MovementRegistered {
            category: "animal_feed".to_string(),
            changes: vec![line(None, -sacks(20)), line(Some(kit.producer), sacks(20))],
            ..charge(kit, Some(3_000), Some("2026-04-30"))
        }
    }

    #[tokio::test]
    async fn the_charge_of_a_quirera_debt_makes_a_bill_and_its_undo_reverses_it() {
        let kit = Kit::new();
        let sold = quirera_charge(&kit);
        let undo = undone_by(Uuid::now_v7(), &sold);

        assert!(matches!(
            apply(&kit, undo.clone()).await,
            Err(UseCaseError::NotFound("sale"))
        ));
        apply(&kit, sold.clone()).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.harvest_id(), None);
        assert_eq!(sale.grain_debt_action_id(), sold.grain_debt_action_id);
        let title = kit.store.live_titles()[0].clone();
        assert_eq!(title.amount(), 60_000);
        assert_eq!(title.partner_id(), Some(kit.producer));
        assert_eq!(title.installments()[0].due_on(), date("2026-04-30"));

        apply(&kit, undo).await.unwrap();

        assert_eq!(
            kit.store.state().sales[0].status(),
            CommercialStatus::Canceled
        );
        assert!(kit.store.titles()[0].is_reversed());
    }

    #[tokio::test]
    async fn nothing_else_of_a_product_that_is_not_grain_becomes_a_sale() {
        let kit = Kit::new();
        let sold = quirera_charge(&kit);
        let given = MovementRegistered {
            transfer_purpose: Some(TransferPurpose::DebtWaived),
            price_per_sack: None,
            ..sold.clone()
        };
        let typed = MovementRegistered {
            origin: None,
            grain_debt_action_id: None,
            ..sold.clone()
        };

        for event in [
            undone_by(Uuid::now_v7(), &given),
            undone_by(Uuid::now_v7(), &typed),
            given,
            typed,
            MovementRegistered {
                origin: None,
                ..sold.clone()
            },
            MovementRegistered {
                kind: MovementKind::Exit,
                transfer_purpose: None,
                ..sold
            },
        ] {
            assert_eq!(apply(&kit, event).await.unwrap(), MovementOutcome::Ignored);
        }
        assert!(kit.store.state().sales.is_empty());
        assert!(kit.store.titles().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_debt_waived_transfer_writes_nothing() {
        let kit = Kit::new();
        let waiver = movement(
            &kit,
            MovementKind::Transfer,
            Some(TransferPurpose::DebtWaived),
            vec![
                change(&kit, None, -sacks(1)),
                change(&kit, Some(kit.producer), sacks(1)),
            ],
        );

        assert_eq!(apply(&kit, waiver).await.unwrap(), MovementOutcome::Ignored);
        assert!(kit.store.state().sales.is_empty());
        assert!(kit.store.actions().is_empty());
    }

    fn exit_from_company(kit: &Kit, count: i64) -> MovementRegistered {
        MovementRegistered {
            counterparty_id: Some(kit.buyer),
            ..movement(
                kit,
                MovementKind::Exit,
                None,
                vec![change(kit, None, -sacks(count))],
            )
        }
    }

    #[tokio::test]
    async fn the_purchase_transfer_arriving_after_its_reversal_does_not_bring_the_purchase_back() {
        let kit = Kit::new();
        let purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-03-10"),
            purchased_at: None,
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let transfer = MovementRegistered {
            purchase_id: Some(purchase.id()),
            ..movement(
                &kit,
                MovementKind::Transfer,
                Some(TransferPurpose::Purchase),
                vec![
                    change(&kit, Some(kit.producer), -sacks(10)),
                    change(&kit, None, sacks(10)),
                ],
            )
        };

        apply(&kit, reversal_of(&transfer)).await.unwrap();
        apply(&kit, transfer.clone()).await.unwrap();

        let stored = kit.store.state().purchases[0].clone();
        assert_eq!(stored.status(), CommercialStatus::Canceled);
        assert_eq!(stored.stock_movement_id(), Some(transfer.movement_id));
        assert!(kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn reversing_a_withdrawal_reverses_its_receivable_unless_it_was_settled() {
        let kit = Kit::new();
        kit.settings(Some(350));
        let mut exits = Vec::new();
        for _ in 0..2 {
            let exit = movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, Some(kit.producer), -sacks(100))],
            );
            apply(&kit, exit.clone()).await.unwrap();
            exits.push(exit);
        }
        let mut settled = kit.store.live_titles()[1].clone();
        settled.settle(1, 1_000).unwrap();
        kit.store_title(&settled);

        let canceled = apply(&kit, reversal_of(&exits[0])).await.unwrap();
        let reverted = apply(&kit, reversal_of(&exits[1])).await.unwrap();

        let state = kit.store.state();
        assert!(matches!(canceled, MovementOutcome::WithdrawalUndone(_)));
        assert!(matches!(reverted, MovementOutcome::WithdrawalUndone(_)));
        assert_eq!(state.withdrawals[0].status(), CommercialStatus::Canceled);
        assert_eq!(state.withdrawals[1].status(), CommercialStatus::Reverted);
        assert!(state.titles.iter().all(|title| !title.is_removed()));
        assert!(state.titles[0].is_reversed());
        assert_eq!(
            state.offsets[0].reason_code(),
            Some(ReversalReason::WithdrawalUndone)
        );
        assert!(!state.titles[1].is_reversed());
        assert_eq!(state.titles[1].settled(), 1_000);
    }

    #[tokio::test]
    async fn a_withdrawal_waiting_for_its_fee_is_canceled_by_the_reversal_with_no_title() {
        let kit = Kit::new();
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, Some(kit.producer), -sacks(100))],
        );
        apply(&kit, exit.clone()).await.unwrap();

        apply(&kit, reversal_of(&exit)).await.unwrap();

        assert_eq!(
            kit.store.state().withdrawals[0].status(),
            CommercialStatus::Canceled
        );
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn reversing_a_linked_withdrawal_unlinks_it_even_when_it_was_already_canceled() {
        use crate::application::usecases::partner_contract::fixtures::{link, ready, registered};

        let kit = ready();
        let contract = registered(&kit).await;
        let exits: Vec<_> = (0..2)
            .map(|_| {
                movement(
                    &kit,
                    MovementKind::Exit,
                    None,
                    vec![change(&kit, Some(kit.producer), -sacks(100))],
                )
            })
            .collect();
        for exit in &exits {
            apply(&kit, exit.clone()).await.unwrap();
        }
        let withdrawals = kit.store.state().withdrawals.clone();
        for withdrawal in &withdrawals {
            link(&kit, withdrawal, &contract);
        }
        let canceled_first = &withdrawals[1];
        kit.store.seed(|state| {
            let slot = state
                .withdrawals
                .iter_mut()
                .find(|stored| stored.id() == canceled_first.id())
                .unwrap();
            slot.undo(false);
        });

        apply(&kit, reversal_of(&exits[0])).await.unwrap();
        apply(&kit, reversal_of(&exits[1])).await.unwrap();

        let state = kit.store.state();
        assert!(
            state
                .withdrawals
                .iter()
                .all(|stored| stored.partner_contract_id().is_none())
        );
        let unlinks: Vec<_> = state
            .actions
            .iter()
            .filter(|action| action.action == "finance.withdrawal.partner_contract_link")
            .collect();
        assert_eq!(unlinks.len(), 2);
        assert!(unlinks.iter().all(|action| {
            action
                .after
                .as_ref()
                .and_then(|after| after["reason"].as_str())
                == Some("reversal")
        }));
        assert_eq!(
            state
                .partner_contracts
                .iter()
                .find(|stored| stored.id() == contract.id())
                .unwrap()
                .version(),
            2
        );
    }

    #[tokio::test]
    async fn a_reversal_of_an_already_undone_unlinked_withdrawal_still_bumps_its_version() {
        let kit = Kit::new();
        let exit = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, Some(kit.producer), -sacks(100))],
        );
        apply(&kit, exit.clone()).await.unwrap();
        apply(&kit, reversal_of(&exit)).await.unwrap();
        let version = kit.store.state().withdrawals[0].version();

        let again = apply(&kit, reversal_of(&exit)).await.unwrap();

        assert_eq!(again, MovementOutcome::Ignored);
        assert_eq!(kit.store.state().withdrawals[0].version(), version + 1);
    }

    #[tokio::test]
    async fn a_sale_fixation_receivable_with_a_settlement_keeps_the_reversed_sale_and_its_items() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            2_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            None,
            None,
        );
        kit.fixation(&contract, 1_000, 13_000, "2026-03-01");
        let exit = exit_from_company(&kit, 600);
        apply(&kit, exit.clone()).await.unwrap();
        let sale_id = kit.store.state().sales[0].id();
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale_id,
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
        let mut receivable = kit.store.live_titles()[0].clone();
        receivable.settle(1, 7_800_000).unwrap();
        kit.store_title(&receivable);

        assert!(!may_undo(&kit, &exit).await);
        apply(&kit, reversal_of(&exit)).await.unwrap();

        let sale = kit.store.state().sales[0].clone();
        assert_eq!(sale.status(), CommercialStatus::Reverted);
        assert_eq!(sale.items().len(), 1);
        assert_eq!(sale.items()[0].value(), Some(7_800_000));
        assert_eq!(kit.store.live_titles()[0].amount(), 7_800_000);
    }

    #[tokio::test]
    async fn redelivering_an_exit_or_its_reversal_changes_nothing_the_second_time() {
        let kit = Kit::new();
        let exit = exit_from_company(&kit, 100);
        let reversal = reversal_of(&exit);
        let usecase = ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let handle = |movement: MovementRegistered, entry: InboxEntry| {
            let usecase = &usecase;
            let kit = &kit;
            async move {
                usecase
                    .handle(
                        &kit.system(),
                        ApplyMovementRequest {
                            movement,
                            inbox: entry,
                        },
                    )
                    .await
                    .unwrap()
                    .data
            }
        };
        let (exit_entry, reversal_entry) = (inbox(SUBSCRIBER), inbox(SUBSCRIBER));

        assert!(matches!(
            handle(exit.clone(), exit_entry).await,
            MovementOutcome::SaleRegistered(_)
        ));
        assert_eq!(
            handle(exit.clone(), exit_entry).await,
            MovementOutcome::Duplicate
        );
        assert_eq!(
            handle(exit.clone(), inbox(SUBSCRIBER)).await,
            MovementOutcome::Ignored
        );
        assert!(matches!(
            handle(reversal.clone(), reversal_entry).await,
            MovementOutcome::SaleUndone(_)
        ));
        assert_eq!(
            handle(reversal.clone(), reversal_entry).await,
            MovementOutcome::Duplicate
        );
        assert_eq!(
            handle(reversal, inbox(SUBSCRIBER)).await,
            MovementOutcome::Ignored
        );

        assert_eq!(kit.store.state().sales.len(), 1);
        assert_eq!(
            kit.store.action_names(),
            ["finance.sale.apply_movement", "finance.sale.apply_movement"]
        );
    }

    #[tokio::test]
    async fn the_changes_of_another_company_are_not_this_companys_sale() {
        let kit = Kit::new();
        let foreign = MovementRegistered {
            changes: vec![BalanceChange {
                company_id: Uuid::now_v7(),
                ..change(&kit, None, -sacks(5))
            }],
            ..exit_from_company(&kit, 5)
        };

        let outcome = apply(&kit, foreign).await.unwrap();

        assert_eq!(outcome, MovementOutcome::Ignored);
        assert!(kit.store.state().sales.is_empty());
    }

    #[tokio::test]
    async fn the_audit_of_each_applied_movement_names_the_partner_and_keeps_names_out() {
        let kit = Kit::new();
        kit.settings(Some(350));
        let exit = exit_from_company(&kit, 100);
        let withdrawal = movement(
            &kit,
            MovementKind::Exit,
            None,
            vec![change(&kit, Some(kit.producer), -sacks(10))],
        );
        apply(&kit, exit.clone()).await.unwrap();
        apply(&kit, withdrawal.clone()).await.unwrap();
        apply(&kit, reversal_of(&exit)).await.unwrap();
        apply(&kit, reversal_of(&withdrawal)).await.unwrap();

        let actions = kit.store.actions();
        assert_eq!(
            actions
                .iter()
                .map(|action| action.action.as_str())
                .collect::<Vec<_>>(),
            [
                "finance.sale.apply_movement",
                "finance.category.register_defaults",
                "finance.withdrawal.apply_movement",
                "finance.sale.apply_movement",
                "finance.withdrawal.apply_movement",
            ]
        );
        assert_eq!(actions[0].subject_ids, [kit.buyer]);
        assert_eq!(actions[2].subject_ids, [kit.producer]);
        assert_eq!(actions[3].subject_ids, [kit.buyer]);
        assert_eq!(actions[4].subject_ids, [kit.producer]);
        assert!(actions[0].before.is_none() && actions[3].before.is_some());
        assert!(actions[2].before.is_none() && actions[4].before.is_some());
        assert_eq!(actions[4].after.as_ref().unwrap()["title_kept"], false);
        for action in &actions {
            assert!(action.personal_fields.is_empty());
            assert_eq!(action.company_id, Some(kit.company_id));
            let json = format!("{:?}{:?}", action.before, action.after);
            assert!(!json.contains("João") && !json.contains("Cerealista"));
        }
    }

    #[tokio::test]
    async fn only_the_system_applies_movements() {
        let kit = Kit::new();

        assert!(matches!(
            ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ApplyMovementRequest {
                        movement: movement(&kit, MovementKind::Exit, None, vec![]),
                        inbox: inbox(SUBSCRIBER),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    async fn receive(kit: &Kit, title: &Title, amount: i64) -> Uuid {
        let account = kit.account("Caixa", 0);
        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-04-10"),
                },
            )
            .await
            .unwrap()
            .data
            .id()
    }

    async fn reverse_payment(kit: &Kit, id: Uuid) -> Result<(), UseCaseError> {
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .stating_correction(Some(false))
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id,
                    reason: "Venda desfeita.".to_string(),
                },
            )
            .await
            .map(|_| ())
    }

    fn bill_of(kit: &Kit, origin: TitleOrigin) -> Title {
        kit.store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == origin)
            .unwrap()
    }

    /// Loads of 100 sacks given whole to one contract "a fixar", priced by the same fixation: one
    /// bill for all of them.
    mod fixation_loads {
        use super::*;
        use crate::application::usecases::payment_load::{LOAD_FIELD, loads_to_choose};
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;

        const LOAD: i64 = 1_250_000;

        struct Loads {
            fixation_id: Uuid,
            sales: Vec<Uuid>,
            exits: Vec<MovementRegistered>,
        }

        async fn loads(kit: &Kit, count: usize) -> Loads {
            let contract = kit.contract(
                ContractKind::Sale,
                1_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                Some(0),
                None,
            );
            let fixation = kit.fixation(&contract, 300, 12_500, "2026-03-01");
            kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let mut sales = Vec::new();
            let mut exits = Vec::new();
            for _ in 0..count {
                let exit = MovementRegistered {
                    counterparty_id: Some(kit.buyer),
                    ..movement(
                        kit,
                        MovementKind::Exit,
                        None,
                        vec![change(kit, None, -sacks(100))],
                    )
                };
                apply(kit, exit.clone()).await.unwrap();
                let sale = kit.store.state().sales.last().unwrap().clone();
                SetSaleAllocationsUseCase::new(
                    kit.repositories.clone(),
                    kit.ports.clone(),
                    kit.fiscal_notes.clone(),
                )
                .handle(
                    &kit.owner(),
                    SetSaleAllocationsRequest {
                        id: sale.id(),
                        version: sale.version(),
                        allocations: vec![LineRequest {
                            contract_id: contract.id(),
                            quantity: sacks(100),
                        }],
                        remainder_price_per_sack: None,
                        confirm_over_contract: false,
                        confirm_end_allocations: false,
                        correction: None,
                    },
                )
                .await
                .unwrap();
                sales.push(sale.id());
                exits.push(exit);
            }
            Loads {
                fixation_id: fixation.id(),
                sales,
                exits,
            }
        }

        async fn reverse(
            kit: &Kit,
            actor: &Actor,
            id: Uuid,
            load: Option<Uuid>,
        ) -> Result<(), UseCaseError> {
            RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .stating_correction(Some(false))
                .of_load(load)
                .handle(
                    actor,
                    RemoveSettlementRequest {
                        id,
                        reason: "Venda desfeita.".to_string(),
                    },
                )
                .await
                .map(|_| ())
        }

        fn refused_on_the_load(result: Result<(), UseCaseError>) -> bool {
            matches!(
                result,
                Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field, .. }))
                    if field == LOAD_FIELD
            )
        }

        fn status(kit: &Kit, sale_id: Uuid) -> CommercialStatus {
            kit.store
                .state()
                .sales
                .iter()
                .find(|sale| sale.id() == sale_id)
                .unwrap()
                .status()
        }

        fn open(kit: &Kit, loads: &Loads) -> i64 {
            bill_of(kit, TitleOrigin::Fixation(loads.fixation_id)).open_amount()
        }

        async fn to_choose(kit: &Kit, loads: &Loads) -> Vec<(Uuid, i64, bool)> {
            loads_to_choose(&kit.repositories, kit.company_id, loads.fixation_id)
                .await
                .unwrap()
                .into_iter()
                .map(|load| (load.sale_id, load.value, load.undone))
                .collect()
        }

        #[tokio::test]
        async fn a_payment_two_loads_may_share_is_reversed_only_with_the_load_said() {
            let kit = Kit::new();
            let loads = loads(&kit, 2).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            assert_eq!(bill.amount(), 2 * LOAD);
            let payment = receive(&kit, &bill, 1_500_000).await;
            assert!(to_choose(&kit, &loads).await.is_empty());
            apply(&kit, reversal_of(&loads.exits[1])).await.unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Reverted);
            assert_eq!(
                to_choose(&kit, &loads).await,
                [(loads.sales[0], LOAD, false), (loads.sales[1], LOAD, true)]
            );
            let titles = kit.store.titles();

            for wrong in [None, Some(Uuid::now_v7())] {
                let refused = reverse(&kit, &kit.owner(), payment, wrong).await;
                assert!(refused_on_the_load(refused));
                assert_eq!(kit.store.titles(), titles);
            }

            reverse(&kit, &kit.owner(), payment, Some(loads.sales[1]))
                .await
                .unwrap();

            assert_eq!(status(&kit, loads.sales[0]), CommercialStatus::Priced);
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Canceled);
            assert_eq!(open(&kit, &loads), LOAD);
            assert!(to_choose(&kit, &loads).await.is_empty());
            assert_eq!(
                kit.commissions()
                    .iter()
                    .map(Commission::status)
                    .collect::<Vec<_>>(),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
        }

        #[tokio::test]
        async fn a_payment_of_the_load_that_stands_leaves_the_undone_one_waiting() {
            let kit = Kit::new();
            let loads = loads(&kit, 2).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            let of_undone = receive(&kit, &bill, 900_000).await;
            let of_standing = receive(&kit, &bill, 600_000).await;
            apply(&kit, reversal_of(&loads.exits[1])).await.unwrap();

            reverse(&kit, &kit.owner(), of_standing, Some(loads.sales[0]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Reverted);
            assert_eq!(open(&kit, &loads), 1_600_000);

            reverse(&kit, &kit.owner(), of_undone, Some(loads.sales[1]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Canceled);
            assert_eq!(open(&kit, &loads), LOAD);
        }

        #[tokio::test]
        async fn a_load_still_partly_paid_waits_and_leaves_with_the_bills_last_payment() {
            let kit = Kit::new();
            let loads = loads(&kit, 2).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            let small = receive(&kit, &bill, 400_000).await;
            let large = receive(&kit, &bill, 2_000_000).await;
            apply(&kit, reversal_of(&loads.exits[1])).await.unwrap();

            reverse(&kit, &kit.owner(), small, Some(loads.sales[1]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Reverted);

            reverse(&kit, &kit.owner(), large, Some(loads.sales[0]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Canceled);
            assert_eq!(open(&kit, &loads), LOAD);
        }

        #[tokio::test]
        async fn every_undone_load_leaves_when_no_payment_is_left_even_after_one_already_left() {
            let kit = Kit::new();
            let loads = loads(&kit, 3).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            let first = receive(&kit, &bill, 1_000_000).await;
            let last = receive(&kit, &bill, 2_000_000).await;
            for exit in &loads.exits[1..] {
                apply(&kit, reversal_of(exit)).await.unwrap();
            }
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Reverted);
            assert_eq!(status(&kit, loads.sales[2]), CommercialStatus::Reverted);

            reverse(&kit, &kit.owner(), first, Some(loads.sales[1]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Canceled);
            assert_eq!(status(&kit, loads.sales[2]), CommercialStatus::Reverted);

            reverse(&kit, &kit.owner(), last, Some(loads.sales[0]))
                .await
                .unwrap();
            assert_eq!(status(&kit, loads.sales[2]), CommercialStatus::Canceled);
            assert_eq!(open(&kit, &loads), LOAD);
        }

        #[tokio::test]
        async fn a_payment_is_not_corrected_while_an_undone_load_waits_in_the_bill() {
            for (count, refusal) in [(1, CORRECTION_OF_UNDONE), (2, CORRECTION_OF_UNDONE_LOAD)] {
                let kit = Kit::new();
                let loads = loads(&kit, count).await;
                let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
                let payment = receive(&kit, &bill, bill.amount()).await;
                let correct = async |id| {
                    RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                        .stating_correction(Some(true))
                        .handle(
                            &kit.owner(),
                            RemoveSettlementRequest {
                                id,
                                reason: "Valor de uma carga só.".to_string(),
                            },
                        )
                        .await
                        .map(|_| ())
                };
                apply(&kit, reversal_of(loads.exits.last().unwrap()))
                    .await
                    .unwrap();
                let undone = *loads.sales.last().unwrap();
                assert_eq!(status(&kit, undone), CommercialStatus::Reverted);
                let titles = kit.store.titles();

                match correct(payment).await {
                    Err(UseCaseError::Domain(shared_kernel::DomainError::Rule {
                        code,
                        message,
                    })) => {
                        assert_eq!(code, "correction_of_undone_operation");
                        assert_eq!(message, refusal);
                    }
                    other => panic!("expected a refusal, got {other:?}"),
                }
                assert_eq!(kit.store.titles(), titles);

                reverse(&kit, &kit.owner(), payment, Some(undone))
                    .await
                    .unwrap();
                assert_eq!(status(&kit, undone), CommercialStatus::Canceled);
                if count == 2 {
                    let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
                    let one_load = receive(&kit, &bill, LOAD).await;
                    assert_eq!(open(&kit, &loads), 0);
                    correct(one_load).await.unwrap();
                    assert_eq!(open(&kit, &loads), LOAD);
                }
            }
        }

        #[tokio::test]
        async fn the_only_load_of_the_bill_needs_no_choice() {
            let kit = Kit::new();
            let loads = loads(&kit, 1).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            let payment = receive(&kit, &bill, 100_000).await;
            apply(&kit, reversal_of(&loads.exits[0])).await.unwrap();
            assert!(to_choose(&kit, &loads).await.is_empty());

            reverse(&kit, &kit.owner(), payment, None).await.unwrap();

            assert_eq!(status(&kit, loads.sales[0]), CommercialStatus::Canceled);
            assert_eq!(open(&kit, &loads), 0);
        }

        #[tokio::test]
        async fn a_closed_month_or_another_company_changes_nothing() {
            let kit = Kit::new();
            let loads = loads(&kit, 2).await;
            let bill = bill_of(&kit, TitleOrigin::Fixation(loads.fixation_id));
            let payment = receive(&kit, &bill, 1_500_000).await;
            apply(&kit, reversal_of(&loads.exits[1])).await.unwrap();
            let titles = kit.store.titles();
            let stranger = Actor::user(
                None,
                Uuid::now_v7(),
                Uuid::now_v7(),
                true,
                Default::default(),
            );

            let foreign = reverse(&kit, &stranger, payment, Some(loads.sales[1])).await;
            assert!(matches!(foreign, Err(UseCaseError::NotFound(_))));
            assert!(
                loads_to_choose(&kit.repositories, stranger.company_id(), loads.fixation_id)
                    .await
                    .unwrap()
                    .is_empty()
            );

            kit.store.close_month(kit.company_id, date("2026-06-01"));
            let closed = reverse(&kit, &kit.owner(), payment, Some(loads.sales[1])).await;
            assert!(matches!(closed, Err(UseCaseError::PeriodClosed { .. })));
            assert_eq!(kit.store.titles(), titles);
            assert_eq!(status(&kit, loads.sales[1]), CommercialStatus::Reverted);
        }
    }

    mod split_sale {
        use super::*;
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;

        struct Split {
            exit: MovementRegistered,
            sale_id: Uuid,
            plain: Uuid,
            brokered: Uuid,
        }

        async fn split_sale(kit: &Kit) -> Split {
            let plain = kit.contract(
                ContractKind::Sale,
                1_000,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokered = kit.contract(
                ContractKind::Sale,
                1_000,
                Pricing::Fixed(12_500),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            kit.brokerage(&brokered, CommissionRate::PerSack(10), Some("2026-06-30"));
            let exit = MovementRegistered {
                counterparty_id: Some(kit.buyer),
                ..movement(
                    kit,
                    MovementKind::Exit,
                    None,
                    vec![change(kit, None, -sacks(100))],
                )
            };
            apply(kit, exit.clone()).await.unwrap();
            let sale = kit.store.state().sales[0].clone();
            let saved = SetSaleAllocationsUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone(),
            )
            .handle(
                &kit.owner(),
                SetSaleAllocationsRequest {
                    id: sale.id(),
                    version: sale.version(),
                    allocations: vec![
                        LineRequest {
                            contract_id: plain.id(),
                            quantity: sacks(60),
                        },
                        LineRequest {
                            contract_id: brokered.id(),
                            quantity: sacks(40),
                        },
                    ],
                    remainder_price_per_sack: None,
                    confirm_over_contract: false,
                    confirm_end_allocations: false,
                    correction: None,
                },
            )
            .await
            .unwrap()
            .data;
            Split {
                exit,
                sale_id: saved.id(),
                plain: saved.allocation_of(plain.id()).unwrap().id(),
                brokered: saved.allocation_of(brokered.id()).unwrap().id(),
            }
        }

        #[tokio::test]
        async fn reversing_a_split_ticket_reverses_every_allocations_receivable_and_commission() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            assert_eq!(kit.store.live_titles().len(), 3);

            let outcome = apply(&kit, reversal_of(&split.exit)).await.unwrap();

            assert_eq!(outcome, MovementOutcome::SaleUndone(split.sale_id));
            assert_eq!(
                kit.store.state().sales[0].status(),
                CommercialStatus::Canceled
            );
            assert!(kit.store.active_titles().is_empty());
            assert_eq!(
                kit.store
                    .live_titles()
                    .iter()
                    .filter(|title| title.is_reversed())
                    .count(),
                2
            );
            assert_eq!(
                kit.commissions()
                    .iter()
                    .map(Commission::status)
                    .collect::<Vec<_>>(),
                [CommissionStatus::Reversed]
            );
        }

        async fn delivered(kit: &Kit, contract_id: Uuid) -> i64 {
            kit.repositories
                .contracts
                .totals(kit.company_id, &[contract_id])
                .await
                .unwrap()
                .get(&contract_id)
                .map_or(0, |totals| totals.delivered)
        }

        #[tokio::test]
        async fn a_settled_allocation_keeps_its_receivable_and_the_sale_ends_reverted() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let plain = kit
                .store
                .live_titles()
                .into_iter()
                .find(|title| title.origin() == TitleOrigin::SaleAllocation(split.plain))
                .unwrap();
            kit.pay(&plain, 1_000);

            let contracts: Vec<Uuid> = kit.store.state().sales[0]
                .allocated_contract_ids()
                .collect();

            apply(&kit, reversal_of(&split.exit)).await.unwrap();

            let sale = kit.store.state().sales[0].clone();
            assert_eq!(sale.status(), CommercialStatus::Reverted);
            assert_eq!(delivered(&kit, contracts[0]).await, sacks(60));
            assert_eq!(delivered(&kit, contracts[1]).await, 0);
            assert_eq!(sale.unallocated_quantity(), 0);
            assert_eq!(sale.allocations().active()[0].id(), split.plain);
            let live = kit.store.active_titles();
            assert!(
                live.iter()
                    .any(|title| title.origin() == TitleOrigin::SaleAllocation(split.plain))
            );
            assert!(
                live.iter()
                    .all(|title| title.origin() != TitleOrigin::SaleAllocation(split.brokered))
            );
        }

        fn broker_bill(kit: &Kit) -> Option<Title> {
            kit.store
                .live_titles()
                .into_iter()
                .find(|title| matches!(title.origin(), TitleOrigin::Brokerage(_)))
        }

        #[tokio::test]
        async fn a_part_leaves_its_contract_with_its_unpaid_commission_when_its_payment_is_reversed()
         {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let bill = bill_of(&kit, TitleOrigin::SaleAllocation(split.brokered));
            let payment = receive(&kit, &bill, 1_000).await;
            let brokered = kit.store.state().sales[0].allocations().active()[1].target_id();
            apply(&kit, reversal_of(&split.exit)).await.unwrap();
            assert_eq!(delivered(&kit, brokered).await, sacks(40));
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Earned);

            reverse_payment(&kit, payment).await.unwrap();

            let sale = kit.store.state().sales[0].clone();
            assert_eq!(sale.status(), CommercialStatus::Reverted);
            assert!(sale.allocations().active().is_empty());
            assert_eq!(sale.unallocated_quantity(), 0);
            assert_eq!(delivered(&kit, brokered).await, 0);
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reversed);
            assert_eq!(broker_bill(&kit), None);
            assert!(kit.store.state().broker_debit_proposals.is_empty());
            assert!(kit.store.active_titles().is_empty());
            let action = kit.store.actions().last().unwrap().clone();
            assert_eq!(action.action, "finance.sale.allocations.set");
            assert!(action.subject_ids.contains(&kit.broker));
        }

        #[tokio::test]
        async fn a_part_leaves_a_closed_contract_too_and_the_contract_stays_closed() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let bill = bill_of(&kit, TitleOrigin::SaleAllocation(split.brokered));
            let payment = receive(&kit, &bill, 1_000).await;
            let brokered = kit.store.state().sales[0].allocations().active()[1].target_id();
            apply(&kit, reversal_of(&split.exit)).await.unwrap();
            kit.store.seed(|state| {
                let contracts = state.contracts.iter_mut();
                contracts
                    .filter(|contract| contract.id() == brokered)
                    .for_each(|contract| contract.close());
            });

            reverse_payment(&kit, payment).await.unwrap();

            assert_eq!(delivered(&kit, brokered).await, 0);
            assert_eq!(kit.commissions()[0].status(), CommissionStatus::Reversed);
            let state = kit.store.state();
            assert!(state.sales[0].allocations().active().is_empty());
            let contract = state.contracts.iter().find(|one| one.id() == brokered);
            assert!(contract.unwrap().closed_at().is_some());
        }

        #[tokio::test]
        async fn a_paid_commission_of_that_part_becomes_a_proposal_and_never_a_charge() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let bill = bill_of(&kit, TitleOrigin::SaleAllocation(split.brokered));
            let payment = receive(&kit, &bill, 1_000).await;
            receive(&kit, &broker_bill(&kit).unwrap(), 150).await;
            apply(&kit, reversal_of(&split.exit)).await.unwrap();
            let titles = kit.store.titles().len();
            let transactions = kit.store.state().transactions.len();

            reverse_payment(&kit, payment).await.unwrap();

            let state = kit.store.state();
            assert_eq!(state.commission_reversals.len(), 1);
            assert_eq!(state.commission_reversals[0].amount(), 400);
            assert_eq!(state.broker_debit_proposals.len(), 1);
            assert_eq!(state.broker_debit_proposals[0].amount(), 150);
            assert_eq!(state.broker_debit_proposals[0].broker_id(), kit.broker);
            assert_eq!(state.transactions.len(), transactions);
            drop(state);
            assert_eq!(kit.store.titles().len(), titles);
            let kept = broker_bill(&kit).unwrap();
            assert_eq!((kept.amount(), kept.settled()), (150, 150));
        }

        #[tokio::test]
        async fn a_broker_bill_due_in_a_closed_month_refuses_and_nothing_changes() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let bill = bill_of(&kit, TitleOrigin::SaleAllocation(split.brokered));
            let payment = receive(&kit, &bill, 1_000).await;
            apply(&kit, reversal_of(&split.exit)).await.unwrap();
            kit.store.close_month(kit.company_id, date("2026-06-01"));
            let sales = kit.store.state().sales.clone();
            let titles = kit.store.titles();
            let commissions = kit.commissions();

            let refused = reverse_payment(&kit, payment).await;

            assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
            assert_eq!(kit.store.state().sales, sales);
            assert_eq!(kit.store.titles(), titles);
            assert_eq!(kit.commissions(), commissions);
        }

        /// The buyer is the broker too, and one offset closed both bills: undoing it changes the
        /// broker's bill in the same commit.
        #[tokio::test]
        async fn a_broker_bill_the_same_commit_reopened_is_written_once_and_proposes_nothing() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let part = TitleOrigin::SaleAllocation(split.brokered);
            kit.pay(&bill_of(&kit, part), 400);
            kit.pay(&broker_bill(&kit).unwrap(), 400);
            apply(&kit, reversal_of(&split.exit)).await.unwrap();
            let mut bill = bill_of(&kit, part);
            let mut commission = broker_bill(&kit).unwrap();
            bill.unsettle(1, 400).unwrap();
            commission.unsettle(1, 400).unwrap();
            let id = commission.id();
            let mut changes = Changes {
                titles: vec![Stored::Changed(bill), Stored::Changed(commission)],
                ..Changes::default()
            };

            retire_undone(
                &kit.repositories,
                &kit.owner(),
                PaidLoad::Unasked,
                &mut changes,
            )
            .await
            .unwrap();

            let written: Vec<&Title> = changes
                .titles
                .iter()
                .map(Stored::entity)
                .filter(|title| title.id() == id)
                .collect();
            assert_eq!(written.len(), 1);
            assert!(written[0].is_removed());
            assert_eq!(changes.commission_reversals.len(), 1);
            assert!(changes.broker_debit_proposals.is_empty());
        }

        #[tokio::test]
        async fn the_reversal_of_a_split_ticket_delivered_twice_changes_nothing_the_second_time() {
            let kit = Kit::new();
            let split = split_sale(&kit).await;
            let reversal = reversal_of(&split.exit);
            apply(&kit, reversal.clone()).await.unwrap();
            let sales = kit.store.state().sales.clone();
            let titles = kit.store.titles();
            let commissions = kit.commissions();

            apply(&kit, reversal).await.unwrap();

            assert_eq!(kit.store.state().sales, sales);
            assert_eq!(kit.store.titles(), titles);
            assert_eq!(kit.commissions(), commissions);
        }
    }

    mod load_to_contract {
        use std::sync::Arc;

        use async_trait::async_trait;
        use shared_kernel::{CallerKind, RepositoryError};

        use super::*;
        use crate::application::ports::product_catalog::{ProductCatalog, ProductInfo};
        use crate::application::repositories::fakes::State;
        use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };
        use crate::enterprise::entities::contract::Contract;
        use crate::enterprise::entities::partner_contract::Stamp;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;

        const SPLIT: &str = "finance.sale.allocations.set";

        fn fixed(kit: &Kit, sacks_count: i64) -> Contract {
            kit.contract(
                ContractKind::Sale,
                sacks_count,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            )
        }

        fn changed(
            kit: &Kit,
            mut contract: Contract,
            change: impl FnOnce(&mut Contract),
        ) -> Contract {
            change(&mut contract);
            kit.store.seed(|state| {
                state
                    .contracts
                    .retain(|stored| stored.id() != contract.id());
                state.contracts.push(contract.clone());
            });
            contract
        }

        fn load(kit: &Kit, sacks_count: i64) -> MovementRegistered {
            MovementRegistered {
                counterparty_id: Some(kit.buyer),
                source_ticket_id: Some(Uuid::now_v7()),
                ..movement(
                    kit,
                    MovementKind::Exit,
                    None,
                    vec![change(kit, None, -sacks(sacks_count))],
                )
            }
        }

        async fn send_with(
            kit: &Kit,
            ports: Ports,
            movement: &MovementRegistered,
        ) -> Result<MovementOutcome, UseCaseError> {
            ApplyMovementUseCase::new(kit.repositories.clone(), ports)
                .with_loads_to_contracts()
                .handle(
                    &kit.system(),
                    ApplyMovementRequest {
                        movement: movement.clone(),
                        inbox: inbox(SUBSCRIBER),
                    },
                )
                .await
                .map(|response| response.data)
        }

        async fn send(
            kit: &Kit,
            movement: &MovementRegistered,
        ) -> Result<MovementOutcome, UseCaseError> {
            send_with(kit, kit.ports.clone(), movement).await
        }

        fn stored(kit: &Kit, movement: &MovementRegistered) -> Sale {
            kit.store
                .state()
                .sales
                .iter()
                .find(|sale| sale.movement_id() == movement.movement_id)
                .unwrap()
                .clone()
        }

        async fn born(kit: &Kit, movement: &MovementRegistered) -> Sale {
            let outcome = send(kit, movement).await.unwrap();
            let sale = stored(kit, movement);
            assert_eq!(outcome, MovementOutcome::SaleRegistered(sale.id()));
            sale
        }

        #[track_caller]
        fn assert_waits(sale: &Sale, case: &str) {
            assert_eq!(sale.status(), CommercialStatus::Pending, "{case}");
            assert_eq!(sale.contract_id(), None, "{case}");
            assert!(sale.allocations().active().is_empty(), "{case}");
            assert_eq!(sale.unpriced_quantity(), sale.quantity(), "{case}");
        }

        async fn divide(kit: &Kit, sale: &Sale, lines: &[(&Contract, i64)]) {
            SetSaleAllocationsUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone(),
            )
            .handle(
                &kit.owner(),
                SetSaleAllocationsRequest {
                    id: sale.id(),
                    version: sale.version(),
                    allocations: lines
                        .iter()
                        .map(|(contract, sacks_count)| LineRequest {
                            contract_id: contract.id(),
                            quantity: sacks(*sacks_count),
                        })
                        .collect(),
                    remainder_price_per_sack: None,
                    confirm_over_contract: false,
                    confirm_end_allocations: true,
                    correction: None,
                },
            )
            .await
            .unwrap();
        }

        async fn edit(kit: &Kit, sale: &Sale, buyer_id: Option<Uuid>, price: Option<i64>) {
            UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: sale.id(),
                        buyer_id,
                        price_per_sack: price,
                        contract_id: None,
                        due_on: None,
                        version: None,
                        confirm_end_allocations: None,
                        confirm_over_contract: None,
                    },
                )
                .await
                .unwrap();
        }

        async fn decided(kit: &Kit) -> Changes {
            let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
            into_only_contract(&kit.repositories, &kit.ports, &kit.system(), &sale)
                .await
                .unwrap()
                .unwrap()
        }

        #[tokio::test]
        async fn a_load_goes_by_itself_to_its_buyers_only_contract_with_what_the_split_writes() {
            let kit = Kit::new();
            let contract = fixed(&kit, 2_000);
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let exit = load(&kit, 500);

            let sale = born(&kit, &exit).await;

            assert_eq!(sale.status(), CommercialStatus::Priced);
            assert_eq!(sale.contract_id(), Some(contract.id()));
            let share = sale.whole_allocation().unwrap();
            assert_eq!(share.created_by(), None);
            let titles = kit.store.live_titles();
            let bill = titles
                .iter()
                .find(|title| title.origin() == TitleOrigin::SaleAllocation(share.id()))
                .unwrap();
            assert_eq!(bill.partner_id(), Some(kit.buyer));
            assert_eq!(bill.amount(), 6_000_000);
            assert_eq!(bill.next_due_on(), Some(sale.sold_on()));
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);

            let names = kit.store.action_names();
            let place = |name: &str| names.iter().position(|action| action == name).unwrap();
            assert!(place(ACTION_SALE) < place(SPLIT));
            let action = kit.store.actions()[place(SPLIT)].clone();
            assert_eq!(action.actor, CallerKind::System);
            assert_eq!(action.entity_id, sale.id());
            assert_eq!(action.read_permission.as_deref(), Some("sale:read"));
            for person in [kit.buyer, kit.broker] {
                assert!(action.subject_ids.contains(&person));
            }
            assert!(action.before.unwrap()["contract_id"].is_null());
            let after = action.after.unwrap();
            assert_eq!(after["automatic"], json!(true));
            assert_eq!(after["sale"]["contract_id"], json!(contract.id()));
            assert_eq!(after["created_title_ids"], json!([bill.id()]));
            assert_eq!(after["commissions"].as_array().unwrap().len(), 1);

            assert_eq!(send(&kit, &exit).await.unwrap(), MovementOutcome::Ignored);
            assert_eq!(kit.store.live_titles().len(), titles.len());
        }

        #[tokio::test]
        async fn while_the_rule_is_off_the_load_waits_beside_its_only_contract() {
            let kit = Kit::new();
            fixed(&kit, 2_000);
            let exit = load(&kit, 500);

            apply(&kit, exit.clone()).await.unwrap();

            assert_waits(&stored(&kit, &exit), "off");
        }

        #[tokio::test]
        async fn a_load_that_fills_the_contract_goes_on_the_first_and_on_the_last_day() {
            for at in ["2026-01-01T03:00:00Z", "2026-07-01T02:59:00Z"] {
                let kit = Kit::new();
                let contract = fixed(&kit, 500);
                let exit = MovementRegistered {
                    occurred_at: moment(at),
                    source_ticket_id: None,
                    ..load(&kit, 500)
                };

                let sale = born(&kit, &exit).await;

                assert_eq!(sale.contract_id(), Some(contract.id()), "{at}");
            }
        }

        #[tokio::test]
        async fn a_load_with_any_doubt_about_its_contract_waits_for_a_person() {
            type Case = (&'static str, fn(&Kit, &mut MovementRegistered));
            let cases: [Case; 14] = [
                ("no contract", |_, _| {}),
                ("two contracts", |kit, _| {
                    fixed(kit, 2_000);
                    fixed(kit, 3_000);
                }),
                ("not enough left", |kit, _| {
                    fixed(kit, 499);
                }),
                ("before the period", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.occurred_at = moment("2026-01-01T02:59:00Z");
                }),
                ("after the period", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.occurred_at = moment("2026-07-01T03:00:00Z");
                }),
                ("by value", |kit, _| {
                    changed(kit, fixed(kit, 2_000), |contract| {
                        *contract = contract.clone().by_value(100_000_000);
                    });
                }),
                ("by value beside one by quantity", |kit, _| {
                    fixed(kit, 2_000);
                    changed(kit, fixed(kit, 2_000), |contract| {
                        *contract = contract.clone().by_value(100_000_000);
                    });
                }),
                ("closed", |kit, _| {
                    changed(kit, fixed(kit, 2_000), Contract::close);
                }),
                ("removed", |kit, _| {
                    changed(kit, fixed(kit, 2_000), Contract::remove);
                }),
                ("no buyer", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.counterparty_id = None;
                }),
                ("a producer the company buys from", |kit, exit| {
                    kit.contract(
                        ContractKind::Purchase,
                        2_000,
                        Pricing::Fixed(12_000),
                        PaymentModality::OnDelivery,
                        None,
                        None,
                    );
                    exit.counterparty_id = Some(kit.producer);
                }),
                ("no harvest", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.changes[0].harvest_id = None;
                }),
                ("another harvest", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.changes[0].harvest_id = Some(kit.old_harvest.id);
                }),
                ("another product", |kit, exit| {
                    fixed(kit, 2_000);
                    exit.product_id = kit.corn.id;
                    exit.changes[0].product_id = kit.corn.id;
                }),
            ];
            for (case, prepare) in cases {
                let kit = Kit::new();
                let mut exit = load(&kit, 500);
                prepare(&kit, &mut exit);

                let sale = born(&kit, &exit).await;

                assert_waits(&sale, case);
                assert!(kit.store.titles().is_empty(), "{case}");
                assert_eq!(kit.store.action_names(), [ACTION_SALE], "{case}");
            }
        }

        #[tokio::test]
        async fn a_complete_or_tolerated_contract_leaves_the_other_as_the_only_one() {
            type Case = (&'static str, i64, fn(&mut State, Uuid), bool);
            let cases: [Case; 4] = [
                ("complete", 1_000, |_, _| {}, true),
                ("still missing", 990, |_, _| {}, false),
                (
                    "tolerated by a person",
                    990,
                    |state, id| {
                        let stamp = Stamp {
                            at: Utc::now(),
                            by: Uuid::now_v7(),
                        };
                        state.tolerances.insert(id, (stamp, sacks(10)));
                    },
                    true,
                ),
                (
                    "inside the tolerated percentage",
                    990,
                    |state, id| {
                        state.tolerance_percents.insert(id, 100);
                    },
                    true,
                ),
            ];
            for (case, delivered, finish, goes) in cases {
                let kit = Kit::new();
                let first = fixed(&kit, 1_000);
                let filling = born(&kit, &load(&kit, delivered)).await;
                assert_eq!(filling.contract_id(), Some(first.id()), "{case}");
                kit.store.seed(|state| finish(state, first.id()));
                let second = fixed(&kit, 2_000);

                let sale = born(&kit, &load(&kit, 500)).await;

                assert_eq!(sale.contract_id(), goes.then_some(second.id()), "{case}");
            }
        }

        #[tokio::test]
        async fn an_additional_buyers_load_goes_and_another_companys_contract_is_never_read() {
            let kit = Kit::new();
            let share = |contract: &mut Contract| {
                contract.set_additional_buyers(vec![kit.producer]).unwrap();
            };
            let contract = changed(&kit, fixed(&kit, 2_000), share);
            let foreign = kit.contract_of_another_company(ContractKind::Sale, None);
            changed(&kit, foreign, share);
            let exit = MovementRegistered {
                counterparty_id: Some(kit.producer),
                ..load(&kit, 500)
            };

            let sale = born(&kit, &exit).await;

            assert_eq!(sale.contract_id(), Some(contract.id()));
            assert_eq!(kit.store.live_titles()[0].partner_id(), Some(kit.producer));
        }

        #[tokio::test]
        async fn a_load_takes_the_free_fixations_and_the_rest_waits_for_its_price() {
            let kit = Kit::new();
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::ToBeFixed,
                PaymentModality::OnFixation,
                Some(0),
                None,
            );
            let fixation = kit.fixation(&contract, 300, 12_500, "2026-03-01");

            let sale = born(&kit, &load(&kit, 500)).await;

            assert_eq!(sale.status(), CommercialStatus::Pending);
            assert_eq!(sale.contract_id(), Some(contract.id()));
            assert_eq!(sale.unpriced_quantity(), sacks(200));
            let titles = kit.store.live_titles();
            assert_eq!(titles.len(), 1);
            assert_eq!(titles[0].origin(), TitleOrigin::Fixation(fixation.id()));
            assert_eq!(titles[0].amount(), 3_750_000);
        }

        #[tokio::test]
        async fn a_load_of_a_closed_month_is_born_without_the_contract() {
            let kit = Kit::new();
            let contract = fixed(&kit, 2_000);
            kit.store.close_month(kit.company_id, date("2026-03-01"));

            let sale = born(&kit, &load(&kit, 500)).await;

            assert_waits(&sale, "closed month");
            assert!(kit.store.titles().is_empty());
            assert_eq!(kit.store.state().contracts[0], contract);
        }

        #[tokio::test]
        async fn of_two_loads_at_once_one_goes_and_the_other_waits() {
            let kit = Kit::new();
            let contract = fixed(&kit, 600);
            let late = decided(&kit).await;
            let first = born(&kit, &load(&kit, 500)).await;
            assert_eq!(first.contract_id(), Some(contract.id()));

            assert!(matches!(
                kit.repositories.unit_of_work.commit(late).await,
                Err(RepositoryError::Conflict(_))
            ));

            assert_waits(&born(&kit, &load(&kit, 500)).await, "delivered again");
        }

        #[tokio::test]
        async fn a_month_closed_meanwhile_refuses_the_commit_and_the_load_comes_again() {
            let kit = Kit::new();
            fixed(&kit, 2_000);
            let late = decided(&kit).await;
            kit.store.close_month(kit.company_id, date("2026-03-01"));

            assert!(matches!(
                kit.repositories.unit_of_work.commit(late).await,
                Err(RepositoryError::PeriodClosed { .. })
            ));

            assert_waits(&born(&kit, &load(&kit, 500)).await, "delivered again");
        }

        struct CatalogDown;

        #[async_trait]
        impl ProductCatalog for CatalogDown {
            async fn find(&self, _: Uuid, _: &[Uuid]) -> Result<Vec<ProductInfo>, UseCaseError> {
                Err(RepositoryError::Unexpected("inventory is down".into()).into())
            }

            async fn grains_of_crop(
                &self,
                _: Uuid,
                _: &str,
            ) -> Result<Vec<ProductInfo>, UseCaseError> {
                Ok(Vec::new())
            }
        }

        #[tokio::test]
        async fn a_failure_that_is_no_refusal_saves_nothing_and_the_event_comes_again() {
            let kit = Kit::new();
            let contract = fixed(&kit, 2_000);
            let exit = load(&kit, 500);
            let down = Ports {
                products: Arc::new(CatalogDown),
                ..kit.ports.clone()
            };

            assert!(matches!(
                send_with(&kit, down, &exit).await,
                Err(UseCaseError::Repository(_))
            ));
            assert!(kit.store.state().sales.is_empty());

            let sale = born(&kit, &exit).await;
            assert_eq!(sale.contract_id(), Some(contract.id()));
        }

        #[tokio::test]
        async fn a_load_a_person_took_out_never_goes_back_by_itself() {
            let kit = Kit::new();
            let contract = fixed(&kit, 2_000);
            let exit = load(&kit, 500);
            let sale = born(&kit, &exit).await;

            divide(&kit, &sale, &[]).await;
            assert_eq!(send(&kit, &exit).await.unwrap(), MovementOutcome::Ignored);
            let next = born(&kit, &load(&kit, 500)).await;

            assert_eq!(next.contract_id(), Some(contract.id()));
            assert_waits(&stored(&kit, &exit), "taken out");
        }

        #[derive(Debug)]
        enum Earlier {
            Untouched,
            PlacedWhole,
            Divided,
            TakenOut,
            Priced,
            SoldToAnother,
            Canceled,
        }

        #[tokio::test]
        async fn a_corrected_ticket_goes_again_unless_a_person_had_decided_on_it() {
            for earlier in [
                Earlier::Untouched,
                Earlier::PlacedWhole,
                Earlier::Divided,
                Earlier::TakenOut,
                Earlier::Priced,
                Earlier::SoldToAnother,
                Earlier::Canceled,
            ] {
                let kit = Kit::new();
                let contract = fixed(&kit, 2_000);
                let exit = load(&kit, 500);
                if matches!(earlier, Earlier::Untouched | Earlier::TakenOut) {
                    send(&kit, &exit).await.unwrap();
                } else {
                    apply(&kit, exit.clone()).await.unwrap();
                }
                let sale = stored(&kit, &exit);
                match earlier {
                    Earlier::Untouched => {}
                    Earlier::PlacedWhole => divide(&kit, &sale, &[(&contract, 500)]).await,
                    Earlier::Divided => divide(&kit, &sale, &[(&contract, 300)]).await,
                    Earlier::TakenOut => divide(&kit, &sale, &[]).await,
                    Earlier::Priced => edit(&kit, &sale, None, Some(11_000)).await,
                    Earlier::SoldToAnother => edit(&kit, &sale, Some(kit.producer), None).await,
                    Earlier::Canceled => {
                        CancelSaleUseCase::new(kit.repositories.clone())
                            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                            .await
                            .unwrap();
                    }
                }
                send(&kit, &reversal_of(&exit)).await.unwrap();

                let again = MovementRegistered {
                    movement_id: Uuid::now_v7(),
                    ..exit
                };
                let sale = born(&kit, &again).await;

                let goes = matches!(earlier, Earlier::Untouched | Earlier::PlacedWhole);
                assert_eq!(
                    sale.contract_id(),
                    goes.then_some(contract.id()),
                    "{earlier:?}"
                );
            }
        }

        #[tokio::test]
        async fn a_ticket_corrected_to_another_buyer_waits_and_one_that_had_none_goes() {
            for had_buyer in [true, false] {
                let kit = Kit::new();
                let contract = fixed(&kit, 2_000);
                let mistaken = MovementRegistered {
                    counterparty_id: had_buyer.then_some(kit.producer),
                    ..load(&kit, 500)
                };
                send(&kit, &mistaken).await.unwrap();
                send(&kit, &reversal_of(&mistaken)).await.unwrap();

                let corrected = MovementRegistered {
                    movement_id: Uuid::now_v7(),
                    counterparty_id: Some(kit.buyer),
                    ..mistaken
                };

                let sale = born(&kit, &corrected).await;
                assert_eq!(
                    sale.contract_id(),
                    (!had_buyer).then_some(contract.id()),
                    "{had_buyer}"
                );
            }
        }
    }

    mod brokerage {
        use super::*;
        use crate::enterprise::entities::brokerage::Brokerage;
        use crate::enterprise::entities::commission::Commission;
        use crate::enterprise::value_objects::commission_rate::CommissionRate;
        use crate::enterprise::value_objects::commission_status::CommissionStatus;

        async fn brokered_sales(kit: &Kit) -> (Brokerage, Vec<MovementRegistered>) {
            let contract = kit.contract(
                ContractKind::Sale,
                2_000,
                Pricing::Fixed(13_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage =
                kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
            let mut exits = Vec::new();
            for _ in 0..2 {
                let exit = MovementRegistered {
                    counterparty_id: Some(kit.buyer),
                    ..movement(
                        kit,
                        MovementKind::Exit,
                        None,
                        vec![change(kit, None, -sacks(500))],
                    )
                };
                apply(kit, exit.clone()).await.unwrap();
                let sale_id = kit.store.state().sales.last().unwrap().id();
                UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        UpdateSaleRequest {
                            id: sale_id,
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
                exits.push(exit);
            }
            (brokerage, exits)
        }

        fn statuses(kit: &Kit) -> Vec<CommissionStatus> {
            kit.commissions().iter().map(Commission::status).collect()
        }

        #[tokio::test]
        async fn reversing_a_sale_reverses_its_commission_and_takes_it_off_the_payable() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 10_000);

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            let action = kit.store.actions().last().unwrap().clone();
            assert!(action.subject_ids.contains(&kit.broker));
        }

        #[tokio::test]
        async fn a_reversed_sale_takes_off_first_what_was_due_apart_and_then_the_closed_month() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            let due = |due_on: &str| InstallmentDraft {
                due_on: date(due_on),
                amount: 5_000,
            };
            let mut bill = kit.broker_payable(brokerage.id()).unwrap();
            bill.revalue(vec![due("2026-06-30"), due("2026-07-31")])
                .unwrap();
            kit.store_title(&bill);
            kit.store.close_month(kit.company_id, date("2026-06-01"));

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            let bill = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(bill.amount(), 5_000);
            assert_eq!(bill.installments()[0].due_on(), date("2026-06-30"));

            apply(&kit, reversal_of(&exits[0])).await.unwrap();

            assert!(kit.broker_payable(brokerage.id()).is_none());
        }

        #[tokio::test]
        async fn a_commission_already_paid_is_reversed_and_its_debit_proposed() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 10_000);

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            assert_eq!(
                kit.store.state().sales[1].status(),
                CommercialStatus::Canceled
            );
            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 10_000);
            let state = kit.store.state();
            assert_eq!(state.commission_reversals.len(), 1);
            assert_eq!(state.commission_reversals[0].amount(), 5_000);
            assert_eq!(state.broker_debit_proposals.len(), 1);
            assert_eq!(state.broker_debit_proposals[0].amount(), 5_000);
            assert_eq!(state.broker_debit_proposals[0].broker_id(), kit.broker);
        }

        #[tokio::test]
        async fn a_sale_that_ends_reverted_keeps_its_commission() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            let origin = crate::application::usecases::commercial::sale_title_origin(
                &kit.store.state().sales[1],
            );
            let receivable = kit
                .store
                .live_titles()
                .into_iter()
                .find(|title| title.origin() == origin)
                .unwrap();
            kit.pay(&receivable, 100_000);

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            assert_eq!(
                kit.store.state().sales[1].status(),
                CommercialStatus::Reverted
            );
            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Earned]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 10_000);
        }

        #[tokio::test]
        async fn a_whole_load_loses_its_commission_when_its_last_payment_is_reversed() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            let origin = crate::application::usecases::commercial::sale_title_origin(
                &kit.store.state().sales[1],
            );
            let payment = receive(&kit, &bill_of(&kit, origin), 100_000).await;
            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            reverse_payment(&kit, payment).await.unwrap();

            assert!(bill_of(&kit, origin).is_reversed());
            let sale = kit.store.state().sales[1].clone();
            assert_eq!(sale.allocations().active().len(), 1);
            assert_eq!(sale.status(), CommercialStatus::Reverted);
            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            assert!(kit.store.state().broker_debit_proposals.is_empty());
            let actions = kit.store.actions();
            let action = actions
                .iter()
                .find(|action| {
                    action.action == "finance.sale.allocations.set" && action.entity_id == sale.id()
                })
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
        }

        #[tokio::test]
        async fn a_whole_loads_paid_commission_is_only_proposed_as_the_brokers_debit() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            let origin = crate::application::usecases::commercial::sale_title_origin(
                &kit.store.state().sales[1],
            );
            let payment = receive(&kit, &bill_of(&kit, origin), 100_000).await;
            receive(&kit, &kit.broker_payable(brokerage.id()).unwrap(), 10_000).await;
            apply(&kit, reversal_of(&exits[1])).await.unwrap();
            assert!(kit.store.state().broker_debit_proposals.is_empty());
            let transactions = kit.store.state().transactions.len();

            reverse_payment(&kit, payment).await.unwrap();

            let state = kit.store.state();
            assert_eq!(state.broker_debit_proposals.len(), 1);
            assert_eq!(state.broker_debit_proposals[0].amount(), 5_000);
            assert_eq!(state.broker_debit_proposals[0].broker_id(), kit.broker);
            assert_eq!(state.transactions.len(), transactions);
            drop(state);
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 10_000);
        }

        #[tokio::test]
        async fn a_whole_load_whose_broker_bill_is_due_in_a_closed_month_refuses_the_reversal() {
            let kit = Kit::new();
            let (_, exits) = brokered_sales(&kit).await;
            let origin = crate::application::usecases::commercial::sale_title_origin(
                &kit.store.state().sales[1],
            );
            let payment = receive(&kit, &bill_of(&kit, origin), 100_000).await;
            apply(&kit, reversal_of(&exits[1])).await.unwrap();
            kit.store.close_month(kit.company_id, date("2026-06-01"));
            let titles = kit.store.titles();

            let refused = reverse_payment(&kit, payment).await;

            assert!(matches!(refused, Err(UseCaseError::PeriodClosed { .. })));
            assert_eq!(kit.store.titles(), titles);
            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Earned]
            );
        }

        #[tokio::test]
        async fn reversing_a_purchase_cancels_its_commission_and_takes_it_off_the_payable() {
            use crate::application::usecases::purchase::ContractInput;
            use crate::application::usecases::purchase::register::{
                RegisterPurchaseRequest, RegisterPurchaseUseCase,
            };

            let kit = Kit::new();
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
                sacks(1_000),
            );
            let register = |day: &str| {
                let day = day.to_string();
                let kit = &kit;
                let contract_id = contract.id();
                async move {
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
                                purchased_on: date(&day),
                                purchased_at: None,
                                spot_price: None,
                                contract: Some(ContractInput {
                                    contract_id,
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
                        .data
                }
            };
            register("2026-03-10").await;
            let second = register("2026-03-12").await;
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 10_000);
            let transfer = MovementRegistered {
                purchase_id: Some(second.id()),
                ..movement(
                    &kit,
                    MovementKind::Transfer,
                    Some(TransferPurpose::Purchase),
                    vec![
                        change(&kit, Some(kit.producer), -sacks(500)),
                        change(&kit, None, sacks(500)),
                    ],
                )
            };

            let outcome = apply(&kit, reversal_of(&transfer)).await.unwrap();

            assert!(matches!(outcome, MovementOutcome::PurchaseUndone(_)));
            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Canceled]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            let action = kit
                .store
                .actions()
                .into_iter()
                .rfind(|action| action.action == "finance.purchase.apply_movement")
                .unwrap();
            assert!(action.subject_ids.contains(&kit.broker));
        }

        #[tokio::test]
        async fn the_reversal_of_a_sale_delivered_twice_takes_its_commission_off_the_payable_once()
        {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            let reversal = reversal_of(&exits[1]);
            let entry = inbox(SUBSCRIBER);
            let usecase = ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone());
            let handle = |movement: MovementRegistered, inbox: InboxEntry| {
                let usecase = &usecase;
                let kit = &kit;
                async move {
                    usecase
                        .handle(&kit.system(), ApplyMovementRequest { movement, inbox })
                        .await
                        .unwrap()
                        .data
                }
            };

            assert!(matches!(
                handle(reversal.clone(), entry).await,
                MovementOutcome::SaleUndone(_)
            ));
            assert_eq!(
                handle(reversal.clone(), entry).await,
                MovementOutcome::Duplicate
            );
            handle(reversal, inbox(SUBSCRIBER)).await;

            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            assert_eq!(kit.broker_payable(brokerage.id()).unwrap().amount(), 5_000);
            assert_eq!(
                kit.store
                    .action_names()
                    .iter()
                    .filter(|name| name.as_str() == "finance.sale.apply_movement")
                    .count(),
                3
            );
        }

        #[tokio::test]
        async fn a_commission_reversed_proposes_no_debit_while_the_payable_keeps_what_was_paid() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_000);

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 5_000);
            assert_eq!(payable.settled(), 5_000);
            assert!(kit.store.state().broker_debit_proposals.is_empty());
        }

        #[tokio::test]
        async fn one_cent_paid_above_what_is_left_is_the_debit_proposed() {
            let kit = Kit::new();
            let (brokerage, exits) = brokered_sales(&kit).await;
            kit.pay(&kit.broker_payable(brokerage.id()).unwrap(), 5_001);

            apply(&kit, reversal_of(&exits[1])).await.unwrap();

            assert_eq!(
                statuses(&kit),
                [CommissionStatus::Earned, CommissionStatus::Reversed]
            );
            let payable = kit.broker_payable(brokerage.id()).unwrap();
            assert_eq!(payable.amount(), 5_001);
            assert_eq!(payable.settled(), 5_001);
            assert_eq!(kit.store.state().broker_debit_proposals[0].amount(), 1);
        }
    }

    /// A sale of 72 thousand that paid part of an inputs payable of 120 thousand by barter.
    async fn sale_paid_in_barter(kit: &Kit) -> (MovementRegistered, Uuid, Title) {
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.buyer,
            invoice_number: None,
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 12_000_000).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.buyer),
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
                amount: 12_000_000,
            }],
        })
        .unwrap();
        let mut contract = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        contract.set_barter(vec![purchase.id()]).unwrap();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable.clone());
            state.contracts[0] = contract.clone();
        });
        let exit = MovementRegistered {
            counterparty_id: Some(kit.buyer),
            ..movement(
                kit,
                MovementKind::Exit,
                None,
                vec![change(kit, None, -sacks(600))],
            )
        };
        apply(kit, exit.clone()).await.unwrap();
        let sale_id = kit.store.state().sales[0].id();
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale_id,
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
        assert_eq!(kit.store.state().offsets.len(), 1);
        (exit, sale_id, payable)
    }

    #[tokio::test]
    async fn reversing_a_sale_whose_barter_paid_a_marked_installment_keeps_the_barter() {
        let kit = Kit::new();
        let (exit, sale_id, payable) = sale_paid_in_barter(&kit).await;
        kit.store.seed(|state| {
            state
                .titles
                .iter_mut()
                .find(|title| title.id() == payable.id())
                .unwrap()
                .reimburse(1, kit.buyer, date("2026-03-20"))
                .unwrap();
        });

        assert!(!may_undo(&kit, &exit).await);
        let outcome = apply(&kit, reversal_of(&exit)).await.unwrap();

        assert_eq!(outcome, MovementOutcome::SaleUndone(sale_id));
        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Reverted);
        assert!(!state.offsets[0].is_removed());
        let kept = state
            .titles
            .iter()
            .find(|title| title.id() == payable.id())
            .unwrap();
        assert_eq!(kept.open_amount(), 4_800_000);
    }

    #[tokio::test]
    async fn reversing_a_sale_paid_in_barter_reopens_the_inputs_and_cancels_the_sale() {
        let kit = Kit::new();
        let (exit, sale_id, payable) = sale_paid_in_barter(&kit).await;

        assert!(may_undo(&kit, &exit).await);
        let outcome = apply(&kit, reversal_of(&exit)).await.unwrap();

        assert_eq!(outcome, MovementOutcome::SaleUndone(sale_id));
        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
        assert!(
            state
                .offsets
                .iter()
                .all(|offset| offset.is_removed() != offset.is_reversal())
        );
        let live: Vec<_> = state
            .settlements
            .iter()
            .filter(|settlement| !settlement.is_removed())
            .collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].amount(), 7_200_000);
        let titles: Vec<&Title> = state
            .titles
            .iter()
            .filter(|title| !title.is_removed() && !title.is_reversed())
            .collect();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].id(), payable.id());
        assert_eq!(titles[0].open_amount(), 12_000_000);
        assert!(state.transactions.is_empty());
    }

    #[tokio::test]
    async fn reversing_a_barter_sale_with_a_money_payment_keeps_it_reverted() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let category = kit.expense();
        let purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.buyer,
            invoice_number: None,
            purchased_on: date("2025-09-10"),
            category_id: category.id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 6_000_000).unwrap()],
        })
        .unwrap();
        let payable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.buyer),
            description: "Compra de insumos",
            category_id: category.id(),
            origin: TitleOrigin::InputPurchase(purchase.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-30"),
                amount: 6_000_000,
            }],
        })
        .unwrap();
        let mut contract = kit.contract(
            ContractKind::Sale,
            1_500,
            Pricing::Fixed(12_000),
            PaymentModality::Term,
            Some(30),
            None,
        );
        contract.set_barter(vec![purchase.id()]).unwrap();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.titles.push(payable.clone());
            state.contracts[0] = contract.clone();
        });
        let exit = MovementRegistered {
            counterparty_id: Some(kit.buyer),
            ..movement(
                &kit,
                MovementKind::Exit,
                None,
                vec![change(&kit, None, -sacks(600))],
            )
        };
        apply(&kit, exit.clone()).await.unwrap();
        let sale_id = kit.store.state().sales[0].id();
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id: sale_id,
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
        let origin = crate::application::usecases::commercial::sale_title_origin(
            &kit.store.state().sales[0],
        );
        let receivable = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == origin)
            .unwrap();
        crate::application::usecases::settlement::register::RegisterSettlementUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
        )
        .handle(
            &kit.owner(),
            crate::application::usecases::settlement::register::RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: receivable.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 1_000_000,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-25"),
            },
        )
        .await
        .unwrap();

        assert!(!may_undo(&kit, &exit).await);
        apply(&kit, reversal_of(&exit)).await.unwrap();

        let state = kit.store.state();
        assert_eq!(state.sales[0].status(), CommercialStatus::Reverted);
        let receivable = state
            .titles
            .iter()
            .find(|title| title.id() == receivable.id())
            .unwrap();
        assert!(!receivable.is_removed());
        assert_eq!(receivable.settled(), 1_000_000);
        let payable = state
            .titles
            .iter()
            .find(|title| title.id() == payable.id())
            .unwrap();
        assert_eq!(payable.open_amount(), 6_000_000);
        assert!(state.offsets.iter().all(|offset| offset.is_removed()));
    }
}
