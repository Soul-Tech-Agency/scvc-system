use chrono::Duration;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, RepositoryError};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::offset::{Offset, ReversalDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft, title_status};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE_POINTER: &str = "20270108130100";
const BEFORE_LINKS: &str = "20270109120100";
const POINTER_UP: &str =
    include_str!("../../../migrations/20270108140000_add_titles_reversal_pointer.up.sql");
const POINTER_DOWN: &str =
    include_str!("../../../migrations/20270108140000_add_titles_reversal_pointer.down.sql");
const DROP_KEY_DOWN: &str =
    include_str!("../../../migrations/20270108140100_drop_titles_origin_key.down.sql");
const B3_UP: &str =
    include_str!("../../../migrations/20270108120000_add_sale_allocation_origins.up.sql");

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn audited() -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        Uuid::now_v7(),
    ))
}

async fn seeded(pool: &PgPool, kit: &Kit) -> Repositories {
    let repositories = pg_repositories(pool);
    kit.income();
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
    repositories
}

fn receivable(kit: &Kit, origin: TitleOrigin) -> Title {
    Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de soja",
        category_id: kit.income().id(),
        origin,
        installments: vec![
            InstallmentDraft {
                due_on: today() + Duration::days(10),
                amount: 600,
            },
            InstallmentDraft {
                due_on: today() + Duration::days(40),
                amount: 400,
            },
        ],
    })
    .unwrap()
}

async fn stored(repositories: &Repositories, kit: &Kit, origin: TitleOrigin) -> Title {
    let title = receivable(kit, origin);
    let mut changes = audited();
    changes.titles.push(Stored::New(title.clone()));
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    find(repositories, kit, title.id()).await
}

async fn find(repositories: &Repositories, kit: &Kit, id: Uuid) -> Title {
    repositories
        .titles
        .find(kit.company_id, id)
        .await
        .unwrap()
        .unwrap()
}

fn draft() -> ReversalDraft {
    ReversalDraft {
        settled_on: today(),
        reason: ReversalReason::SaleCanceled,
        month_closed: false,
        created_by: None,
        sale_id: None,
        amount: None,
        due_on: None,
    }
}

fn reversal_changes(title: &mut Title) -> (Changes, Offset) {
    let planned = title.reverse(draft()).unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::Changed(title.clone()));
    changes.offsets.push(Stored::New(planned.offset.clone()));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    (changes, planned.offset)
}

async fn reversed(repositories: &Repositories, kit: &Kit, origin: TitleOrigin) -> (Title, Offset) {
    let mut title = stored(repositories, kit, origin).await;
    let (changes, offset) = reversal_changes(&mut title);
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    (find(repositories, kit, title.id()).await, offset)
}

async fn view_columns(conn: &mut PgConnection) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT column_name::text, data_type::text FROM information_schema.columns
         WHERE table_schema = 'finance' AND table_name = 'titles_missing_invoice'
         ORDER BY ordinal_position",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap()
}

async fn view_text(conn: &mut PgConnection) -> String {
    sqlx::query_scalar("SELECT pg_get_viewdef('finance.titles_missing_invoice'::regclass, true)")
        .fetch_one(&mut *conn)
        .await
        .unwrap()
}

async fn missing_invoice(pool: &PgPool, id: Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.titles_missing_invoice WHERE title_id = $1)",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn b3_view() -> &'static str {
    let start = B3_UP
        .find("CREATE OR REPLACE VIEW finance.titles_missing_invoice")
        .unwrap();
    let end = B3_UP[start..].find(");\n").unwrap() + start + 3;
    &B3_UP[start..end]
}

#[sqlx::test(migrations = false)]
async fn up_down_up_keeps_every_title_and_the_down_restores_b3s_view(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    stored(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    stored(&repositories, &kit, TitleOrigin::Manual).await;
    let snapshot = "SELECT jsonb_strip_nulls(to_jsonb(t) - 'origin_seq')::text
                    FROM finance.titles t ORDER BY id";
    let before: Vec<String> = sqlx::query_scalar(snapshot).fetch_all(&pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let columns = view_columns(&mut conn).await;
    drop(conn);

    revert_after(&pool, BEFORE_POINTER).await;

    let mut conn = pool.acquire().await.unwrap();
    let down: Vec<String> = sqlx::query_scalar(snapshot)
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(down, before);
    let mut b3 = pool.begin().await.unwrap();
    let current = view_text(&mut conn).await;
    run(&mut b3, b3_view()).await.unwrap();
    assert_eq!(view_text(&mut b3).await, current);
    drop(b3);
    assert_eq!(view_columns(&mut conn).await, columns);
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes
         WHERE schemaname = 'finance' AND tablename = 'titles' AND indexname LIKE 'titles_origin%'
         ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(kept, ["titles_origin_key"]);
    let pointer: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM pg_attribute
                         WHERE attrelid = 'finance.titles'::regclass
                           AND attname = 'reversed_by_offset_id' AND NOT attisdropped)",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    assert!(!pointer);
    drop(conn);

    reapply_after(&pool, BEFORE_POINTER).await;

    let up: Vec<String> = sqlx::query_scalar(snapshot).fetch_all(&pool).await.unwrap();
    assert_eq!(up, before);
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(view_columns(&mut conn).await, columns);
    let seqs: Vec<(i16, Option<Uuid>)> =
        sqlx::query_as("SELECT origin_seq, reversed_by_offset_id FROM finance.titles")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert!(seqs.iter().all(|row| *row == (1, None)));
}

#[sqlx::test(migrations = false)]
async fn a_full_reversal_retires_the_title_in_one_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;

    let (title, offset) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;

    assert_eq!(title.reversed_by_offset_id(), Some(offset.id()));
    assert_eq!(title.open_amount(), 0);
    assert_eq!(title_status(&title, 0, 0), "reversed");
    let stored = repositories
        .settlements
        .offset(kit.company_id, offset.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.purpose(), OffsetPurpose::Reversal);
    assert_eq!(stored.reason_code(), Some(ReversalReason::SaleCanceled));
    assert_eq!(stored.reason(), Some("Venda cancelada"));
    assert!(!missing_invoice(&pool, title.id()).await);
}

#[sqlx::test(migrations = false)]
async fn a_reversal_and_its_reissue_commit_together_and_a_racing_reissue_conflicts(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let origin = TitleOrigin::Sale(Uuid::now_v7());
    let mut first = stored(&repositories, &kit, origin).await;
    let (mut changes, _) = reversal_changes(&mut first);
    let mut reissue = receivable(&kit, origin);
    reissue.number_after(first.origin_seq()).unwrap();
    changes.titles.push(Stored::New(reissue.clone()));

    assert!(repositories.unit_of_work.commit(changes).await.unwrap());

    let active = find(&repositories, &kit, reissue.id()).await;
    assert_eq!(active.origin_seq(), 2);
    assert!(!active.is_reversed());
    assert!(missing_invoice(&pool, active.id()).await);
    let mut racing = receivable(&kit, origin);
    racing.number_after(first.origin_seq()).unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::New(racing));
    let error = repositories.unit_of_work.commit(changes).await.unwrap_err();
    assert!(
        matches!(
            &error,
            RepositoryError::Conflict(name)
                if name == "titles_origin_live_key" || name == "titles_origin_seq_key"
        ),
        "{error:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_second_active_title_of_an_origin_conflicts(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let origin = TitleOrigin::Sale(Uuid::now_v7());
    stored(&repositories, &kit, origin).await;
    let mut second = receivable(&kit, origin);
    second.number_after(1).unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::New(second));

    let error = repositories.unit_of_work.commit(changes).await.unwrap_err();

    assert!(
        matches!(&error, RepositoryError::Conflict(name) if name == "titles_origin_live_key"),
        "{error:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversed_title_keeps_its_pointer_and_is_never_removed(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let (title, _) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let id = title.id();

    for statement in [
        format!("UPDATE finance.titles SET reversed_by_offset_id = NULL WHERE id = '{id}'"),
        format!(
            "UPDATE finance.titles SET reversed_by_offset_id = gen_random_uuid() WHERE id = '{id}'"
        ),
        format!("UPDATE finance.titles SET deleted_at = now() WHERE id = '{id}'"),
    ] {
        let mut tx = pool.begin().await.unwrap();

        let error = run(&mut tx, &statement).await.unwrap_err();

        assert!(error.contains("keeps its reversal"), "{statement}: {error}");
    }
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &format!(
            "UPDATE finance.titles SET description = description, version = version
             WHERE id = '{id}'"
        ),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversed_titles_installment_never_reopens(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let (title, _) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        &format!(
            "UPDATE finance.installments SET settled = settled - 100
             WHERE title_id = '{}' AND number = 1",
            title.id()
        ),
    )
    .await
    .unwrap();

    let error = tx.commit().await.unwrap_err().to_string();

    assert!(error.contains("must stay fully settled"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_pointer_needs_a_live_full_reversal_of_the_same_company(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let title = stored(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let id = title.id();
    let company = kit.company_id;
    let not_charged = Uuid::now_v7();
    let partial = Uuid::now_v7();
    let setup = format!(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
         VALUES ('{not_charged}', '{company}', 1000, CURRENT_DATE, now(), 'not_charged',
                 'Cliente quitou por fora', '{company}');
         INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
         VALUES ('{partial}', '{company}', 600, CURRENT_DATE, now(), 'reversal',
                 'Venda cancelada', 'sale_canceled');
         INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, amount, interest, discount,
            settled_on, created_at, kind, offset_id)
         VALUES (gen_random_uuid(), '{company}', '{id}', 1, 600, 0, 0, CURRENT_DATE, now(),
                 'offset', '{partial}');
         UPDATE finance.installments SET settled = amount WHERE title_id = '{id}' AND number = 1;"
    );
    for (pointer, why) in [
        (Uuid::now_v7(), "no offset"),
        (not_charged, "not a reversal"),
        (partial, "a reversal of part of it"),
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &setup).await.unwrap();
        run(
            &mut tx,
            &format!(
                "UPDATE finance.titles SET reversed_by_offset_id = '{pointer}' WHERE id = '{id}'"
            ),
        )
        .await
        .unwrap();

        let error = tx.commit().await.unwrap_err().to_string();

        assert!(
            error.contains("is not fully reversed") || error.contains("must stay fully settled"),
            "{why}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn two_reversals_that_add_up_close_no_bill_but_a_months_guide(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let company = kit.company_id;
    for origin in [
        TitleOrigin::Sale(Uuid::now_v7()),
        TitleOrigin::Withdrawal(Uuid::now_v7()),
    ] {
        let id = stored(&repositories, &kit, origin).await.id();
        let [first, last] = [Uuid::now_v7(), Uuid::now_v7()];
        let mut tx = pool.begin().await.unwrap();
        run(
            &mut tx,
            &format!(
                "INSERT INTO finance.offsets
                   (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
                 VALUES ('{first}', '{company}', 600, CURRENT_DATE, now(), 'reversal',
                         'Venda cancelada', 'sale_canceled'),
                        ('{last}', '{company}', 400, CURRENT_DATE, now(), 'reversal',
                         'Venda cancelada', 'sale_canceled');
                 INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, amount, interest, discount,
                    settled_on, created_at, kind, offset_id)
                 VALUES (gen_random_uuid(), '{company}', '{id}', 1, 600, 0, 0, CURRENT_DATE, now(),
                         'offset', '{first}'),
                        (gen_random_uuid(), '{company}', '{id}', 2, 400, 0, 0, CURRENT_DATE, now(),
                         'offset', '{last}');
                 UPDATE finance.installments SET settled = amount WHERE title_id = '{id}';
                 UPDATE finance.titles SET reversed_by_offset_id = '{last}' WHERE id = '{id}';"
            ),
        )
        .await
        .unwrap();

        let error = tx.commit().await.unwrap_err().to_string();

        assert!(
            error.contains("is not fully reversed") || error.contains("must stay fully settled"),
            "{origin:?}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_view_never_lists_a_reversed_title_and_keeps_an_active_one(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;

    let (gone, _) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let active = stored(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;

    assert!(!missing_invoice(&pool, gone.id()).await);
    assert!(missing_invoice(&pool, active.id()).await);
}

#[sqlx::test(migrations = false)]
async fn an_unknown_view_text_stops_the_up_and_the_down(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_LINKS).await;
    let changed = b3_view().replace(
        "WHERE t.deleted_at IS NULL",
        "WHERE t.deleted_at IS NULL AND t.version >= 0",
    );
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, DROP_KEY_DOWN).await.unwrap();
    run(
        &mut tx,
        &changed.replace(");\n", ") AND t.reversed_by_offset_id IS NULL;\n"),
    )
    .await
    .unwrap();

    let error = run(&mut tx, POINTER_DOWN).await.unwrap_err();

    assert!(
        error.contains("titles_missing_invoice has an unknown text"),
        "{error}"
    );
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, DROP_KEY_DOWN).await.unwrap();
    run(&mut tx, POINTER_DOWN).await.unwrap();
    run(&mut tx, &changed).await.unwrap();

    let error = run(&mut tx, POINTER_UP).await.unwrap_err();

    assert!(
        error.contains("titles_missing_invoice has an unknown text"),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_downs_refuse_while_a_title_is_reversed_or_reissued(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let origin = TitleOrigin::Sale(Uuid::now_v7());
    let mut first = stored(&repositories, &kit, origin).await;
    let (mut changes, _) = reversal_changes(&mut first);
    let mut reissue = receivable(&kit, origin);
    reissue.number_after(1).unwrap();
    changes.titles.push(Stored::New(reissue));
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    let mut tx = pool.begin().await.unwrap();

    let error = run(&mut tx, DROP_KEY_DOWN).await.unwrap_err();

    assert!(error.contains("more than one live title"), "{error}");
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "CREATE UNIQUE INDEX titles_origin_key ON finance.titles (origin, origin_id)
           WHERE origin_id IS NOT NULL AND deleted_at IS NULL AND reversed_by_offset_id IS NULL",
    )
    .await
    .unwrap();

    let error = run(&mut tx, POINTER_DOWN).await.unwrap_err();

    assert!(error.contains("reversed or re-issued"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_up_refuses_two_live_titles_of_one_origin(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE_LINKS).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, DROP_KEY_DOWN).await.unwrap();
    run(&mut tx, POINTER_DOWN).await.unwrap();
    run(&mut tx, "DROP INDEX finance.titles_origin_key")
        .await
        .unwrap();
    let kit = Kit::new();
    let category: Uuid = Uuid::now_v7();
    let origin = Uuid::now_v7();
    run(
        &mut tx,
        &format!(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{category}', '{company}', 'Venda de grãos', 'income', now());
             INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                version, created_at)
             SELECT gen_random_uuid(), '{company}', 'receivable', '{buyer}', 'Venda', '{category}',
                    'sale', '{origin}', 0, now()
             FROM generate_series(1, 2);",
            company = kit.company_id,
            buyer = kit.buyer,
        ),
    )
    .await
    .unwrap();

    let error = run(&mut tx, POINTER_UP).await.unwrap_err();

    assert!(error.contains("more than one live title"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn two_reversals_over_the_same_titles_in_opposite_orders_never_deadlock(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;

    for _ in 0..10 {
        let first = stored(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let second = stored(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
        let crossed = |reversed: &Title, touched: &Title| {
            let mut reversed = reversed.clone();
            let (mut changes, _) = reversal_changes(&mut reversed);
            let mut touched = touched.clone();
            touched.describe("Venda de soja revista").unwrap();
            changes.titles.push(Stored::Changed(touched));
            changes
        };
        let one = crossed(&first, &second);
        let other = crossed(&second, &first);
        let left = pg_repositories(&pool);
        let right = pg_repositories(&pool);

        let (a, b) = tokio::join!(
            left.unit_of_work.commit(one),
            right.unit_of_work.commit(other)
        );

        let outcomes = [a, b];
        for outcome in &outcomes {
            assert!(
                matches!(outcome, Ok(true) | Err(RepositoryError::Conflict(_))),
                "{outcome:?}"
            );
        }
        assert!(outcomes.iter().any(|outcome| matches!(outcome, Ok(true))));
    }
}
