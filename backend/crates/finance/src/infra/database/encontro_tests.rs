use chrono::Duration;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::encontro::{
    EncontroSideInput, RegisterEncontroRequest, RegisterEncontroResponse, RegisterEncontroUseCase,
};
use crate::application::usecases::fixtures::Kit;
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
