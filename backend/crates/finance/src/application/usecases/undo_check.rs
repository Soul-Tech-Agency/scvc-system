//! An operation that still has money isn't undone (user, 2026-12-29). The grain moves in
//! `inventory`, which asks here first; it is refused exactly when `movement::apply` would keep the
//! account and mark the operation `Reverted`.
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::barter;
use super::commercial::{fixation_titles, release_fixation_items, sale_title_origins, title_of};
use super::not_charged::origin_guard::settled_refusal;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::Repositories;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// What the stock is about to undo: the purchases by their own ids, the sales and the withdrawals
/// by the movements that created them.
#[derive(Debug, Default)]
pub struct UndoTargets {
    pub purchase_ids: Vec<Uuid>,
    pub input_purchase_ids: Vec<Uuid>,
    pub movement_ids: Vec<Uuid>,
}

/// 422 `title_has_settlements`, with the account's name for who may read it.
pub async fn check_undo(
    repositories: &Repositories,
    actor: &Actor,
    targets: &UndoTargets,
) -> Result<(), UseCaseError> {
    let company_id = actor.company_id();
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
    if !origins.is_empty() {
        let titles = repositories.titles.by_origins(company_id, &origins).await?;
        if let Some(title) = titles.iter().find(|title| title.has_settlements()) {
            return Err(refusal(repositories, actor, title).await);
        }
    }
    for movement_id in &targets.movement_ids {
        if let Some(title) = held_by_movement(repositories, actor, *movement_id).await? {
            return Err(refusal(repositories, actor, &title).await);
        }
    }
    Ok(())
}

async fn held_by_movement(
    repositories: &Repositories,
    actor: &Actor,
    movement_id: Uuid,
) -> Result<Option<Title>, UseCaseError> {
    let company_id = actor.company_id();
    if let Some(sale) = repositories
        .sales
        .by_movement(company_id, movement_id)
        .await?
    {
        return match sale.is_undone() {
            true => Ok(None),
            false => held_by_sale(repositories, actor, &sale).await,
        };
    }
    let withdrawal = repositories
        .withdrawals
        .by_movement(company_id, movement_id)
        .await?
        .filter(|withdrawal| !withdrawal.is_undone());
    let Some(withdrawal) = withdrawal else {
        return Ok(None);
    };
    Ok(title_of(
        repositories,
        company_id,
        TitleOrigin::Withdrawal(withdrawal.id()),
    )
    .await?
    .filter(|title| title.has_settlements()))
}

/// The barter goes back with the sale, so it is undone on a copy before looking for money.
async fn held_by_sale(
    repositories: &Repositories,
    actor: &Actor,
    sale: &Sale,
) -> Result<Option<Title>, UseCaseError> {
    let company_id = actor.company_id();
    if sale.is_priced_by_fixations() {
        let titles = fixation_titles(repositories, company_id, sale).await?;
        return Ok(match release_fixation_items(sale, &titles) {
            Ok(_) => None,
            Err(blocking) => titles
                .into_values()
                .map(|(title, _)| title)
                .find(|title| title.id() == blocking),
        });
    }
    let mut titles = repositories
        .titles
        .by_origins(company_id, &sale_title_origins(sale))
        .await?;
    if let Some(title) = titles.first_mut() {
        barter::undo_offsets(repositories, actor, sale, title, &mut Changes::default()).await?;
    }
    Ok(titles.into_iter().find(|title| title.has_settlements()))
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
        UseCaseError::Domain(DomainError::Rule { code, message }) if actor.has("title:read") => {
            UseCaseError::Domain(DomainError::Rule {
                code,
                message: format!("Conta \"{}\": {message}", title.description()),
            })
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, owner};
    use crate::enterprise::entities::input_purchase::{InputPurchaseDraft, InputPurchaseItem};
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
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

    fn message(result: Result<(), UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
                assert_eq!(code, "title_has_settlements");
                message
            }
            other => panic!("expected the refusal, got {other:?}"),
        }
    }

    async fn refused_only_while_paid(kit: &Kit, title: &Title, targets: UndoTargets) {
        check_undo(&kit.repositories, &kit.owner(), &targets)
            .await
            .unwrap();

        kit.pay(title, 1_000);

        assert_eq!(
            message(check_undo(&kit.repositories, &kit.owner(), &targets).await),
            "Conta \"Conta da operação\": A conta já tem baixas. Estorne as baixas antes."
        );
        assert_eq!(
            message(
                check_undo(
                    &kit.repositories,
                    &kit.member(&["movement:create"]),
                    &targets
                )
                .await
            ),
            "A conta já tem baixas. Estorne as baixas antes."
        );
        check_undo(&kit.repositories, &owner(Uuid::now_v7()), &targets)
            .await
            .unwrap();

        kit.store_title(title);

        check_undo(&kit.repositories, &kit.owner(), &targets)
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
}
