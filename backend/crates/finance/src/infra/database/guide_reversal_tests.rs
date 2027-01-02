//! #155 parts 8 and 9 against Postgres: what an undone purchase, a tax change or a move between
//! months takes from a guide, as the release that turns `GUIDE_REVERSAL_ACTIVE` on writes it.
use super::*;
use crate::application::repositories::traits::competence_mover::{RefreshRequest, Refreshed};
use crate::application::usecases::purchase::update::{
    UpdatePurchaseRequest, UpdatePurchaseUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::title::InstallmentInput;
use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};

const BEFORE_WIDER: &str = "20270320100000";
const WIDER_DOWN: &str =
    include_str!("../../../migrations/20270321100000_widen_guide_reversals.down.sql");

impl Case {
    /// The reversal that closed the guide.
    async fn pointer(&self, guide: Uuid) -> Option<Uuid> {
        sqlx::query_scalar("SELECT t.reversed_by_offset_id FROM finance.titles t WHERE t.id = $1")
            .bind(guide)
            .fetch_one(self.pool())
            .await
            .unwrap()
    }

    /// Why the database refuses `statement`, at once or when it is committed.
    async fn refused(&self, statement: &str) -> String {
        let mut tx = self.pool().begin().await.unwrap();
        let run = sqlx::raw_sql(sqlx::AssertSqlSafe(statement.to_string()))
            .execute(&mut *tx)
            .await;
        match run {
            Ok(_) => tx.commit().await.unwrap_err().to_string(),
            Err(error) => error.to_string(),
        }
    }

    /// Links a note of another month, and moves the purchase as a document or a note does.
    async fn move_by_note(&self, purchase: &Purchase, issued_on: &str) {
        self.note(purchase, Some(issued_on), 1, true).await;
        let refreshed = self
            .mover()
            .reversing_guides()
            .refresh(&RefreshRequest {
                actor: Actor::system(None, self.docs.company_id()),
                purchase_ids: vec![purchase.id()],
                replay: false,
                requested_by: None,
                category_id: self.category().await,
                today: today(),
            })
            .await
            .unwrap();
        assert_eq!(refreshed, Refreshed::Done);
    }

    async fn set_parcelas(
        &self,
        title: &Title,
        parcelas: &[(&str, i64)],
    ) -> Result<(), shared_kernel::UseCaseError> {
        self.change_guide(title, None, Some(parcelas)).await
    }

    async fn change_guide(
        &self,
        title: &Title,
        category_id: Option<Uuid>,
        parcelas: Option<&[(&str, i64)]>,
    ) -> Result<(), shared_kernel::UseCaseError> {
        UpdateTitleUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .handle(
                &self.docs.owner(),
                UpdateTitleRequest {
                    id: title.id(),
                    version: None,
                    description: None,
                    category_id,
                    installments: parcelas.map(|parcelas| {
                        parcelas
                            .iter()
                            .map(|(due_on, amount)| InstallmentInput {
                                due_on: date(due_on),
                                amount: *amount,
                            })
                            .collect()
                    }),
                    planting_id: None,
                    machine_id: None,
                    partner_id: None,
                },
            )
            .await
            .map(|_| ())
    }

    async fn change_due_day(&self) -> (usize, usize) {
        let changed = UpdateWithholdingTaxUseCase::new(
            self.docs.repositories.clone(),
            self.docs.kit.ports.clone(),
        )
        .handle(
            &self.docs.owner(),
            UpdateWithholdingTaxRequest {
                id: self.funrural.id(),
                due_day: Some(15),
                ..UpdateWithholdingTaxRequest::default()
            },
        )
        .await
        .unwrap();
        (changed.months_recalculated, changed.months_kept)
    }

    async fn close(&self, month: &str) {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES ($1, $2, $3, $1, now(), 'manual')",
        )
        .bind(Uuid::now_v7())
        .bind(self.docs.company_id())
        .bind(date(month))
        .execute(self.pool())
        .await
        .unwrap();
    }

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
        let update =
            UpdatePurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone());
        self.set_taxes_by(update.reversing_guides(), purchase, taxes)
            .await
    }

    async fn set_taxes_by(
        &self,
        update: UpdatePurchaseUseCase,
        purchase: &Purchase,
        taxes: Vec<Uuid>,
    ) -> Result<(), shared_kernel::UseCaseError> {
        update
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
    assert!(case.pointer(first).await.is_some());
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
async fn a_guide_emptied_in_steps_becomes_reversed_and_is_kept(pool: PgPool) {
    let case = Case::new(&pool).await;
    let undone = case.purchase("2026-09-05").await;
    let changed = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap().id();

    case.set_taxes(&changed, vec![]).await.unwrap();
    assert_eq!(case.pointer(guide).await, None);
    case.leave(&undone).await.unwrap();

    let reversals: Vec<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT o.id, o.purchase_id, o.reason FROM finance.offsets o
         WHERE o.purchase_id IS NOT NULL ORDER BY o.created_at, o.id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        reversals
            .iter()
            .map(|(_, purchase_id, reason)| (*purchase_id, reason.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                Some(changed.id()),
                "Retenção saiu do mês: imposto da compra alterado"
            ),
            (Some(undone.id()), "Retenção saiu do mês: compra desfeita")
        ]
    );
    assert_eq!(case.pointer(guide).await, Some(reversals[1].0));
    let emptied = [2 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0];
    assert_eq!(case.figures().await, [(guide, 1, emptied, "reversed")]);

    let entered = case.purchase("2026-09-07").await;

    let second = case.guide_kept(&entered).await.unwrap();
    assert_eq!(
        case.figures().await,
        [
            (guide, 1, emptied, "reversed"),
            (second, 2, [FUNRURAL, 0, 0, 0], "open")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_guide_several_moves_empty_in_one_save_gives_what_enters_to_the_next_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let leaving = [
        case.purchase("2026-09-05").await,
        case.purchase("2026-09-06").await,
    ];
    let entering = case.purchase("2026-10-06").await;
    for purchase in &leaving {
        case.note(purchase, Some("2026-10-02"), 1, true).await;
    }
    case.note(&entering, Some("2026-09-20"), 1, true).await;
    let mover = case.mover().reversing_guides();
    let Recomputed::Planned(dry) = mover.dry_run(&case.plan_request(false)).await.unwrap() else {
        panic!("expected a plan");
    };

    let applied = mover
        .apply(&ApplyRequest {
            plan: case.plan_request(false),
            plan_digest: dry.digest,
            run_id: Uuid::now_v7(),
            actor: case.docs.owner(),
            category_id: case.category().await,
            note: None,
        })
        .await
        .unwrap();

    assert!(matches!(applied, Recomputed::Planned(_)));
    let guides: Vec<_> = case
        .figures()
        .await
        .into_iter()
        .map(|(_, number, figures, status)| (number, figures, status))
        .collect();
    assert_eq!(
        guides,
        [
            (1, [2 * FUNRURAL, 2 * FUNRURAL, 2 * FUNRURAL, 0], "reversed"),
            (2, [FUNRURAL, 0, 0, 0], "open"),
            (1, [FUNRURAL, FUNRURAL, FUNRURAL, 0], "reversed"),
            (2, [2 * FUNRURAL, 0, 0, 0], "open")
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn only_live_reversals_that_add_up_to_the_guide_close_it(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap().id();
    case.leave(&left).await.unwrap();
    let point = format!(
        "UPDATE finance.titles SET reversed_by_offset_id =
           (SELECT offset_id FROM finance.settlements WHERE title_id = '{guide}'
              AND offset_id IS NOT NULL LIMIT 1)
         WHERE id = '{guide}'"
    );

    let owing = case.refused(&point).await;
    case.settle_month("2026-09-01", FUNRURAL).await;
    let paid = case.refused(&point).await;

    for error in [owing, paid] {
        assert!(error.contains("is not fully reversed"), "{error}");
    }

    let both = [
        case.purchase("2026-10-05").await,
        case.purchase("2026-10-06").await,
    ];
    let emptied = case.month("2026-10-01").await.unwrap().id();
    for purchase in &both {
        case.leave(purchase).await.unwrap();
    }
    for change in ["amount = amount + 1", "settled = settled - 1"] {
        let error = case
            .refused(&format!(
                "UPDATE finance.installments SET {change} WHERE title_id = '{emptied}'"
            ))
            .await;
        assert!(
            error.contains("must stay fully settled"),
            "{change}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_wider_guard_changes_no_row_and_its_down_refuses_what_it_let_in(pool: PgPool) {
    let case = Case::new(&pool).await;
    let whole = case.purchase("2026-08-05").await;
    case.leave(&whole).await.unwrap();
    let first = case.purchase("2026-09-05").await;
    let last = case.purchase("2026-09-06").await;
    case.leave(&first).await.unwrap();
    case.purchase("2026-10-05").await;
    case.settle_month("2026-10-01", 1_000).await;
    let (rows, figures) = (rows_kept(&pool).await, case.figures().await);

    revert_after(&pool, BEFORE_WIDER).await;
    assert_eq!(rows_kept(&pool).await, rows);
    assert!(case.leave(&last).await.is_err());
    assert_eq!(rows_kept(&pool).await, rows);
    reapply_after(&pool, BEFORE_WIDER).await;

    assert_eq!(rows_kept(&pool).await, rows);
    assert_eq!(case.figures().await, figures);
    case.leave(&last).await.unwrap();
    let error = case.refused(WIDER_DOWN).await;
    assert!(error.contains("reversed by several reversals"), "{error}");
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
    case.close("2026-09-01").await;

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

#[sqlx::test(migrations = false)]
async fn a_note_of_another_month_moves_by_a_reversal_of_today_with_its_own_reason(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let moved = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap().id();

    case.move_by_note(&moved, "2026-10-02").await;

    let october = case.month("2026-10-01").await.unwrap().id();
    assert_eq!(
        case.figures().await,
        [
            (guide, 1, [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open"),
            (october, 1, [FUNRURAL, 0, 0, 0], "open")
        ]
    );
    let reversals: Vec<(String, NaiveDate, Option<Uuid>, Option<Uuid>)> =
        sqlx::query_as("SELECT reason, settled_on, created_by, purchase_id FROM finance.offsets")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        reversals,
        [(
            "Retenção saiu do mês: compra mudou de competência".to_string(),
            today(),
            None,
            Some(moved.id())
        )]
    );
    assert_eq!(case.audits("finance.title.reverse").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_guide_a_move_empties_gives_what_enters_in_the_same_save_to_the_next_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let september = case.purchase("2026-09-05").await;
    let october = case.purchase("2026-10-06").await;
    case.note(&september, Some("2026-10-02"), 1, true).await;
    case.note(&october, Some("2026-09-20"), 1, true).await;
    let mover = case.mover().reversing_guides();
    let Recomputed::Planned(dry) = mover.dry_run(&case.plan_request(false)).await.unwrap() else {
        panic!("expected a plan");
    };

    let applied = mover
        .apply(&ApplyRequest {
            plan: case.plan_request(false),
            plan_digest: dry.digest,
            run_id: Uuid::now_v7(),
            actor: case.docs.owner(),
            category_id: case.category().await,
            note: None,
        })
        .await
        .unwrap();

    assert!(matches!(applied, Recomputed::Planned(_)));
    let guides: Vec<_> = case
        .figures()
        .await
        .into_iter()
        .map(|(_, number, figures, status)| (number, figures, status))
        .collect();
    let emptied = (1, [FUNRURAL, FUNRURAL, FUNRURAL, 0], "reversed");
    let opened = (2, [FUNRURAL, 0, 0, 0], "open");
    assert_eq!(guides, [emptied, opened, emptied, opened]);
}

#[sqlx::test(migrations = false)]
async fn a_decrease_takes_the_open_parcels_from_the_last_to_the_first(pool: PgPool) {
    let case = Case::new(&pool).await;
    let undone = case.purchase("2026-09-05").await;
    let moved = case.purchase("2026-09-06").await;
    case.purchase("2026-09-07").await;
    let guide = case.month("2026-09-01").await.unwrap();
    let first = 3 * FUNRURAL - 10_000;
    case.set_parcelas(&guide, &[("2026-10-10", first), ("2026-10-20", 10_000)])
        .await
        .unwrap();

    case.leave(&undone).await.unwrap();
    case.move_by_note(&moved, "2026-10-02").await;

    let guide = case.month("2026-09-01").await.unwrap();
    let parcelas: Vec<(i64, i64)> = guide
        .installments()
        .iter()
        .map(|installment| (installment.amount(), installment.settled()))
        .collect();
    assert_eq!(parcelas, [(first, 2 * FUNRURAL - 10_000), (10_000, 10_000)]);
    assert_eq!(case.tax_status(&undone).await, WithholdingStatus::Canceled);
    assert_eq!(case.stored(&moved).await.competence().pending(), None);
}

#[sqlx::test(migrations = false)]
async fn a_system_reversal_is_not_a_payment_of_the_guide(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    case.leave(&left).await.unwrap();
    let guide = case.month("2026-09-01").await.unwrap();

    case.set_parcelas(&guide, &[("2026-10-19", 2 * FUNRURAL)])
        .await
        .unwrap();
    let dated = case.month("2026-09-01").await.unwrap();
    assert_eq!(dated.installments()[0].due_on(), date("2026-10-19"));
    assert!(matches!(
        case.set_parcelas(
            &guide,
            &[("2026-10-19", FUNRURAL), ("2026-10-20", FUNRURAL)]
        )
        .await,
        Err(shared_kernel::UseCaseError::Domain(
            shared_kernel::DomainError::Rule {
                code: "title_has_settlements",
                ..
            }
        ))
    ));

    assert_eq!(case.change_due_day().await, (1, 0));
    let recalculated = case.month("2026-09-01").await.unwrap();
    assert_eq!(recalculated.installments()[0].due_on(), date("2026-10-15"));

    case.settle_month("2026-09-01", FUNRURAL).await;
    assert_eq!(
        case.figures().await,
        [(
            guide.id(),
            1,
            [2 * FUNRURAL, 2 * FUNRURAL, FUNRURAL, 0],
            "settled"
        )]
    );
    assert!(
        case.set_parcelas(&guide, &[("2026-10-21", 2 * FUNRURAL)])
            .await
            .is_err()
    );
}

#[sqlx::test(migrations = false)]
async fn undoing_the_payment_of_a_guide_writes_nothing_else_on_it(pool: PgPool) {
    let case = Case::new(&pool).await;
    let later = case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap();
    let payment = case.docs.settle(&guide, 2 * FUNRURAL, 0, 0).await;
    case.leave(&left).await.unwrap();

    case.docs.reverse(&payment).await;

    let owed = [2 * FUNRURAL, 0, 0, FUNRURAL];
    assert_eq!(case.figures().await, [(guide.id(), 1, owed, "open")]);

    case.leave(&later).await.unwrap();

    let reduced = [2 * FUNRURAL, FUNRURAL, FUNRURAL, FUNRURAL];
    assert_eq!(case.figures().await, [(guide.id(), 1, reduced, "open")]);
}

#[sqlx::test(migrations = false)]
async fn a_guide_changes_by_its_competence_month_not_by_its_due_month(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    let guide = case.month("2026-09-01").await.unwrap();
    case.close("2026-10-01").await;

    case.leave(&left).await.unwrap();

    assert_eq!(
        case.figures().await,
        [(guide.id(), 1, [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open")]
    );
    assert!(matches!(
        case.set_parcelas(&guide, &[("2026-10-21", 2 * FUNRURAL)])
            .await,
        Err(shared_kernel::UseCaseError::PeriodClosed { .. })
    ));
}

#[sqlx::test(migrations = false)]
async fn a_guide_with_a_reversal_neither_leaves_nor_enters_a_closed_month(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let left = case.purchase("2026-09-06").await;
    case.leave(&left).await.unwrap();
    let guide = case.month("2026-09-01").await.unwrap();
    let other = case.docs.expense.id();
    let on = |due_on: &'static str| [(due_on, 2 * FUNRURAL)];
    let closed = |result: Result<(), shared_kernel::UseCaseError>| {
        matches!(
            result,
            Err(shared_kernel::UseCaseError::PeriodClosed { .. })
        )
    };

    case.close("2026-11-01").await;
    assert!(closed(case.set_parcelas(&guide, &on("2026-11-10")).await));
    assert!(closed(
        case.change_guide(&guide, Some(other), Some(&on("2026-11-10")))
            .await
    ));
    case.set_parcelas(&guide, &on("2026-12-10")).await.unwrap();
    case.set_parcelas(&guide, &on("2026-10-21")).await.unwrap();

    case.close("2026-10-01").await;
    assert!(closed(case.set_parcelas(&guide, &on("2026-12-10")).await));
    assert!(closed(case.change_guide(&guide, Some(other), None).await));
    assert!(closed(
        case.change_guide(&guide, Some(other), Some(&on("2026-12-10")))
            .await
    ));

    let kept = case.month("2026-09-01").await.unwrap();
    assert_eq!(kept.installments()[0].due_on(), date("2026-10-21"));
    assert_eq!(kept.category_id(), guide.category_id());
}

#[sqlx::test(migrations = false)]
async fn a_guide_from_before_the_rule_changes_only_by_its_next_reversal(pool: PgPool) {
    let case = Case::new(&pool).await;
    case.purchase("2026-09-05").await;
    let before = case.purchase("2026-09-06").await;
    let after = case.purchase("2026-09-07").await;
    let guide = case.month("2026-09-01").await.unwrap().id();
    case.undo_purchase(&before).await;
    assert_eq!(case.figures().await[0].2, [2 * FUNRURAL, 0, 0, 0]);

    case.leave(&after).await.unwrap();

    assert_eq!(
        case.figures().await,
        [(guide, 1, [2 * FUNRURAL, FUNRURAL, FUNRURAL, 0], "open")]
    );
}

#[path = "second_guide_tests.rs"]
mod second_guide;
