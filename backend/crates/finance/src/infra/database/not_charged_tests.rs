use chrono::Duration;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::dashboard_chart_queries::find_totals_of_plantings;
use super::queries::find_planting_expenses;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::Kit;
use crate::application::usecases::not_charged::NotChargedInput;
use crate::application::usecases::not_charged::preview::PreviewNotChargedUseCase;
use crate::application::usecases::not_charged::register::{
    RegisterNotChargedRequest, RegisterNotChargedUseCase,
};
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::not_charged::token::PreviewKey;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Combinado com o dono: este serviço não será cobrado.";

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

fn key() -> PreviewKey {
    PreviewKey::new(&[9u8; 32]).unwrap()
}

async fn seeded(pool: &PgPool, kit: &Kit, amounts: &[i64]) -> (Repositories, Title) {
    seeded_kind(pool, kit, TitleKind::Receivable, amounts).await
}

async fn seeded_kind(
    pool: &PgPool,
    kit: &Kit,
    kind: TitleKind,
    amounts: &[i64],
) -> (Repositories, Title) {
    migrate(pool).await;
    let repositories = pg_repositories(pool);
    let (partner_id, category) = match kind {
        TitleKind::Receivable => (kit.buyer, kit.income()),
        TitleKind::Payable => (kit.supplier, kit.expense()),
    };
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind,
        partner_id: Some(partner_id),
        description: "Manutenção L200",
        category_id: category.id(),
        origin: TitleOrigin::Manual,
        installments: amounts
            .iter()
            .enumerate()
            .map(|(index, amount)| InstallmentDraft {
                due_on: today() + Duration::days(10 * (index as i64 + 1)),
                amount: *amount,
            })
            .collect(),
    })
    .unwrap();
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
    second.titles.push(Stored::New(title.clone()));
    assert!(repositories.unit_of_work.commit(second).await.unwrap());
    let title = repositories
        .titles
        .find(kit.company_id, title.id())
        .await
        .unwrap()
        .unwrap();
    (repositories, title)
}

fn input(title: &Title, amount: i64, reason: &str) -> NotChargedInput {
    NotChargedInput {
        title_id: title.id(),
        amount,
        settled_on: today(),
        reason: reason.to_string(),
        version: title.version(),
        reverse_commission: false,
    }
}

async fn token(
    repositories: &Repositories,
    kit: &Kit,
    actor: &shared_kernel::Actor,
    input: NotChargedInput,
) -> String {
    PreviewNotChargedUseCase::new(repositories.clone(), kit.ports.clone(), key())
        .handle(actor, input)
        .await
        .unwrap()
        .data
        .preview_token
        .unwrap()
}

async fn register(
    repositories: &Repositories,
    kit: &Kit,
    actor: &shared_kernel::Actor,
    input: NotChargedInput,
    preview_token: String,
) -> Result<Title, UseCaseError> {
    RegisterNotChargedUseCase::new(repositories.clone(), kit.ports.clone(), key())
        .handle(
            actor,
            RegisterNotChargedRequest {
                input,
                preview_token,
                retry: None,
            },
        )
        .await
        .map(|response| response.data.title)
}

#[sqlx::test(migrations = false)]
async fn register_and_reverse_keep_every_row_and_move_no_money(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[100_000, 24_000]).await;
    let padded = format!("\u{00a0}\u{3000} {REASON} \u{2003}");
    let preview_token = token(&repositories, &kit, &owner, input(&title, 120_000, &padded)).await;

    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 120_000, &padded),
        preview_token,
    )
    .await
    .unwrap();

    assert_eq!(saved.open_amount(), 4_000);
    let (purpose, reason, created_by): (String, String, Uuid) = sqlx::query_as(
        "SELECT purpose, reason, created_by FROM finance.offsets WHERE company_id = $1",
    )
    .bind(kit.company_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(purpose, "not_charged");
    assert_eq!(reason, REASON);
    assert_eq!(Some(created_by), owner.user_id());
    let settlements: Vec<(i16, i64, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT installment_number, amount, account_id, kind FROM finance.settlements
         WHERE company_id = $1 ORDER BY installment_number",
    )
    .bind(kit.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        settlements,
        [
            (1, 100_000, None, "offset".to_string()),
            (2, 20_000, None, "offset".to_string())
        ]
    );
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();

    let reopened = ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            ReverseOffsetRequest {
                id: offset_id,
                reason: "Lançado na conta errada.".to_string(),
                version: saved.version(),
            },
        )
        .await
        .unwrap()
        .data
        .title;

    assert_eq!(reopened.open_amount(), 124_000);
    let (offsets, reversed, settlements_kept, settlements_live, transactions): (
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.offsets),
                (SELECT count(*) FROM finance.offsets
                 WHERE deleted_at IS NOT NULL AND reversed_by IS NOT NULL
                   AND reversal_reason = 'Lançado na conta errada.'),
                (SELECT count(*) FROM finance.settlements),
                (SELECT count(*) FROM finance.settlements WHERE deleted_at IS NULL),
                (SELECT count(*) FROM finance.transactions)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (
            offsets,
            reversed,
            settlements_kept,
            settlements_live,
            transactions
        ),
        (1, 1, 2, 0, 0)
    );
    let settled: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(settled), 0)::bigint FROM finance.installments WHERE title_id = $1",
    )
    .bind(title.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(settled, 0);
}

#[sqlx::test(migrations = false)]
async fn two_registers_of_the_last_open_amount_at_once_write_one(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;

    let (first, second) = tokio::join!(
        register(
            &repositories,
            &kit,
            &owner,
            input(&title, 9_000, REASON),
            preview_token.clone()
        ),
        register(
            &repositories,
            &kit,
            &owner,
            input(&title, 9_000, REASON),
            preview_token
        ),
    );

    assert_eq!(
        [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    let (offsets, settled): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.offsets),
                (SELECT settled FROM finance.installments WHERE title_id = $1)",
    )
    .bind(title.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((offsets, settled), (1, 9_000));
}

#[sqlx::test(migrations = false)]
async fn a_payable_forgiveness_round_trips_with_its_purpose(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded_kind(&pool, &kit, TitleKind::Payable, &[7_000, 3_000]).await;
    let planting = Uuid::now_v7();
    sqlx::query("UPDATE finance.titles SET planting_id = $2 WHERE id = $1")
        .bind(title.id())
        .bind(planting)
        .execute(&pool)
        .await
        .unwrap();
    let cost_of_the_field = async || {
        let listed = find_planting_expenses(&pool, kit.company_id, &[planting])
            .await
            .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let total = find_totals_of_plantings(&mut conn, kit.company_id, &[planting], true)
            .await
            .unwrap();
        assert_eq!(total, [(planting, listed[0].amount)]);
        listed[0].amount
    };
    assert_eq!(cost_of_the_field().await, 10_000);
    let preview_token = token(&repositories, &kit, &owner, input(&title, 8_000, REASON)).await;

    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 8_000, REASON),
        preview_token,
    )
    .await
    .unwrap();

    assert_eq!(saved.open_amount(), 2_000);
    let purpose: String = sqlx::query_scalar("SELECT purpose FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(purpose, "creditor_forgave");
    assert_eq!(cost_of_the_field().await, 2_000);
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reopened = reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();
    assert_eq!(reopened.open_amount(), 10_000);
    assert_eq!(cost_of_the_field().await, 10_000);
}

#[sqlx::test(migrations = false)]
async fn forgiven_payables_counts_the_live_forgiveness_of_the_category_only(pool: PgPool) {
    use crate::application::repositories::traits::settlement_repository::ForgivenPayables;

    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded_kind(&pool, &kit, TitleKind::Payable, &[7_000, 3_000]).await;
    let forgiven = |company_id: Uuid, category_id: Uuid| {
        let repositories = repositories.clone();
        async move {
            repositories
                .settlements
                .forgiven_payables(company_id, category_id)
                .await
                .unwrap()
        }
    };
    let none = ForgivenPayables::default();
    assert_eq!(forgiven(kit.company_id, title.category_id()).await, none);
    let preview_token = token(&repositories, &kit, &owner, input(&title, 8_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 8_000, REASON),
        preview_token,
    )
    .await
    .unwrap();

    assert_eq!(
        forgiven(kit.company_id, title.category_id()).await,
        ForgivenPayables {
            count: 1,
            amount: 8_000
        }
    );
    assert_eq!(forgiven(kit.company_id, kit.income().id()).await, none);
    assert_eq!(forgiven(Uuid::now_v7(), title.category_id()).await, none);

    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();
    assert_eq!(forgiven(kit.company_id, title.category_id()).await, none);
}

async fn reverse(
    repositories: &Repositories,
    kit: &Kit,
    actor: &shared_kernel::Actor,
    offset_id: Uuid,
    version: i64,
) -> Result<Title, UseCaseError> {
    ReverseOffsetUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ReverseOffsetRequest {
                id: offset_id,
                reason: "Lançado na conta errada.".to_string(),
                version,
            },
        )
        .await
        .map(|response| response.data.title)
}

#[sqlx::test(migrations = false)]
async fn a_second_reverse_after_the_first_is_not_found(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 9_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reopened = reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();

    let again = reverse(&repositories, &kit, &owner, offset_id, reopened.version()).await;

    assert!(matches!(again, Err(UseCaseError::NotFound("offset"))));
}

#[sqlx::test(migrations = false)]
async fn two_reverses_at_once_reopen_the_amount_once(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 9_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();

    let (first, second) = tokio::join!(
        reverse(&repositories, &kit, &owner, offset_id, saved.version()),
        reverse(&repositories, &kit, &owner, offset_id, saved.version()),
    );

    assert_eq!(
        [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    let (settled, live, reversed): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT settled FROM finance.installments WHERE title_id = $1),
                (SELECT count(*) FROM finance.settlements WHERE deleted_at IS NULL),
                (SELECT count(*) FROM finance.offsets WHERE deleted_at IS NOT NULL)",
    )
    .bind(title.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((settled, live, reversed), (0, 0, 1));
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_a_not_charged_of_the_same_amount_at_once_close_it_once(pool: PgPool) {
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    let kit = Kit::new();
    let owner = kit.owner();
    let account = kit.account("Caixa", 0);
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let mut accounts = audited();
    accounts.accounts.push(Stored::New(account.clone()));
    assert!(repositories.unit_of_work.commit(accounts).await.unwrap());
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;

    let settle = RegisterSettlementUseCase::new(repositories.clone(), kit.ports.clone());
    let (not_charged, payment) = tokio::join!(
        register(
            &repositories,
            &kit,
            &owner,
            input(&title, 9_000, REASON),
            preview_token
        ),
        settle.handle(
            &owner,
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: title.id(),
                version: Some(title.version()),
                installment_number: 1,
                account_id: account.id(),
                amount: 9_000,
                interest: 0,
                discount: 0,
                settled_on: today(),
            },
        ),
    );

    assert_eq!(
        [not_charged.is_ok(), payment.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    let (settled, live): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT settled FROM finance.installments WHERE title_id = $1),
                (SELECT count(*) FROM finance.settlements WHERE deleted_at IS NULL)",
    )
    .bind(title.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((settled, live), (9_000, 1));
}

#[sqlx::test(migrations = false)]
async fn purging_a_title_whose_not_charged_was_reversed_is_refused_and_keeps_the_history(
    pool: PgPool,
) {
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};

    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 9_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();

    let purged = PurgeTitleUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(&owner, PurgeTitleRequest { id: title.id() })
        .await;

    let kept: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.titles WHERE id = $1),
                (SELECT count(*) FROM finance.settlements WHERE title_id = $1),
                (SELECT count(*) FROM finance.offsets WHERE id = $2)",
    )
    .bind(title.id())
    .bind(offset_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        matches!(
            purged,
            Err(UseCaseError::Domain(
                shared_kernel::DomainError::Rule { .. }
            ))
        ),
        "purge answered {:?}; title, settlements, offset now {kept:?}",
        purged.map(|_| ())
    );
    assert_eq!(kept, (1, 1, 1));
}

#[sqlx::test(migrations = false)]
async fn the_commit_refuses_purging_a_title_with_offset_history_under_its_lock(pool: PgPool) {
    use crate::application::repositories::traits::unit_of_work::TITLE_HAS_OFFSET_HISTORY;

    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 9_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();
    let current = repositories
        .titles
        .find_any(kit.company_id, title.id())
        .await
        .unwrap()
        .unwrap();
    let mut changes = audited();
    changes.purged_titles.push(current);

    let error = repositories.unit_of_work.commit(changes).await.unwrap_err();

    assert!(
        matches!(&error, shared_kernel::RepositoryError::Conflict(name) if name == TITLE_HAS_OFFSET_HISTORY),
        "{error:?}"
    );
    let kept: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM finance.titles WHERE id = $1),
                (SELECT count(*) FROM finance.settlements WHERE title_id = $1),
                (SELECT count(*) FROM finance.offsets WHERE id = $2)",
    )
    .bind(title.id())
    .bind(offset_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, (1, 1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_title_whose_only_offset_history_is_a_reversed_barter_can_still_be_purged(pool: PgPool) {
    use super::offset_purpose_migration_tests::{barter, contract, sale};
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};

    let kit = Kit::new();
    let (repositories, title) = seeded_kind(&pool, &kit, TitleKind::Payable, &[9_000]).await;
    let contract_id = contract(&pool, &kit).await;
    let sale_id = sale(&pool, &kit).await;
    let offset_id = barter(&pool, &kit, contract_id, sale_id, true).await;
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, amount, interest, discount,
            settled_on, created_at, deleted_at, kind, offset_id)
         VALUES ($1, $2, $3, 1, 9000, 0, 0, '2026-03-20', now(), now(), 'offset', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(kit.company_id)
    .bind(title.id())
    .bind(offset_id)
    .execute(&pool)
    .await
    .unwrap();

    PurgeTitleUseCase::new(repositories, kit.ports.clone())
        .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
        .await
        .unwrap();

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.titles WHERE id = $1")
        .bind(title.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

async fn export_file(pool: &PgPool, kit: &Kit, path: &str) -> String {
    let entries = crate::infra::database::export::export_company(pool, kit.company_id)
        .await
        .unwrap();
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_export_types_a_not_charged_and_lists_its_reason_author_and_reversal(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 3_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 3_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let reversed_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    let reopened = reverse(&repositories, &kit, &owner, reversed_id, saved.version())
        .await
        .unwrap();
    let preview_token = token(&repositories, &kit, &owner, input(&reopened, 2_000, REASON)).await;
    register(
        &repositories,
        &kit,
        &owner,
        input(&reopened, 2_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let (live_id, author): (Uuid, Uuid) =
        sqlx::query_as("SELECT id, created_by FROM finance.offsets WHERE deleted_at IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();

    let settlements = export_file(&pool, &kit, "financeiro/baixas.csv").await;
    for (offset_id, why) in [(reversed_id, "Lançado na conta errada."), (live_id, "")] {
        assert_eq!(
            settlements
                .lines()
                .filter(|line| line.ends_with(&format!(";Não cobrado;{offset_id};;;{why};")))
                .count(),
            1,
            "{settlements}"
        );
    }
    assert!(!settlements.contains("Compensação na troca"));

    let offsets = export_file(&pool, &kit, "financeiro/compensacoes.csv").await;
    let row = |id: Uuid| {
        offsets
            .lines()
            .find(|line| line.starts_with(&id.to_string()))
            .unwrap()
            .to_string()
    };
    assert!(
        row(live_id).ends_with(&format!(";;Não cobrado;{REASON};{author};;;;;;;;;;;")),
        "{offsets}"
    );
    assert!(
        row(reversed_id).ends_with(&format!(
            ";Não cobrado;{REASON};{author};{author};Lançado na conta errada.;;;;;;;;;"
        )),
        "{offsets}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_export_types_a_creditor_forgiveness_as_perdoado_pelo_credor(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded_kind(&pool, &kit, TitleKind::Payable, &[4_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 4_000, REASON)).await;
    register(
        &repositories,
        &kit,
        &owner,
        input(&title, 4_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();

    let settlements = export_file(&pool, &kit, "financeiro/baixas.csv").await;
    assert!(
        settlements
            .lines()
            .any(|line| line.ends_with(&format!(";Perdoado pelo credor;{offset_id};;;;"))),
        "{settlements}"
    );
    let offsets = export_file(&pool, &kit, "financeiro/compensacoes.csv").await;
    assert!(
        offsets
            .lines()
            .any(|line| line.starts_with(&offset_id.to_string())
                && line.contains(&format!(";Perdoado pelo credor;{REASON};"))),
        "{offsets}"
    );
}

#[sqlx::test(migrations = false)]
async fn has_live_not_charged_sees_only_a_live_not_charged_or_creditor_forgiveness_of_the_company(
    pool: PgPool,
) {
    use super::offset_purpose_migration_tests::{barter, contract, sale};

    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let has = |company_id: Uuid, title_id: Uuid| {
        let repositories = repositories.clone();
        async move {
            repositories
                .settlements
                .has_live_not_charged(company_id, &[title_id])
                .await
                .unwrap()
        }
    };
    let preview_token = token(&repositories, &kit, &owner, input(&title, 3_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 3_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    assert!(has(kit.company_id, title.id()).await);
    assert!(!has(Uuid::now_v7(), title.id()).await);

    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();
    assert!(!has(kit.company_id, title.id()).await);

    let contract_id = contract(&pool, &kit).await;
    let sale_id = sale(&pool, &kit).await;
    let barter_id = barter(&pool, &kit, contract_id, sale_id, false).await;
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, amount, interest, discount,
            settled_on, created_at, kind, offset_id)
         VALUES ($1, $2, $3, 1, 1000, 0, 0, '2026-03-20', now(), 'offset', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(kit.company_id)
    .bind(title.id())
    .bind(barter_id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(!has(kit.company_id, title.id()).await);

    let payable = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.supplier),
        description: "Manutenção L200",
        category_id: kit.expense().id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: today() + Duration::days(10),
            amount: 4_000,
        }],
    })
    .unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::New(payable.clone()));
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    let payable = repositories
        .titles
        .find(kit.company_id, payable.id())
        .await
        .unwrap()
        .unwrap();
    let preview_token = token(&repositories, &kit, &owner, input(&payable, 4_000, REASON)).await;
    register(
        &repositories,
        &kit,
        &owner,
        input(&payable, 4_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    assert!(has(kit.company_id, payable.id()).await);
    assert_eq!(
        repositories
            .settlements
            .live_not_charged_amount(kit.company_id, payable.id())
            .await
            .unwrap(),
        4_000
    );
}

async fn pay_with_money(pool: &PgPool, kit: &Kit, title: &Title, amount: i64) {
    let account = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Caixa', 'cash', 0, '2026-01-01', now())",
    )
    .bind(account)
    .bind(kit.company_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at, kind)
         VALUES ($1, $2, $3, 1, $4, $5, 0, 0, $6, now(), 'payment')",
    )
    .bind(Uuid::now_v7())
    .bind(kit.company_id)
    .bind(title.id())
    .bind(account)
    .bind(amount)
    .bind(today())
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_reports_keep_a_not_charged_out_of_done_and_paid(pool: PgPool) {
    use crate::application::repositories::traits::expense_report_repository::ExpenseRange;

    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded_kind(&pool, &kit, TitleKind::Payable, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 4_000, REASON)).await;
    let saved = register(
        &repositories,
        &kit,
        &owner,
        input(&title, 4_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    pay_with_money(&pool, &kit, &title, 3_000).await;
    let (from, to) = (today() - Duration::days(1), today() + Duration::days(1));

    let categories = repositories
        .categories
        .report(kit.company_id, from, to)
        .await
        .unwrap();
    let line = categories
        .iter()
        .find(|line| line.category_id == title.category_id())
        .unwrap();
    assert_eq!((line.done, line.not_charged), (3_000, 4_000));

    let expenses = repositories
        .expense_report
        .sums(kit.company_id, ExpenseRange { from, to }, false)
        .await
        .unwrap();
    let paid: i64 = expenses
        .iter()
        .filter(|line| line.category_id == title.category_id())
        .map(|line| line.paid)
        .sum();
    let offset_paid: i64 = expenses
        .iter()
        .filter(|line| line.category_id == title.category_id())
        .map(|line| line.offset_paid)
        .sum();
    assert_eq!((paid, offset_paid), (3_000, 0));
    let forgiven: i64 = expenses
        .iter()
        .filter(|line| line.category_id == title.category_id())
        .map(|line| line.forgiven)
        .sum();
    assert_eq!(forgiven, 4_000);

    let offset_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    reverse(&repositories, &kit, &owner, offset_id, saved.version())
        .await
        .unwrap();
    let after = repositories
        .expense_report
        .sums(kit.company_id, ExpenseRange { from, to }, false)
        .await
        .unwrap();
    let sum = |pick: fn(
        &crate::application::repositories::traits::expense_report_repository::ExpenseLine,
    ) -> i64|
     -> i64 {
        after
            .iter()
            .filter(|line| line.category_id == title.category_id())
            .map(pick)
            .sum()
    };
    assert_eq!(sum(|line| line.forgiven), 0);
    assert_eq!(
        (sum(|line| line.paid), sum(|line| line.offset_paid)),
        (3_000, 0)
    );
}

#[sqlx::test(migrations = false)]
async fn the_category_report_never_counts_another_companys_not_charged(pool: PgPool) {
    let kit = Kit::new();
    let owner = kit.owner();
    let (repositories, title) = seeded(&pool, &kit, &[9_000]).await;
    let preview_token = token(&repositories, &kit, &owner, input(&title, 9_000, REASON)).await;
    register(
        &repositories,
        &kit,
        &owner,
        input(&title, 9_000, REASON),
        preview_token,
    )
    .await
    .unwrap();
    let (from, to) = (today() - Duration::days(1), today() + Duration::days(1));

    let other = repositories
        .categories
        .report(Uuid::now_v7(), from, to)
        .await
        .unwrap();
    let own = repositories
        .categories
        .report(kit.company_id, from, to)
        .await
        .unwrap();

    assert_eq!(other.iter().map(|line| line.not_charged).sum::<i64>(), 0);
    assert_eq!(own.iter().map(|line| line.not_charged).sum::<i64>(), 9_000);
}
