use async_trait::async_trait;
use chrono::{Datelike, Duration, NaiveDate};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, PageRequest, RepositoryError, UseCaseError};
use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::Repositories;
use crate::application::usecases::encontro::{
    EncontroCandidatesUseCase, EncontroSideInput, ForgetEncontroReasonsUseCase,
    RegisterEncontroRequest, RegisterEncontroResponse, RegisterEncontroUseCase,
};
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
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
        .handle(&owner, payable.id(), PageRequest::new(None, None).unwrap())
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
