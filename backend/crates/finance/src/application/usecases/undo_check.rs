//! An operation that still has money isn't undone (user, 2026-12-29), nor is a sale with an NF-e
//! (`sale::invoiced`). The grain moves in `inventory`, which asks here first; for its money it is
//! refused exactly when `movement::apply` would keep the account and mark the operation `Reverted`.
use std::collections::BTreeMap;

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
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::period_touch::ClosedPeriod;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// What the stock is about to undo: the purchases by their own ids, the sales and the withdrawals
/// by the movements that created them.
#[derive(Debug, Default)]
pub struct UndoTargets {
    pub purchase_ids: Vec<Uuid>,
    pub input_purchase_ids: Vec<Uuid>,
    pub movement_ids: Vec<Uuid>,
}

/// The accounts of the operations, and the sales themselves, by id, as the check read them. A change
/// since then is money that may have entered or a note that was sent, so the stock's transaction
/// holds them at these versions before it commits.
pub type UndoAccounts = BTreeMap<Uuid, i64>;

/// 422 `title_has_settlements`, with the account's name, id and kind for who may read it, and for
/// the system, which reverses a ticket's stock and answers with the id only. Before it, 422
/// `period_closed` when the Funrural of a purchase is in a closed month: its competence, which may
/// not be the month of the movement (Q-11); or when a broker's bill the undo would lower is due in
/// one, or when a contract's advance was deducted from the bill in one: what was only deducted goes
/// back with the load, and is no money. Then 422 `sale_invoiced` while a sale has a live NF-e, which
/// names the account with money too.
pub async fn check_undo(
    repositories: &Repositories,
    notes: &dyn FiscalNoteDirectory,
    actor: &Actor,
    targets: &UndoTargets,
) -> Result<UndoAccounts, UseCaseError> {
    let company_id = actor.company_id();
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
        .chain(
            targets
                .input_purchase_ids
                .iter()
                .copied()
                .map(TitleOrigin::InputPurchase),
        )
        .collect();
    if !targets.input_purchase_ids.is_empty() {
        origins.extend(
            repositories
                .input_purchases
                .find_many(company_id, &targets.input_purchase_ids)
                .await?
                .iter()
                .filter_map(InputPurchase::freight_id)
                .map(TitleOrigin::Freight),
        );
    }
    let mut accounts = UndoAccounts::new();
    if !origins.is_empty() {
        let mut titles = repositories.titles.by_origins(company_id, &origins).await?;
        accounts.extend(versions(&titles));
        give_back(repositories, actor, &mut titles).await?;
        if let Some(title) = titles.iter().find(|title| title.has_settlements()) {
            return Err(refusal(repositories, actor, title).await);
        }
    }
    for movement_id in &targets.movement_ids {
        match of_movement(repositories, notes, actor, *movement_id).await? {
            Ok(free) => accounts.extend(free),
            Err(title) => return Err(refusal(repositories, actor, &title).await),
        }
    }
    Ok(accounts)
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

fn versions<'a>(titles: impl IntoIterator<Item = &'a Title>) -> UndoAccounts {
    titles
        .into_iter()
        .map(|title| (title.id(), title.version()))
        .collect()
}

/// The accounts free to go, with their sale, or the one that still has money.
type Accounts = Result<UndoAccounts, Box<Title>>;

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
            true => Ok(Ok(UndoAccounts::new())),
            false => of_sale(repositories, notes, actor, &sale).await,
        };
    }
    let withdrawal = repositories
        .withdrawals
        .by_movement(company_id, movement_id)
        .await?
        .filter(|withdrawal| !withdrawal.is_undone());
    let Some(withdrawal) = withdrawal else {
        return Ok(Ok(UndoAccounts::new()));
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
            let message = format!("Conta \"{}\": {message}", title.description());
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
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, owner, system};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::competence::{Competence, CompetenceSource};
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
                input_purchase_ids: vec![id],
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
                input_purchase_ids: vec![purchase.id()],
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
