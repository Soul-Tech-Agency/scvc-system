//! #155 part 8 against Postgres: what an undone purchase or a tax change takes from a guide, as the
//! release that turns `GUIDE_REVERSAL_ACTIVE` on writes it.
use super::*;
use crate::application::usecases::purchase::update::{
    UpdatePurchaseRequest, UpdatePurchaseUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};

impl Case {
    async fn leave(&self, purchase: &Purchase) -> Result<(), shared_kernel::UseCaseError> {
        RejectPurchaseUseCase::new(self.docs.repositories.clone())
            .reversing_guides()
            .handle(
                &Actor::system(None, self.docs.company_id()),
                RejectPurchaseRequest {
                    purchase_id: purchase.id(),
                    code: "insufficient_stock".to_string(),
                    inbox: inbox("finance.PurchaseRejected"),
                },
            )
            .await
            .map(|_| ())
    }

    async fn set_taxes(
        &self,
        purchase: &Purchase,
        taxes: Vec<Uuid>,
    ) -> Result<(), shared_kernel::UseCaseError> {
        UpdatePurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .reversing_guides()
            .handle(
                &self.docs.owner(),
                UpdatePurchaseRequest {
                    id: purchase.id(),
                    withholding_tax_ids: Some(taxes),
                    withholding_reason: Some("Produtor isento por liminar".to_string()),
                    ..UpdatePurchaseRequest::default()
                },
            )
            .await
            .map(|_| ())
    }

    async fn tax_status(&self, purchase: &Purchase) -> WithholdingStatus {
        self.stored(purchase).await.withholdings()[0].status()
    }
}

#[sqlx::test(migrations = false)]
async fn a_decrease_of_an_unpaid_guide_is_a_reversal_that_keeps_the_original_amount(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap();

    case.leave(&left).await.unwrap();

    assert_eq!(
        case.figures().await,
        [(guide.id(), 1, [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open")]
    );
    let kept = case.month("2026-09-01").await.unwrap();
    assert_eq!(kept.installments().len(), 1);
    assert_eq!(
        kept.installments()[0].due_on(),
        guide.installments()[0].due_on()
    );
    assert_eq!(case.tax_status(&left).await, WithholdingStatus::Canceled);
    let reversals: Vec<(Option<Uuid>, i64, String)> = sqlx::query_as(
        "SELECT purchase_id, amount, reason FROM finance.offsets WHERE purchase_id IS NOT NULL",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        reversals,
        [(
            Some(left.id()),
            FUNRURAL,
            "Retenção saiu do mês: compra desfeita".to_string()
        )]
    );
    let dated: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT count(*), count(DISTINCT (settled_on, created_by)) FROM finance.offsets",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(dated, [(2, 1)]);
    assert_eq!(case.audits("finance.title.reverse").await, 1);
    assert!(case.notices().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_guide_grows_after_a_reversal_and_the_reversal_counts_once(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let changed = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap().id();

    case.set_taxes(&changed, vec![]).await.unwrap();
    case.purchase("2026-09-07").await;
    assert_eq!(
        case.figures().await,
        [(guide, 1, [3 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open")]
    );

    case.set_taxes(&changed, vec![case.funrural.id()])
        .await
        .unwrap();

    assert_eq!(
        case.figures().await,
        [(guide, 1, [4 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open")]
    );
}

#[sqlx::test(migrations = false)]
async fn a_purchase_after_a_reversed_guide_opens_the_next_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let only = case.purchase("2026-09-05").await;
    let first = case.month("2026-09-01").await.unwrap().id();

    case.leave(&only).await.unwrap();
    let pointer: Option<Uuid> =
        sqlx::query_scalar("SELECT t.reversed_by_offset_id FROM finance.titles t WHERE t.id = $1")
            .bind(first)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(pointer.is_some());
    let entered = case.purchase("2026-09-06").await;

    let guides = case
        .guides(case.docs.company_id(), GuideFilter::default())
        .await;
    assert_eq!(guides[1].description, "Funrural retido em 09/2026 (guia 2)");
    assert_eq!(
        guides.iter().map(figures).collect::<Vec<_>>(),
        [
            (first, 1, [FUNRURAL, FUNRURAL, FUNRURAL, 0], "reversed"),
            (guides[1].title_id, 2, [FUNRURAL, 0, 0, 0], "open")
        ]
    );
    assert_eq!(case.guide_kept(&entered).await, Some(guides[1].title_id));
}

#[sqlx::test(migrations = false)]
async fn a_guide_emptied_in_steps_owes_nothing_and_takes_the_next_amount(pool: PgPool) {
    let case = Case::new(&pool).await;
    let both = [
        case.purchase("2026-09-05").await,
        case.purchase("2026-09-06").await,
    ];
    let guide = case.month("2026-09-01").await.unwrap().id();

    for purchase in &both {
        case.leave(purchase).await.unwrap();
    }

    let emptied = [2 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0];
    assert_eq!(case.figures().await, [(guide, 1, emptied, "reversed")]);

    case.purchase("2026-09-07").await;

    let grown = [3 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0];
    assert_eq!(case.figures().await, [(guide, 1, grown, "open")]);
}

#[sqlx::test(migrations = false)]
async fn a_guide_with_one_cent_paid_is_never_written_by_a_decrease(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let undone = case.purchase("2026-09-06").await;
    let changed = case.purchase("2026-09-07").await;
    case.settle_month("2026-09-01", 1).await;
    let guide = case.month("2026-09-01").await;

    case.leave(&undone).await.unwrap();
    case.set_taxes(&changed, vec![]).await.unwrap();

    assert_eq!(case.month("2026-09-01").await, guide);
    for purchase in [&undone, &changed] {
        assert_eq!(case.tax_status(purchase).await, WithholdingStatus::Reverted);
    }
    assert_eq!(
        case.figures().await[0].2,
        [3 * FUNRURAL, 1, 0, 2 * FUNRURAL]
    );
}

#[sqlx::test(migrations = false)]
async fn a_decrease_larger_than_the_open_part_never_touches_the_guide(pool: PgPool) {
    let case = Case::new(&pool).await;
    let undone = case.purchase("2026-09-05").await;
    let changed = case.purchase("2026-09-06").await;
    case.settle_month("2026-09-01", FUNRURAL + 1).await;
    let guide = case.month("2026-09-01").await;

    assert!(matches!(
        case.set_taxes(&changed, vec![]).await,
        Err(shared_kernel::UseCaseError::Domain(
            shared_kernel::DomainError::Rule {
                code: "withholding_month_settled",
                ..
            }
        ))
    ));
    case.leave(&undone).await.unwrap();

    assert_eq!(case.month("2026-09-01").await, guide);
    assert_eq!(case.tax_status(&undone).await, WithholdingStatus::Reverted);
    assert_eq!(case.tax_status(&changed).await, WithholdingStatus::Withheld);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_reverses_no_guide(pool: PgPool) {
    let case = Case::new(&pool).await;
    let purchase = case.purchase("2026-09-05").await;
    let guide = case.month("2026-09-01").await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, '2026-09-01', $1, now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(case.docs.company_id())
    .execute(&pool)
    .await
    .unwrap();

    assert!(matches!(
        case.set_taxes(&purchase, vec![]).await,
        Err(shared_kernel::UseCaseError::PeriodClosed { .. })
    ));
    case.leave(&purchase).await.unwrap();

    assert_eq!(case.month("2026-09-01").await, guide);
    assert_eq!(
        case.tax_status(&purchase).await,
        WithholdingStatus::Withheld
    );
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_a_decrease_at_the_same_moment_never_both_win(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap();
    let owner = case.docs.owner();
    let register =
        RegisterSettlementUseCase::new(case.docs.repositories.clone(), case.docs.kit.ports.clone());
    let payment = register.handle(
        &owner,
        RegisterSettlementRequest {
            card_id: None,
            installments: None,
            retry: None,
            title_id: guide.id(),
            version: Some(guide.version()),
            installment_number: 1,
            account_id: case.docs.account.id(),
            amount: 2 * FUNRURAL,
            interest: 0,
            discount: 0,
            settled_on: date("2026-10-12"),
        },
    );

    let (paid, undone) = tokio::join!(payment, case.leave(&left));

    if undone.is_err() {
        case.leave(&left).await.unwrap();
    }
    let (figures, status) = if paid.is_ok() {
        (
            [2 * FUNRURAL, 2 * FUNRURAL, 0, FUNRURAL],
            WithholdingStatus::Reverted,
        )
    } else {
        (
            [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0],
            WithholdingStatus::Canceled,
        )
    };
    assert_eq!(case.figures().await[0].2, figures);
    assert_eq!(case.tax_status(&left).await, status);
}
