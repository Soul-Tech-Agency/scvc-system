use async_trait::async_trait;
use chrono::{Datelike, Duration, NaiveDate};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, PageRequest, RepositoryError, UseCaseError};
use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::settlement_repository::{
    EncontroFilter, PayableAuthor,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::Repositories;
use crate::application::usecases::encontro::{
    EncontroCandidatesUseCase, EncontroSideInput, RegisterEncontroRequest,
    RegisterEncontroResponse, RegisterEncontroUseCase,
};
use crate::application::usecases::encontro_list::ListEncontrosUseCase;
use crate::application::usecases::fixtures::{Kit, owner};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::paid_by_other::register::{
    RegisterPaidByOtherRequest, RegisterPaidByOtherUseCase,
};
use crate::application::usecases::paid_by_other::undo::{
    UndoPaidByOtherRequest, UndoPaidByOtherUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period::DatePeriod;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

async fn seeded(pool: &PgPool, kit: &Kit) -> (Repositories, Title, Title) {
    migrate(pool).await;
    let repositories = pg_repositories(pool);
    let draft = |kind, category_id, amount| {
        Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(kit.producer),
            description: "Adiantamento de safra",
            category_id,
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: today() + Duration::days(30),
                amount,
            }],
        })
        .unwrap()
    };
    let (income, expense) = (kit.income(), kit.expense());
    let payable = draft(TitleKind::Payable, expense.id(), 30_000);
    let receivable = draft(TitleKind::Receivable, income.id(), 10_000);
    let mut first = audited();
    first.categories = kit
        .store
        .state()
        .categories
        .clone()
        .into_iter()
        .map(Stored::New)
        .collect();
    assert!(repositories.unit_of_work.commit(first).await.unwrap());
    let mut second = audited();
    second.titles.push(Stored::New(payable.clone()));
    second.titles.push(Stored::New(receivable.clone()));
    assert!(repositories.unit_of_work.commit(second).await.unwrap());
    let find = async |title: &Title| {
        repositories
            .titles
            .find(kit.company_id, title.id())
            .await
            .unwrap()
            .unwrap()
    };
    let (payable, receivable) = (find(&payable).await, find(&receivable).await);
    (repositories, payable, receivable)
}

async fn register(
    repositories: &Repositories,
    kit: &Kit,
    payable: &Title,
    receivable: &Title,
) -> Result<RegisterEncontroResponse, UseCaseError> {
    let side = |title: &Title| EncontroSideInput {
        title_id: title.id(),
        installment_number: 1,
        version: title.version(),
    };
    RegisterEncontroUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterEncontroRequest {
                payable: side(payable),
                receivable: side(receivable),
                amount: 10_000,
                settled_on: today(),
                reason: "Acordo com o parceiro".to_string(),
                retry: None,
            },
        )
        .await
}

#[sqlx::test(migrations = false)]
async fn two_encontros_of_the_last_open_amount_at_once_write_one_and_move_no_money(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;

    let (first, second) = tokio::join!(
        register(&repositories, &kit, &payable, &receivable),
        register(&repositories, &kit, &payable, &receivable),
    );

    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    let (encontros, settlements, transactions): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.offsets WHERE purpose = 'encontro'),
                (SELECT count(*) FROM finance.settlements
                 WHERE kind = 'offset' AND account_id IS NULL AND amount = 10000),
                (SELECT count(*) FROM finance.transactions)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((encontros, settlements, transactions), (1, 2, 0));
}

/// The producer pays the company's bill of another partner: it is owed to him.
async fn mark_as_paid_by_the_producer(
    repositories: &Repositories,
    kit: &Kit,
    receivable: &Title,
    expense_id: Uuid,
) -> Title {
    let bill = Title::new(TitleDraft {
        company_id: receivable.company_id(),
        kind: TitleKind::Payable,
        partner_id: Some(kit.supplier),
        description: "Peças da balança",
        category_id: expense_id,
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: today() + Duration::days(30),
            amount: 10_000,
        }],
    })
    .unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::New(bill.clone()));
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    RegisterPaidByOtherUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterPaidByOtherRequest {
                title_id: bill.id(),
                version: None,
                installment_number: 1,
                paid_on: today(),
                reimburse: true,
                label_id: None,
                partner_id: Some(kit.producer),
                retry: None,
            },
        )
        .await
        .unwrap();
    repositories
        .titles
        .find(kit.company_id, bill.id())
        .await
        .unwrap()
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_bill_he_paid_is_offered_and_listed_as_his_and_offset_once_by_two_people(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let bill =
        mark_as_paid_by_the_producer(&repositories, &kit, &receivable, payable.category_id()).await;
    let offered = EncontroCandidatesUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            bill.id(),
            Some(1),
            PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(offered.total, 1);
    assert_eq!(offered.candidates[0].title_id, receivable.id());

    let (first, second) = tokio::join!(
        register(&repositories, &kit, &bill, &receivable),
        register(&repositories, &kit, &bill, &receivable),
    );

    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    let settled: i64 = sqlx::query_scalar(
        "SELECT SUM(settled)::bigint FROM finance.installments WHERE title_id = ANY($1)",
    )
    .bind(vec![bill.id(), receivable.id()])
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(settled, 20_000);
    let of = async |partner_id| {
        ListEncontrosUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                EncontroFilter {
                    partner_id: Some(partner_id),
                    ..EncontroFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .total
    };
    assert_eq!((of(kit.producer).await, of(kit.supplier).await), (1, 0));
}

#[sqlx::test(migrations = false)]
async fn the_net_position_of_who_paid_the_bill_is_the_same_before_and_after(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let bill =
        mark_as_paid_by_the_producer(&repositories, &kit, &receivable, payable.category_id()).await;
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(kit.company_id)
    .bind(kit.producer)
    .execute(&pool)
    .await
    .unwrap();
    let totals = async || {
        let lines = repositories
            .shareholders
            .position(kit.company_id, Some(kit.producer), 10)
            .await
            .unwrap()
            .lines_of(kit.producer);
        (lines.open_payables.total, lines.open_receivables.total)
    };

    let before = totals().await;
    let saved = register(&repositories, &kit, &bill, &receivable)
        .await
        .unwrap();
    let after = totals().await;
    let version = repositories
        .titles
        .find(kit.company_id, bill.id())
        .await
        .unwrap()
        .unwrap()
        .version();
    ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .for_title(Some(bill.id()))
        .handle(
            &kit.owner(),
            ReverseOffsetRequest {
                id: saved.offset.id(),
                reason: "Acordo desfeito pelo parceiro".to_string(),
                version,
            },
        )
        .await
        .unwrap();

    assert_eq!(before, (40_000, 10_000));
    assert_eq!(after, (30_000, 0));
    assert_eq!(before.0 - before.1, after.0 - after.1);
    assert_eq!(totals().await, before);
}

#[sqlx::test(migrations = false)]
async fn the_mark_undone_and_the_bill_offset_at_once_never_leave_both(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let bill =
        mark_as_paid_by_the_producer(&repositories, &kit, &receivable, payable.category_id()).await;
    let owner = kit.owner();
    let undo = UndoPaidByOtherUseCase::new(repositories.clone());

    let (undone, offset) = tokio::join!(
        undo.handle(
            &owner,
            UndoPaidByOtherRequest {
                title_id: bill.id(),
                installment_number: 1,
            },
        ),
        register(&repositories, &kit, &bill, &receivable),
    );

    assert_eq!(usize::from(undone.is_ok()) + usize::from(offset.is_ok()), 1);
    let stored = repositories
        .titles
        .find(kit.company_id, bill.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.settled() > 0, stored.is_reimbursed());
}

#[sqlx::test(migrations = false)]
async fn two_reversals_at_once_open_the_accounts_once(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let saved = register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let version = repositories
        .titles
        .find(kit.company_id, payable.id())
        .await
        .unwrap()
        .unwrap()
        .version();
    let owner = kit.owner();
    let usecase = ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .for_title(Some(payable.id()));
    let reverse = || {
        usecase.handle(
            &owner,
            ReverseOffsetRequest {
                id: saved.offset.id(),
                reason: "Acordo desfeito pelo parceiro".to_string(),
                version,
            },
        )
    };

    let (first, second) = tokio::join!(reverse(), reverse());

    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    let (settled, reversed, rows): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT SUM(settled)::bigint FROM finance.installments),
                (SELECT count(*) FROM finance.offsets WHERE deleted_at IS NOT NULL),
                (SELECT count(*) FROM finance.settlements)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((settled, reversed, rows), (0, 1, 2));
}

#[sqlx::test(migrations = false)]
async fn an_encontro_and_a_payment_at_once_never_pass_the_open_amount(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let account = kit.account("Caixa", 0);
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let mut accounts = audited();
    accounts.accounts.push(Stored::New(account.clone()));
    assert!(repositories.unit_of_work.commit(accounts).await.unwrap());
    let settle = RegisterSettlementUseCase::new(repositories.clone(), kit.ports.clone());

    let (encontro, payment) = tokio::join!(
        register(&repositories, &kit, &payable, &receivable),
        settle.handle(
            &owner,
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: receivable.id(),
                version: Some(receivable.version()),
                installment_number: 1,
                account_id: account.id(),
                amount: 10_000,
                interest: 0,
                discount: 0,
                settled_on: today(),
            },
        ),
    );

    assert_eq!(
        usize::from(encontro.is_ok()) + usize::from(payment.is_ok()),
        1
    );
    let settled: i64 =
        sqlx::query_scalar("SELECT settled FROM finance.installments WHERE title_id = $1")
            .bind(receivable.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(settled, 10_000);
}

/// Closes the month after the usecase looked at it and before the commit takes its lock.
struct ClosesTheMonthFirst {
    inner: Arc<dyn UnitOfWork>,
    pool: PgPool,
    company_id: Uuid,
    month: NaiveDate,
}

#[async_trait]
impl UnitOfWork for ClosesTheMonthFirst {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES ($1, $2, $3, $1, now(), 'manual')",
        )
        .bind(Uuid::now_v7())
        .bind(self.company_id)
        .bind(self.month)
        .execute(&self.pool)
        .await?;
        self.inner.commit(changes).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_between_the_check_and_the_lock_refuses_the_encontro(pool: PgPool) {
    let kit = Kit::new();
    let (mut repositories, payable, receivable) = seeded(&pool, &kit).await;
    repositories.unit_of_work = Arc::new(ClosesTheMonthFirst {
        inner: repositories.unit_of_work.clone(),
        pool: pool.clone(),
        company_id: kit.company_id,
        month: today().with_day(1).unwrap(),
    });

    let result = register(&repositories, &kit, &payable, &receivable).await;

    assert!(matches!(result, Err(UseCaseError::PeriodClosed { .. })));
    let written: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.offsets)
              + (SELECT count(*) FROM finance.settlements)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0);
}

#[sqlx::test(migrations = false)]
async fn a_purged_partner_loses_the_typed_reason_of_his_encontros_only(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let forget = ForgetEncontroReasonsUseCase::new(repositories.clone());
    let reason = || async {
        sqlx::query_scalar::<_, String>("SELECT reason FROM finance.offsets")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let system = kit.system();
    let run = |partner_id| {
        forget.handle(
            &system,
            partner_id,
            InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "finance.PartnerPurged",
            },
        )
    };

    run(Uuid::now_v7()).await.unwrap();
    let other = reason().await;
    run(kit.producer).await.unwrap();

    assert_eq!(other, "Acordo com o parceiro");
    assert_eq!(reason().await, "Removido a pedido do titular");
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_between_the_check_and_the_lock_refuses_the_reversal(pool: PgPool) {
    let kit = Kit::new();
    let (mut repositories, payable, receivable) = seeded(&pool, &kit).await;
    let saved = register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let version = repositories
        .titles
        .find(kit.company_id, payable.id())
        .await
        .unwrap()
        .unwrap()
        .version();
    repositories.unit_of_work = Arc::new(ClosesTheMonthFirst {
        inner: repositories.unit_of_work.clone(),
        pool: pool.clone(),
        company_id: kit.company_id,
        month: today().with_day(1).unwrap(),
    });

    let result = ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .for_title(Some(payable.id()))
        .handle(
            &kit.owner(),
            ReverseOffsetRequest {
                id: saved.offset.id(),
                reason: "Acordo desfeito pelo parceiro".to_string(),
                version,
            },
        )
        .await;

    assert!(matches!(result, Err(UseCaseError::PeriodClosed { .. })));
    let reversed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.offsets WHERE deleted_at IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reversed, 0);
}

#[sqlx::test(migrations = false)]
async fn both_accounts_are_still_read_after_the_reversal(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let owner = kit.owner();
    let candidates = EncontroCandidatesUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            payable.id(),
            None,
            PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!((candidates.total, candidates.candidates.len()), (1, 1));
    let saved = register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let get = GetTitleUseCase::new(repositories.clone(), kit.ports.clone());
    let live = get
        .handle(&owner, GetTitleRequest { id: payable.id() })
        .await
        .unwrap();
    ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .for_title(Some(payable.id()))
        .handle(
            &owner,
            ReverseOffsetRequest {
                id: saved.offset.id(),
                reason: "Acordo desfeito pelo parceiro".to_string(),
                version: live.data.title.version(),
            },
        )
        .await
        .unwrap();

    for id in [payable.id(), receivable.id()] {
        let read = get.handle(&owner, GetTitleRequest { id }).await.unwrap();

        assert_eq!(read.encontros.len(), 1);
        assert!(read.encontros[0].reversed.is_some());
        assert_eq!(read.data.title.settled(), 0);
    }
}

#[sqlx::test(migrations = false)]
async fn candidates_leave_each_refused_kind_out_and_go_on_to_a_second_page(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let owner = kit.owner();
    let second = insert_receivable(&pool, &receivable, "manual", None).await;
    for origin in [
        "monthly_withholding",
        "intercompany_receivable",
        "intercompany_refund_receivable",
    ] {
        insert_receivable(&pool, &receivable, origin, None).await;
    }
    for (name, is_payroll, system_key) in [
        ("Salários do teste", true, None),
        ("Impostos retidos do teste", false, Some("withheld_tax")),
    ] {
        let category = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO finance.categories
                 (id, company_id, name, kind, is_payroll, system_key, created_at)
             VALUES (gen_random_uuid(), $1, $2, 'expense', $3, $4, now())
             ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL
             DO UPDATE SET name = EXCLUDED.name
             RETURNING id",
        )
        .bind(kit.company_id)
        .bind(name)
        .bind(is_payroll)
        .bind(system_key)
        .fetch_one(&pool)
        .await
        .unwrap();
        insert_receivable(&pool, &receivable, "manual", Some(category)).await;
    }
    let marked = insert_receivable(&pool, &receivable, "manual", None).await;
    sqlx::query(
        "INSERT INTO finance.shareholder_bill_marks
             (id, company_id, title_id, partner_id, marked_by, marked_at)
         SELECT gen_random_uuid(), company_id, id, partner_id, gen_random_uuid(), now()
         FROM finance.titles WHERE id = $1",
    )
    .bind(marked)
    .execute(&pool)
    .await
    .unwrap();
    let reimbursed = insert_receivable(&pool, &receivable, "manual", None).await;
    sqlx::query(
        "INSERT INTO finance.title_reimbursements
             (id, company_id, title_id, installment_number, partner_id, paid_on, created_at)
         SELECT gen_random_uuid(), company_id, id, 1, gen_random_uuid(), CURRENT_DATE, now()
         FROM finance.titles WHERE id = $1",
    )
    .bind(reimbursed)
    .execute(&pool)
    .await
    .unwrap();
    let candidates = EncontroCandidatesUseCase::new(repositories.clone(), kit.ports.clone());

    let mut found = Vec::new();
    for page in [1, 2] {
        let request = PageRequest::new(Some(page), Some(1)).unwrap();
        let read = candidates
            .handle(&owner, payable.id(), None, request)
            .await
            .unwrap();
        assert_eq!(read.total, 2);
        found.extend(read.candidates.iter().map(|each| each.title_id));
    }

    found.sort();
    let mut expected = vec![receivable.id(), second];
    expected.sort();
    assert_eq!(found, expected);
}

async fn insert_receivable(
    pool: &PgPool,
    like: &Title,
    origin: &str,
    category: Option<Uuid>,
) -> Uuid {
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO finance.titles
             (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
              version, created_at)
         SELECT gen_random_uuid(), company_id, kind, partner_id, description,
                COALESCE($3, category_id), $2,
                CASE WHEN $2 = 'manual' THEN NULL ELSE gen_random_uuid() END, 1, now()
         FROM finance.titles WHERE id = $1
         RETURNING id",
    )
    .bind(like.id())
    .bind(origin)
    .bind(category)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT $2, company_id, number, due_on, amount, 0
         FROM finance.installments WHERE title_id = $1",
    )
    .bind(like.id())
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrations = false)]
async fn the_category_report_says_how_much_of_what_is_done_was_an_encontro(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let saved = register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let day = saved.offset.settled_on();

    let report = repositories
        .categories
        .report(kit.company_id, day, day)
        .await
        .unwrap();

    for title in [&payable, &receivable] {
        let line = report
            .iter()
            .find(|line| line.category_id == title.category_id())
            .unwrap();
        assert!(line.encontro_done > 0);
        assert_eq!(line.done, line.encontro_done);
    }
}

async fn authored_payable(pool: &PgPool, like: &Title, author: Uuid) -> Title {
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO finance.titles
             (id, company_id, kind, partner_id, description, category_id, origin, version,
              created_at, created_by_kind, created_by)
         SELECT gen_random_uuid(), company_id, kind, partner_id, description, category_id,
                'manual', 1, now(), 'user', $2
         FROM finance.titles WHERE id = $1
         RETURNING id",
    )
    .bind(like.id())
    .bind(author)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         SELECT $2, company_id, number, due_on, amount, 0
         FROM finance.installments WHERE title_id = $1",
    )
    .bind(like.id())
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    pg_repositories(pool)
        .titles
        .find(like.company_id(), id)
        .await
        .unwrap()
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_list_filters_by_company_day_author_and_payroll_and_names_by_permission(pool: PgPool) {
    let kit = Kit::new();
    let (repositories, payable, receivable) = seeded(&pool, &kit).await;
    let first = register(&repositories, &kit, &payable, &receivable)
        .await
        .unwrap();
    let day = first.offset.settled_on();
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(kit.company_id)
    .bind(kit.producer)
    .execute(&pool)
    .await
    .unwrap();
    let position = repositories
        .shareholders
        .position(kit.company_id, Some(kit.producer), 10)
        .await
        .unwrap();
    let line = &position.lines_of(kit.producer).open_payables.items[0];
    assert_eq!(
        (line.settled_amount, line.encontro_amount),
        (10_000, 10_000)
    );
    sqlx::query("DELETE FROM finance.settings_shareholders")
        .execute(&pool)
        .await
        .unwrap();

    let list = ListEncontrosUseCase::new(repositories.clone(), kit.ports.clone());
    let request = PageRequest::new(None, None).unwrap();
    let total = async |filter: EncontroFilter| {
        list.handle(&kit.owner(), filter, &request)
            .await
            .unwrap()
            .total
    };
    let between = |from, to| EncontroFilter {
        period: DatePeriod::new(Some(from), Some(to)).unwrap(),
        ..EncontroFilter::default()
    };
    assert_eq!(total(between(day, day)).await, 1);
    assert_eq!(
        total(between(day + Duration::days(1), day + Duration::days(2))).await,
        0
    );

    // Two more: one whose payable its own recorder entered, one whose payable someone else did.
    let second_receivable = insert_receivable(&pool, &receivable, "manual", None).await;
    let third_receivable = insert_receivable(&pool, &receivable, "manual", None).await;
    let recorder = kit.owner();
    for (author, receivable_id) in [
        (recorder.user_id().unwrap(), second_receivable),
        (Uuid::now_v7(), third_receivable),
    ] {
        let payable = authored_payable(&pool, &payable, author).await;
        let receivable = repositories
            .titles
            .find(kit.company_id, receivable_id)
            .await
            .unwrap()
            .unwrap();
        let side = |title: &Title| EncontroSideInput {
            title_id: title.id(),
            installment_number: 1,
            version: title.version(),
        };
        RegisterEncontroUseCase::new(repositories.clone(), kit.ports.clone())
            .handle(
                &recorder,
                RegisterEncontroRequest {
                    payable: side(&payable),
                    receivable: side(&receivable),
                    amount: 10_000,
                    settled_on: today(),
                    reason: "Acordo com o parceiro".to_string(),
                    retry: None,
                },
            )
            .await
            .unwrap();
    }
    for (wanted, expected) in [
        (PayableAuthor::Same, 1),
        (PayableAuthor::Different, 1),
        (PayableAuthor::Unknown, 1),
    ] {
        let filter = EncontroFilter {
            payable_author: Some(wanted),
            ..EncontroFilter::default()
        };
        assert_eq!(total(filter).await, expected, "{wanted:?}");
    }

    let other = list
        .handle(&owner(Uuid::now_v7()), EncontroFilter::default(), &request)
        .await
        .unwrap();
    assert_eq!(other.total, 0);

    let unnamed = list
        .handle(
            &kit.member(&["settlement:read", "title:read"]),
            EncontroFilter::default(),
            &request,
        )
        .await
        .unwrap();
    assert!(unnamed.items.iter().all(|each| each.partner_name.is_none()));

    let entries = crate::infra::database::export::export_company(&pool, kit.company_id)
        .await
        .unwrap();
    let entry = entries
        .iter()
        .find(|entry| entry.path() == "financeiro/compensacoes.csv")
        .unwrap();
    let text = String::from_utf8(entry.bytes().to_vec()).unwrap();
    let row = text
        .lines()
        .find(|line| line.starts_with(&first.offset.id().to_string()))
        .unwrap();
    let columns: Vec<&str> = row.split(';').collect();
    let appended = &columns[columns.len() - 8..];
    assert_eq!(
        appended[..7],
        [
            payable.id().to_string().as_str(),
            "Adiantamento de safra",
            "1",
            receivable.id().to_string().as_str(),
            "Adiantamento de safra",
            "1",
            "Autor desconhecido",
        ]
    );
    assert!(!appended[7].is_empty());

    let wages = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO finance.categories
             (id, company_id, name, kind, is_payroll, created_at)
         VALUES (gen_random_uuid(), $1, 'Salários do teste', 'expense', true, now())
         RETURNING id",
    )
    .bind(kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE finance.titles SET category_id = $2 WHERE id = $1")
        .bind(payable.id())
        .bind(wages)
        .execute(&pool)
        .await
        .unwrap();
    let hidden = list
        .handle(
            &kit.member(&["settlement:read", "title:read"]),
            EncontroFilter::default(),
            &request,
        )
        .await
        .unwrap();
    assert_eq!(hidden.total, 2);
    assert_eq!(total(EncontroFilter::default()).await, 3);
}
