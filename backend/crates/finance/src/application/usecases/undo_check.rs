//! An operation that still has money isn't undone (user, 2026-12-29), nor is a sale with an NF-e
//! (`sale::invoiced`). The grain moves in `inventory`, which asks here first; for its money it is
//! refused exactly when `movement::apply` would keep the account and mark the operation `Reverted`.
use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Detailed, DetailedStatus, DomainError, PathMessage, UseCaseError};
use uuid::Uuid;

use super::barter;
use super::brokerage::{refuse_closed_bills, sale_commission_origins};
use super::commercial::{fixation_titles, release_fixation_items, sale_title_origins, title_of};
use super::contract_advance::undo_deduction::give_back_deductions;
use super::not_charged::origin_guard::settled_refusal;
use super::period_lock::{closed_months, refusal_of, refuse_closed};
use super::reversal::asked_by;
use super::sale::invoiced::refuse_undo;
use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::{Repositories, require_system};
use crate::enterprise::entities::input_delivery::InputReceipt;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::settlement::input_undo_reason;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::format_date;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::period_touch::{ClosedPeriod, PeriodTouch};
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::text::{MAX_LENGTH, shortened};
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// What the stock is about to undo: the purchases by their own ids, the sales and the withdrawals
/// by the movements that created them.
#[derive(Debug, Default)]
pub struct UndoTargets {
    pub purchase_ids: Vec<Uuid>,
    pub input_purchase: Option<UndoneInputPurchase>,
    pub movement_ids: Vec<Uuid>,
}

/// An input purchase undone whole, or one receipt of it.
#[derive(Debug, Clone)]
pub struct UndoneInputPurchase {
    pub id: Uuid,
    /// The receipts whose entries leave the stock.
    pub receipt_ids: Vec<Uuid>,
    pub whole: bool,
    /// As typed.
    pub reason: Option<String>,
}

/// The accounts of the operations, and the sales themselves, by id, as the check read them. A change
/// since then is money that may have entered or a note that was sent, so the stock's transaction
/// holds them at these versions before it commits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UndoAccounts {
    pub titles: Versions,
    pub input_purchase: Option<InputPurchaseHold>,
}

pub type Versions = BTreeMap<Uuid, i64>;

/// The input purchase at the version the check read, with what `hold_undo` records there.
#[derive(Debug, Clone, PartialEq)]
pub struct InputPurchaseHold {
    pub id: Uuid,
    pub version: i64,
    pub receipt_ids: Vec<Uuid>,
    pub whole: bool,
    pub reason: Option<String>,
    pub action: ActionPerformed,
}

impl UndoAccounts {
    pub fn is_empty(&self) -> bool {
        self.titles.is_empty() && self.input_purchase.is_none()
    }
}

impl<const N: usize> From<[(Uuid, i64); N]> for UndoAccounts {
    fn from(titles: [(Uuid, i64); N]) -> Self {
        Self {
            titles: BTreeMap::from(titles),
            input_purchase: None,
        }
    }
}

/// 422 `title_has_settlements`, with the account's name, id and kind for who may read it, and for
/// the system, which reverses a ticket's stock and answers with the id only. Before it, 422
/// `period_closed` when the Funrural of a purchase is in a closed month: its competence, which may
/// not be the month of the movement (Q-11); or when a broker's bill the undo would lower is due in
/// one, or when a contract's advance was deducted from the bill in one: what was only deducted goes
/// back with the load, and is no money. Then 422 `sale_invoiced` while a sale has a live NF-e, which
/// names the account with money too.
///
/// An input purchase undone whole is refused first by a closed month, its own or a receipt's, then
/// by a receipt the stock hasn't entered yet, then by its money. One receipt of it touches no money.
pub async fn check_undo(
    repositories: &Repositories,
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    targets: &UndoTargets,
) -> Result<UndoAccounts, UseCaseError> {
    let mut accounts = check_operations(repositories, actor, targets).await?;
    for movement_id in &targets.movement_ids {
        match of_movement(repositories, notes, actor, *movement_id).await? {
            Ok(free) => accounts.titles.extend(free),
            Err(title) => return Err(refusal(repositories, actor, &title).await),
        }
    }
    Ok(accounts)
}

/// `check_undo` without the movements, which are the ones that ask for a fiscal note.
pub async fn check_operations(
    repositories: &Repositories,
    actor: &Actor,
    targets: &UndoTargets,
) -> Result<UndoAccounts, UseCaseError> {
    let company_id = actor.company_id();
    let (input_purchase, bought) = check_input_purchase(repositories, actor, targets).await?;
    refuse_closed_competence(repositories, company_id, &targets.purchase_ids).await?;
    let purchases: Vec<CommissionOrigin> = targets
        .purchase_ids
        .iter()
        .copied()
        .map(CommissionOrigin::Purchase)
        .collect();
    refuse_closed_bills(repositories, company_id, &purchases, None).await?;
    let mut origins: Vec<TitleOrigin> = targets
        .purchase_ids
        .iter()
        .copied()
        .map(TitleOrigin::Purchase)
        .collect();
    if let Some(target) = targets
        .input_purchase
        .as_ref()
        .filter(|target| target.whole)
    {
        origins.push(TitleOrigin::InputPurchase(target.id));
        origins.extend(
            bought
                .and_then(|purchase| purchase.freight_id())
                .map(TitleOrigin::Freight),
        );
    }
    let mut accounts = Versions::new();
    if !origins.is_empty() {
        let mut titles = repositories.titles.by_origins(company_id, &origins).await?;
        accounts.extend(versions(&titles));
        give_back(repositories, actor, &mut titles).await?;
        if let Some(title) = titles.iter().find(|title| title.has_settlements()) {
            return Err(refusal(repositories, actor, title).await);
        }
    }
    Ok(UndoAccounts {
        titles: accounts,
        input_purchase,
    })
}

/// Nothing is held of a whole purchase that isn't of this company.
async fn check_input_purchase(
    repositories: &Repositories,
    actor: &Actor,
    targets: &UndoTargets,
) -> Result<(Option<InputPurchaseHold>, Option<InputPurchase>), UseCaseError> {
    let company_id = actor.company_id();
    let Some(target) = &targets.input_purchase else {
        return Ok((None, None));
    };
    let Some(purchase) = repositories
        .input_purchases
        .find(company_id, target.id)
        .await?
    else {
        return match target.whole {
            true => Ok((None, None)),
            false => Err(UseCaseError::NotFound("input_purchase")),
        };
    };
    let reason = input_undo_reason(target.reason.as_deref().unwrap_or_default())?;
    let live = live_receipts(repositories, &purchase).await?;
    let action = if target.whole {
        let months: Vec<PeriodTouch> = std::iter::once(purchase.purchased_on())
            .chain(live.iter().map(|receipt| receipt.received_on))
            .map(|date| PeriodTouch::month(company_id, date))
            .collect();
        refuse_closed(repositories, &months).await?;
        if let Some(late) = live
            .iter()
            .find(|receipt| !target.receipt_ids.contains(&receipt.id))
        {
            return Err(awaiting_stock(late.received_on));
        }
        ActionPerformed::new(
            actor,
            "finance.input_purchase.undo",
            "input_purchase",
            purchase.id(),
        )
        .after(json!({ "reason": reason }))
    } else {
        let receipt = live
            .iter()
            .find(|receipt| target.receipt_ids == [receipt.id])
            .ok_or(UseCaseError::NotFound("input_receipt"))?;
        ActionPerformed::new(
            actor,
            "finance.input_receipt.undo",
            "input_purchase",
            purchase.id(),
        )
        .after(json!({
            "input_receipt_id": receipt.id,
            "received_on": receipt.received_on,
            "reason": reason,
        }))
    }
    .subject_ids([purchase.supplier_id()]);
    let action = match reason {
        Some(_) => action
            .personal_fields(["/reason"])
            .read_permission("input_purchase:read"),
        None => action,
    };
    let hold = InputPurchaseHold {
        id: purchase.id(),
        version: purchase.version(),
        receipt_ids: target.receipt_ids.clone(),
        whole: target.whole,
        reason,
        action,
    };
    Ok((Some(hold), Some(purchase)))
}

pub async fn live_receipts(
    repositories: &Repositories,
    purchase: &InputPurchase,
) -> Result<Vec<InputReceipt>, UseCaseError> {
    if !purchase.awaits_delivery() {
        return Ok(Vec::new());
    }
    let mut deliveries = repositories
        .input_purchases
        .deliveries(purchase.company_id(), &[purchase.id()])
        .await?;
    Ok(deliveries
        .remove(&purchase.id())
        .unwrap_or_default()
        .receipts
        .into_iter()
        .filter(|receipt| receipt.undone.is_none())
        .collect())
}

fn awaiting_stock(received_on: NaiveDate) -> UseCaseError {
    UseCaseError::Conflict {
        code: "input_purchase_awaiting_stock",
        message: format!(
            "O estoque ainda não deu entrada no recebimento de {}. Tente de novo em instantes; se continuar assim, fale com o suporte.",
            format_date(received_on)
        ),
    }
}

/// On copies, as the undo will do it, but refused when a deduction is of a closed month.
async fn give_back(
    repositories: &Repositories,
    actor: &Actor,
    titles: &mut [Title],
) -> Result<(), UseCaseError> {
    let mut months = Vec::new();
    for title in titles {
        let nothing = &mut Changes::default();
        months.extend(
            give_back_deductions(repositories, actor, actor.user_id(), title, nothing).await?,
        );
    }
    refuse_closed(repositories, &months).await
}

async fn refuse_closed_competence(
    repositories: &Repositories,
    company_id: Uuid,
    purchase_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let mut months = Vec::new();
    for id in purchase_ids {
        months.extend(
            repositories
                .purchases
                .find(company_id, *id)
                .await?
                .filter(|purchase| !purchase.is_undone())
                .map(|purchase| purchase.competence().month()),
        );
    }
    match closed_months(repositories, company_id, &months)
        .await?
        .first()
    {
        Some(month) => Err(refusal_of(ClosedPeriod::Month { month: *month }, None, false).into()),
        None => Ok(()),
    }
}

fn versions<'a>(titles: impl IntoIterator<Item = &'a Title>) -> Versions {
    titles
        .into_iter()
        .map(|title| (title.id(), title.version()))
        .collect()
}

/// The accounts free to go, with their sale, or the one that still has money.
type Accounts = Result<Versions, Box<Title>>;

async fn of_movement(
    repositories: &Repositories,
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    movement_id: Uuid,
) -> Result<Accounts, UseCaseError> {
    let company_id = actor.company_id();
    if let Some(sale) = repositories
        .sales
        .by_movement(company_id, movement_id)
        .await?
    {
        return match sale.is_undone() {
            true => Ok(Ok(Versions::new())),
            false => of_sale(repositories, notes, actor, &sale).await,
        };
    }
    let withdrawal = repositories
        .withdrawals
        .by_movement(company_id, movement_id)
        .await?
        .filter(|withdrawal| !withdrawal.is_undone());
    let Some(withdrawal) = withdrawal else {
        return Ok(Ok(Versions::new()));
    };
    let title = title_of(
        repositories,
        company_id,
        TitleOrigin::Withdrawal(withdrawal.id()),
    )
    .await?;
    Ok(match title {
        Some(title) if title.has_settlements() => Err(Box::new(title)),
        title => Ok(versions(&title)),
    })
}

async fn of_sale(
    repositories: &Repositories,
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    sale: &Sale,
) -> Result<Accounts, UseCaseError> {
    let company_id = actor.company_id();
    let cause = asked_by(actor, ReversalReason::SaleCanceled);
    refuse_closed_bills(
        repositories,
        company_id,
        &sale_commission_origins(sale),
        Some(cause),
    )
    .await?;
    let accounts = free_accounts(repositories, actor, sale, cause).await?;
    let paid = match &accounts {
        Err(title) => Some(refusal(repositories, actor, title).await),
        Ok(_) => None,
    };
    refuse_undo(notes, actor, sale.id(), paid.as_ref()).await?;
    Ok(accounts)
}

/// The barter goes back with the sale, so it is undone on a copy before looking for money.
async fn free_accounts(
    repositories: &Repositories,
    actor: &Actor,
    sale: &Sale,
    cause: ReversalCause,
) -> Result<Accounts, UseCaseError> {
    let company_id = actor.company_id();
    let fixations = fixation_titles(repositories, company_id, sale).await?;
    if let Err(blocking) = release_fixation_items(
        sale.fixation_items(),
        sale.id(),
        &fixations,
        cause,
        &mut Changes::default(),
    ) && let Some((title, _)) = fixations.values().find(|(title, _)| title.id() == blocking)
    {
        return Ok(Err(Box::new(title.clone())));
    }
    let mut titles = repositories
        .titles
        .by_origins(company_id, &sale_title_origins(sale))
        .await?;
    let mut accounts = versions(
        titles
            .iter()
            .chain(fixations.values().map(|(title, _)| title)),
    );
    accounts.insert(sale.id(), sale.version());
    if !titles.is_empty() {
        barter::undo_offsets(
            repositories,
            actor,
            sale,
            &mut titles,
            &mut Changes::default(),
        )
        .await?;
        give_back(repositories, actor, &mut titles).await?;
    }
    Ok(
        match titles.into_iter().find(|title| title.has_settlements()) {
            Some(title) => Err(Box::new(title)),
            None => Ok(accounts),
        },
    )
}

async fn refusal(repositories: &Repositories, actor: &Actor, title: &Title) -> UseCaseError {
    match settled_refusal(
        repositories,
        actor.company_id(),
        &[title.id()],
        title.settled_refusal(),
    )
    .await
    {
        UseCaseError::Domain(DomainError::Rule { code, message }) => {
            let status = DetailedStatus::UnprocessableEntity;
            if !actor.has("title:read") && require_system(actor).is_err() {
                return Detailed::new(status, code, message).into();
            }
            let message = format!(
                "Conta \"{}\": {message}",
                shortened(title.description(), MAX_LENGTH)
            );
            Detailed::new(status, code, message)
                .with_details(vec![
                    PathMessage::new("title_id", title.id().to_string()),
                    PathMessage::new("title_kind", title.kind().as_str()),
                ])
                .into()
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, owner, system};
    use crate::enterprise::entities::input_delivery::Deliveries;
    use crate::enterprise::entities::input_purchase::{
        InputPurchaseDraft, InputPurchaseItem, InputPurchaseRecord,
    };
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::competence::{Competence, CompetenceSource};
    use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    fn title(kit: &Kit, kind: TitleKind, origin: TitleOrigin) -> Title {
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(kit.producer),
            description: "Conta da operação",
            category_id: kit.expense().id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 60_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        title
    }

    fn whole(id: Uuid) -> UndoneInputPurchase {
        UndoneInputPurchase {
            id,
            receipt_ids: Vec::new(),
            whole: true,
            reason: None,
        }
    }

    /// Bought in February for R$ 100,00, and what came of it on each day.
    fn waiting(kit: &Kit, received_on: &[&str]) -> (InputPurchase, Vec<Uuid>) {
        let purchase = InputPurchase::restore(InputPurchaseRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-02-20"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1_000, 10_000).unwrap()],
            status: InputPurchaseStatus::Registered,
            purchase_request_id: None,
            freight_value: None,
            freight_id: None,
            awaits_delivery: true,
            undone: None,
            version: 3,
            created_at: Utc::now(),
        })
        .unwrap();
        let receipts: Vec<InputReceipt> = received_on
            .iter()
            .map(|day| InputReceipt {
                id: Uuid::now_v7(),
                received_on: date(day),
                received_by: Uuid::now_v7(),
                created_at: Utc::now(),
                excess_reason: None,
                items: Vec::new(),
                undone: None,
            })
            .collect();
        let ids = receipts.iter().map(|receipt| receipt.id).collect();
        kit.store.seed(|state| {
            state.input_purchases.push(purchase.clone());
            state.input_deliveries.insert(
                purchase.id(),
                Deliveries {
                    receipts,
                    closings: Vec::new(),
                },
            );
        });
        (purchase, ids)
    }

    async fn undoing(kit: &Kit, target: UndoneInputPurchase) -> Result<UndoAccounts, UseCaseError> {
        let targets = UndoTargets {
            input_purchase: Some(target),
            ..UndoTargets::default()
        };
        check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await
    }

    #[tokio::test]
    async fn a_purchase_with_a_receipt_the_stock_has_not_entered_waits() {
        let kit = Kit::new();
        let (purchase, receipts) = waiting(&kit, &["2026-03-05", "2026-03-06"]);
        let entered = |receipt_ids: &[Uuid]| UndoneInputPurchase {
            receipt_ids: receipt_ids.to_vec(),
            reason: Some(" Nota\ntrocada ".to_string()),
            ..whole(purchase.id())
        };

        let refused = undoing(&kit, entered(&receipts[..1])).await;
        let hold = undoing(&kit, entered(&receipts))
            .await
            .unwrap()
            .input_purchase
            .unwrap();

        let Err(UseCaseError::Conflict { code, message }) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(code, "input_purchase_awaiting_stock");
        assert!(message.contains("recebimento de 06/03/2026"), "{message}");
        assert_eq!((hold.version, hold.whole), (3, true));
        assert_eq!(hold.reason.as_deref(), Some("Nota\ntrocada"));
        assert_eq!(hold.action.action, "finance.input_purchase.undo");
        assert_eq!(hold.action.personal_fields, ["/reason"]);
        assert_eq!(
            hold.action.read_permission.as_deref(),
            Some("input_purchase:read")
        );
        assert_eq!(hold.action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn a_closed_month_of_the_purchase_or_of_a_receipt_refuses_the_whole_before_the_money() {
        for closed in ["2026-02-01", "2026-03-01"] {
            let kit = Kit::new();
            let (purchase, receipt_ids) = waiting(&kit, &["2026-03-05"]);
            let origin = TitleOrigin::InputPurchase(purchase.id());
            kit.pay(&title(&kit, TitleKind::Payable, origin), 1_000);
            kit.store.close_month(kit.company_id, date(closed));

            let refused = undoing(
                &kit,
                UndoneInputPurchase {
                    receipt_ids,
                    ..whole(purchase.id())
                },
            )
            .await;

            assert!(matches!(
                refused,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
        }
    }

    #[tokio::test]
    async fn one_receipt_goes_back_with_the_bill_paid_and_the_purchase_s_month_closed() {
        let kit = Kit::new();
        let (purchase, receipts) = waiting(&kit, &["2026-03-05", "2026-03-06"]);
        let origin = TitleOrigin::InputPurchase(purchase.id());
        kit.pay(&title(&kit, TitleKind::Payable, origin), 1_000);
        kit.store.close_month(kit.company_id, date("2026-02-01"));
        let one = |id: Uuid| UndoneInputPurchase {
            receipt_ids: vec![id],
            whole: false,
            ..whole(purchase.id())
        };

        let accounts = undoing(&kit, one(receipts[1])).await.unwrap();
        let unknown = undoing(&kit, one(Uuid::now_v7())).await;

        assert!(accounts.titles.is_empty());
        let hold = accounts.input_purchase.unwrap();
        assert_eq!(hold.receipt_ids, [receipts[1]]);
        assert_eq!(hold.action.action, "finance.input_receipt.undo");
        assert!(hold.action.personal_fields.is_empty());
        assert!(matches!(
            unknown,
            Err(UseCaseError::NotFound("input_receipt"))
        ));
    }

    #[tokio::test]
    async fn the_reason_of_an_undo_takes_ten_thousand_characters_and_may_be_missing() {
        let kit = Kit::new();
        let (purchase, _) = waiting(&kit, &[]);
        let with = |reason: String| UndoneInputPurchase {
            reason: Some(reason),
            ..whole(purchase.id())
        };

        for (reason, kept) in [("a".repeat(10_000), true), (" \n".to_string(), false)] {
            let accounts = undoing(&kit, with(reason)).await.unwrap();
            assert_eq!(accounts.input_purchase.unwrap().reason.is_some(), kept);
        }
        for reason in ["a".repeat(10_001), "a\u{0}".to_string()] {
            assert!(matches!(
                undoing(&kit, with(reason)).await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "reason",
                    ..
                }))
            ));
        }
    }

    fn refused_as(
        code: &str,
        result: Result<UndoAccounts, UseCaseError>,
    ) -> (String, Vec<PathMessage>) {
        match result {
            Err(UseCaseError::Detailed(refusal)) => {
                assert_eq!(refusal.code, code);
                (refusal.message.clone(), refusal.details.clone())
            }
            other => panic!("expected the refusal, got {other:?}"),
        }
    }

    fn refused(result: Result<UndoAccounts, UseCaseError>) -> (String, Vec<PathMessage>) {
        refused_as("title_has_settlements", result)
    }

    async fn refused_only_while_paid(kit: &Kit, title: &Title, targets: UndoTargets) {
        assert_eq!(
            check_undo(
                &kit.repositories,
                &*kit.fiscal_notes,
                &kit.owner(),
                &targets
            )
            .await
            .unwrap()
            .titles
            .get(&title.id()),
            Some(&title.version())
        );

        kit.pay(title, 1_000);

        assert_eq!(
            refused(
                check_undo(
                    &kit.repositories,
                    &*kit.fiscal_notes,
                    &kit.owner(),
                    &targets
                )
                .await
            ),
            (
                "Conta \"Conta da operação\": A conta já tem baixas. Estorne as baixas antes."
                    .to_string(),
                vec![
                    PathMessage::new("title_id", title.id().to_string()),
                    PathMessage::new("title_kind", title.kind().as_str()),
                ]
            )
        );
        assert_eq!(
            refused(
                check_undo(
                    &kit.repositories,
                    &*kit.fiscal_notes,
                    &kit.member(&["movement:create"]),
                    &targets
                )
                .await
            ),
            (
                "A conta já tem baixas. Estorne as baixas antes.".to_string(),
                Vec::new()
            )
        );
        let (_, details) = refused(
            check_undo(
                &kit.repositories,
                &*kit.fiscal_notes,
                &system(kit.company_id),
                &targets,
            )
            .await,
        );
        assert_eq!(
            details[0],
            PathMessage::new("title_id", title.id().to_string())
        );
        assert!(
            check_undo(
                &kit.repositories,
                &*kit.fiscal_notes,
                &owner(Uuid::now_v7()),
                &targets
            )
            .await
            .unwrap()
            .is_empty()
        );

        kit.store_title(title);

        check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn a_purchase_is_undone_only_without_a_live_payment() {
        let kit = Kit::new();
        let id = Uuid::now_v7();
        let payable = title(&kit, TitleKind::Payable, TitleOrigin::Purchase(id));

        refused_only_while_paid(
            &kit,
            &payable,
            UndoTargets {
                purchase_ids: vec![id],
                ..UndoTargets::default()
            },
        )
        .await;
    }

    #[tokio::test]
    async fn a_purchase_whose_funrural_is_in_a_closed_month_is_not_undone() {
        let kit = Kit::new();
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: kit.company_id,
            producer_id: kit.producer,
            product_id: kit.soybean.id,
            quantity: 600,
            purchased_on: date("2026-11-01"),
            purchased_at: None,
            harvest_id: None,
        })
        .unwrap();
        purchase.set_competence(
            Competence::restore(
                date("2026-10-01"),
                CompetenceSource::FiscalInvoice,
                None,
                Vec::new(),
            )
            .unwrap(),
        );
        kit.store
            .seed(|state| state.purchases.push(purchase.clone()));
        let targets = UndoTargets {
            purchase_ids: vec![purchase.id()],
            ..UndoTargets::default()
        };
        kit.store.close_month(kit.company_id, date("2026-10-01"));

        for actor in [kit.owner(), system(kit.company_id)] {
            assert!(matches!(
                check_undo(&kit.repositories, &*kit.fiscal_notes, &actor, &targets).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-10-01")
            ));
        }

        kit.store.seed(|state| state.month_closes.clear());
        kit.store.close_month(kit.company_id, date("2026-11-01"));
        check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn an_input_purchase_is_undone_only_without_a_live_payment() {
        let kit = Kit::new();
        let id = Uuid::now_v7();
        let payable = title(&kit, TitleKind::Payable, TitleOrigin::InputPurchase(id));

        refused_only_while_paid(
            &kit,
            &payable,
            UndoTargets {
                input_purchase: Some(whole(id)),
                ..UndoTargets::default()
            },
        )
        .await;
    }

    #[tokio::test]
    async fn an_input_purchase_is_undone_only_without_a_payment_of_its_carrier_freight() {
        let kit = Kit::new();
        let mut purchase = InputPurchase::new(InputPurchaseDraft {
            company_id: kit.company_id,
            supplier_id: kit.supplier,
            invoice_number: None,
            purchased_on: date("2026-03-10"),
            category_id: kit.expense().id(),
            items: vec![InputPurchaseItem::new(kit.diesel.id, 1, 600_000).unwrap()],
        })
        .unwrap();
        let freight_id = Uuid::now_v7();
        purchase.add_freight(60_000).unwrap();
        purchase.link_freight(freight_id);
        kit.store
            .seed(|state| state.input_purchases.push(purchase.clone()));
        let payable = title(&kit, TitleKind::Payable, TitleOrigin::Freight(freight_id));

        refused_only_while_paid(
            &kit,
            &payable,
            UndoTargets {
                input_purchase: Some(whole(purchase.id())),
                ..UndoTargets::default()
            },
        )
        .await;
    }

    #[tokio::test]
    async fn a_withdrawal_and_a_sale_are_undone_only_without_a_live_receipt() {
        let kit = Kit::new();
        let withdrawal = kit.withdrawal(100, "2026-03-10T15:00:00Z");
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        for (origin, movement_id) in [
            (
                TitleOrigin::Withdrawal(withdrawal.id()),
                withdrawal.movement_id(),
            ),
            (TitleOrigin::Sale(sale.id()), sale.movement_id()),
        ] {
            let receivable = title(&kit, TitleKind::Receivable, origin);

            refused_only_while_paid(
                &kit,
                &receivable,
                UndoTargets {
                    movement_ids: vec![Uuid::now_v7(), movement_id],
                    ..UndoTargets::default()
                },
            )
            .await;
        }
    }

    #[tokio::test]
    async fn a_sale_with_an_nfe_and_money_is_not_undone_and_the_refusal_names_both() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let receivable = title(&kit, TitleKind::Receivable, TitleOrigin::Sale(sale.id()));
        let targets = UndoTargets {
            movement_ids: vec![sale.movement_id()],
            ..UndoTargets::default()
        };
        kit.fiscal_notes.issue_for_sale(Uuid::now_v7(), sale.id());
        assert_eq!(
            check_undo(
                &kit.repositories,
                &*kit.fiscal_notes,
                &kit.owner(),
                &targets
            )
            .await
            .unwrap(),
            UndoAccounts::from([
                (receivable.id(), receivable.version()),
                (sale.id(), sale.version()),
            ])
        );

        let note = kit.fiscal_notes.issue_for_sale(kit.company_id, sale.id());
        kit.pay(&receivable, 1_000);

        let named = vec![
            PathMessage::new("invoice_id", note.invoice_id.to_string()),
            PathMessage::new("invoice_number", "1204"),
        ];
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            ["movement:create".to_string()].into(),
        );
        let account = vec![
            PathMessage::new("title_id", receivable.id().to_string()),
            PathMessage::new("title_kind", "receivable"),
        ];
        let text = "A nota fiscal 1204 desta venda está autorizada. Cancele a nota antes de desfazer a venda. A conta já tem baixas. Estorne as baixas antes.";
        let whole = "A nota fiscal 1204 desta venda está autorizada. Cancele a nota antes de desfazer a venda. Conta \"Conta da operação\": A conta já tem baixas. Estorne as baixas antes.";
        let unnamed = "A nota fiscal desta venda está autorizada. Peça a quem cuida das notas para cancelar a nota antes de desfazer a venda. A conta já tem baixas. Estorne as baixas antes.";
        for (actor, message, details) in [
            (
                kit.member(&["movement:create", "invoice:read"]),
                text,
                named.clone(),
            ),
            (kit.system(), whole, [named, account].concat()),
            (kit.member(&["movement:create"]), unnamed, Vec::new()),
            (key, unnamed, Vec::new()),
        ] {
            let result = check_undo(&kit.repositories, &*kit.fiscal_notes, &actor, &targets).await;
            assert_eq!(
                refused_as("sale_invoiced", result),
                (message.to_string(), details)
            );
        }
    }

    #[tokio::test]
    async fn a_sale_whose_nfe_is_still_being_answered_is_not_undone() {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        kit.fiscal_notes.send_for_sale(kit.company_id, sale.id());
        let targets = UndoTargets {
            movement_ids: vec![sale.movement_id()],
            ..UndoTargets::default()
        };

        let result = check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await;

        assert_eq!(
            refused_as("sale_invoiced", result).0,
            "A nota fiscal 1203 desta venda está em processamento na SEFAZ. Espere a resposta antes de desfazer a venda."
        );
    }
}
