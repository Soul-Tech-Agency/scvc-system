use chrono::{DateTime, Duration, NaiveDate, Utc};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::{Generated, generated_title};
use crate::application::repositories::{BoardPriceRepository, TitleChange};
use crate::enterprise::entities::{BoardPrice, Purchase, Sale, Title, Withdrawal};
use crate::enterprise::value_objects::rules::{board_price_missing, board_price_not_in_effect};
use crate::enterprise::value_objects::{TitleKind, TitleOrigin, brasilia};

pub(crate) fn purchase_title(
    purchase: &Purchase,
    product: &str,
    category_id: Uuid,
    installments: Option<Vec<(NaiveDate, i64)>>,
    now: DateTime<Utc>,
) -> Result<Option<Title>, DomainError> {
    let Some(value) = purchase.value().filter(|v| *v > 0) else {
        return Ok(None);
    };
    generated_title(
        Generated {
            company_id: purchase.company_id(),
            kind: TitleKind::Payable,
            partner_id: purchase.producer_id(),
            description: format!(
                "Compra de {product} em {}",
                brasilia::format(purchase.purchased_on())
            ),
            category_id,
            origin: TitleOrigin::Purchase(purchase.id()),
            installments: installments.unwrap_or_else(|| vec![(purchase.purchased_on(), value)]),
        },
        now,
    )
    .map(Some)
}

pub(crate) fn sale_title(
    sale: &Sale,
    product: &str,
    category_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<Title>, DomainError> {
    let (Some(buyer_id), Some(value)) = (sale.buyer_id(), sale.value().filter(|v| *v > 0)) else {
        return Ok(None);
    };
    if sale.status() != crate::enterprise::value_objects::CommercialStatus::Priced {
        return Ok(None);
    }
    generated_title(
        Generated {
            company_id: sale.company_id(),
            kind: TitleKind::Receivable,
            partner_id: buyer_id,
            description: format!("Venda de {product} em {}", brasilia::format(sale.sold_on())),
            category_id,
            origin: TitleOrigin::Sale(sale.id()),
            installments: vec![(sale.sold_on(), value)],
        },
        now,
    )
    .map(Some)
}

pub(crate) fn withdrawal_title_change(
    withdrawal: &Withdrawal,
    existing: Option<Title>,
    product: &str,
    category_id: Uuid,
    now: DateTime<Utc>,
) -> Result<Option<TitleChange>, DomainError> {
    let value = withdrawal.value().unwrap_or(0);
    let plan = vec![(withdrawal.withdrawn_on(), value)];
    match (existing, value) {
        (Some(mut title), 0) => {
            title.discard(now)?;
            Ok(Some(TitleChange::Remove(title)))
        }
        (Some(mut title), _) => {
            title.revalue(plan)?;
            Ok(Some(TitleChange::Update(title)))
        }
        (None, 0) => Ok(None),
        (None, _) => generated_title(
            Generated {
                company_id: withdrawal.company_id(),
                kind: TitleKind::Receivable,
                partner_id: withdrawal.producer_id(),
                description: format!(
                    "Taxa de secagem e limpeza de {product} em {}",
                    brasilia::format(withdrawal.withdrawn_on())
                ),
                category_id,
                origin: TitleOrigin::Withdrawal(withdrawal.id()),
                installments: plan,
            },
            now,
        )
        .map(|title| Some(TitleChange::Insert(title))),
    }
}

pub(crate) fn undo_title(
    existing: Option<Title>,
    now: DateTime<Utc>,
) -> (bool, Option<TitleChange>) {
    match existing {
        None => (false, None),
        Some(title) if title.has_settlements() => (true, Some(TitleChange::Update(title))),
        Some(mut title) => match title.discard(now) {
            Ok(()) => (false, Some(TitleChange::Remove(title))),
            Err(_) => (true, Some(TitleChange::Update(title))),
        },
    }
}

pub(crate) async fn board_price_on(
    board_prices: &dyn BoardPriceRepository,
    company_id: Uuid,
    product_id: Uuid,
    product: &str,
    date: NaiveDate,
    requested: Option<Uuid>,
) -> Result<BoardPrice, UseCaseError> {
    let day_start = brasilia::start_of(date);
    let day_end = brasilia::end_of(date);
    let now = Utc::now();
    let last_moment = (day_end - Duration::microseconds(1)).min(now);
    let Some(id) = requested else {
        return board_prices
            .in_effect(company_id, product_id, last_moment)
            .await?
            .ok_or_else(|| board_price_missing(product).into());
    };
    let named = board_prices
        .find(company_id, id)
        .await?
        .ok_or(UseCaseError::NotFound("board_price"))?;
    let at_start = board_prices
        .in_effect(company_id, product_id, day_start)
        .await?;
    let in_effect = named.product_id() == product_id
        && named.effective_at() < day_end
        && named.effective_at() <= now
        && at_start.is_none_or(|first| first.effective_at() <= named.effective_at());
    if !in_effect {
        return Err(board_price_not_in_effect().into());
    }
    Ok(named)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::at;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::title::tests::title;
    use crate::enterprise::entities::withdrawal::tests::withdrawal;

    fn entry(company_id: Uuid, product_id: Uuid, effective_at: &str, price: i64) -> BoardPrice {
        BoardPrice::restore(
            Uuid::now_v7(),
            company_id,
            product_id,
            at(effective_at),
            price,
            Utc::now(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn picks_the_entry_in_effect_at_the_end_of_the_day_or_a_named_one_of_that_day() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let before = entry(company_id, product_id, "2026-03-09T12:00:00-03:00", 11_800);
        let morning = entry(company_id, product_id, "2026-03-10T08:00:00-03:00", 12_000);
        let afternoon = entry(company_id, product_id, "2026-03-10T14:00:00-03:00", 12_150);
        let next_day = entry(company_id, product_id, "2026-03-11T08:00:00-03:00", 12_300);
        for e in [&before, &morning, &afternoon, &next_day] {
            fake.add_board_price(e.clone());
        }
        let pick = |requested| {
            board_price_on(
                fake.as_ref(),
                company_id,
                product_id,
                "Soja",
                date("2026-03-10"),
                requested,
            )
        };

        assert_eq!(pick(None).await.unwrap().id(), afternoon.id());
        assert_eq!(pick(Some(morning.id())).await.unwrap().id(), morning.id());
        assert_eq!(pick(Some(before.id())).await.unwrap().id(), before.id());
        assert!(matches!(
            pick(Some(next_day.id())).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_not_in_effect",
                ..
            }))
        ));
        assert!(matches!(
            pick(Some(Uuid::now_v7())).await,
            Err(UseCaseError::NotFound("board_price"))
        ));
        let missing = board_price_on(
            fake.as_ref(),
            company_id,
            product_id,
            "Soja",
            date("2026-03-01"),
            None,
        )
        .await;
        assert!(matches!(
            missing,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_missing",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_entry_from_the_next_midnight_is_not_in_effect_on_the_day_before() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let morning = entry(company_id, product_id, "2026-03-10T08:00:00-03:00", 12_000);
        let midnight = entry(company_id, product_id, "2026-03-11T00:00:00-03:00", 12_300);
        fake.add_board_price(morning.clone());
        fake.add_board_price(midnight.clone());
        let pick = |requested| {
            board_price_on(
                fake.as_ref(),
                company_id,
                product_id,
                "Soja",
                date("2026-03-10"),
                requested,
            )
        };

        assert_eq!(pick(None).await.unwrap().id(), morning.id());
        assert!(matches!(
            pick(Some(midnight.id())).await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_not_in_effect",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn an_entry_superseded_before_the_day_is_not_in_effect_that_day() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let old = entry(company_id, product_id, "2026-03-08T08:00:00-03:00", 11_000);
        fake.add_board_price(old.clone());
        fake.add_board_price(entry(
            company_id,
            product_id,
            "2026-03-09T08:00:00-03:00",
            11_500,
        ));

        let result = board_price_on(
            fake.as_ref(),
            company_id,
            product_id,
            "Soja",
            date("2026-03-10"),
            Some(old.id()),
        )
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "board_price_not_in_effect",
                ..
            }))
        ));
    }

    #[test]
    fn a_withdrawal_title_is_created_revalued_or_removed() {
        let company_id = Uuid::now_v7();
        let mut taken = withdrawal(company_id, 6_000_000);
        taken.charge_fee(100).unwrap();
        let created =
            withdrawal_title_change(&taken, None, "Milho", Uuid::now_v7(), Utc::now()).unwrap();
        let Some(TitleChange::Insert(created)) = created else {
            panic!("expected an insert")
        };
        assert_eq!(created.amount(), 10_000);
        assert!(
            created
                .description()
                .starts_with("Taxa de secagem e limpeza de Milho em ")
        );

        taken.charge_fee(200).unwrap();
        let updated = withdrawal_title_change(
            &taken,
            Some(created.clone()),
            "Milho",
            Uuid::now_v7(),
            Utc::now(),
        )
        .unwrap();
        assert!(matches!(updated, Some(TitleChange::Update(t)) if t.amount() == 20_000));

        taken.charge_fee(0).unwrap();
        let removed =
            withdrawal_title_change(&taken, Some(created), "Milho", Uuid::now_v7(), Utc::now())
                .unwrap();
        assert!(matches!(removed, Some(TitleChange::Remove(_))));
        assert_eq!(
            withdrawal_title_change(&taken, None, "Milho", Uuid::now_v7(), Utc::now()).unwrap(),
            None
        );
    }

    #[test]
    fn undoing_keeps_a_settled_title_and_removes_an_open_one() {
        let mut settled = title(
            Uuid::now_v7(),
            TitleKind::Receivable,
            TitleOrigin::Sale(Uuid::now_v7()),
            &[("2026-02-01", 100)],
        );
        let open = settled.clone();
        settled.settle(1, 1).unwrap();
        assert!(matches!(
            undo_title(Some(settled), Utc::now()),
            (true, Some(TitleChange::Update(_)))
        ));
        assert!(matches!(
            undo_title(Some(open), Utc::now()),
            (false, Some(TitleChange::Remove(_)))
        ));
        assert_eq!(undo_title(None, Utc::now()), (false, None));
    }

    #[test]
    fn an_operation_worth_zero_has_no_title() {
        let company_id = Uuid::now_v7();
        let mut bought = crate::enterprise::entities::purchase::tests::purchase(company_id, 4);
        bought
            .set_spot_price(Some(
                crate::enterprise::entities::SpotPrice::new(Uuid::now_v7(), 5_900, 0).unwrap(),
            ))
            .unwrap();
        assert_eq!(bought.value(), Some(0));
        assert_eq!(
            purchase_title(&bought, "Milho", Uuid::now_v7(), None, Utc::now()).unwrap(),
            None
        );
    }
}
