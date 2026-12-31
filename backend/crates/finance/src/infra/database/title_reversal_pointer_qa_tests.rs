use chrono::Duration;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, DomainError};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::export::export_company;
use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::offset::{Offset, OffsetRecord, ReversalDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft, title_status};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const DROP_ACTIVE_KEY_UP: &str =
    include_str!("../../../migrations/20270316110000_drop_titles_origin_active_key.up.sql");
const DROP_ACTIVE_KEY_DOWN: &str =
    include_str!("../../../migrations/20270316110000_drop_titles_origin_active_key.down.sql");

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

fn receivable(kit: &Kit, origin: TitleOrigin, amounts: &[i64]) -> Title {
    Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de soja",
        category_id: kit.income().id(),
        origin,
        installments: amounts
            .iter()
            .enumerate()
            .map(|(index, amount)| InstallmentDraft {
                due_on: today() + Duration::days(10 * (index as i64 + 1)),
                amount: *amount,
            })
            .collect(),
    })
    .unwrap()
}

async fn stored(
    repositories: &Repositories,
    kit: &Kit,
    origin: TitleOrigin,
    amounts: &[i64],
) -> Title {
    let title = receivable(kit, origin, amounts);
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

fn draft(amount: Option<i64>) -> ReversalDraft {
    ReversalDraft {
        settled_on: today(),
        reason: ReversalReason::SaleCanceled,
        month_closed: false,
        created_by: None,
        sale_id: None,
        amount,
        due_on: None,
    }
}

fn reversal_changes(title: &mut Title, amount: Option<i64>) -> (Changes, Offset) {
    let planned = title.reverse(draft(amount)).unwrap();
    let mut changes = audited();
    changes.titles.push(Stored::Changed(title.clone()));
    changes.offsets.push(Stored::New(planned.offset.clone()));
    changes
        .settlements
        .extend(planned.settlements.into_iter().map(Stored::New));
    (changes, planned.offset)
}

async fn reversed(repositories: &Repositories, kit: &Kit, origin: TitleOrigin) -> (Title, Offset) {
    let mut title = stored(repositories, kit, origin, &[600, 400]).await;
    let (changes, offset) = reversal_changes(&mut title, None);
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    (find(repositories, kit, title.id()).await, offset)
}

fn raw_title(kit: &Kit, origin: &str, origin_id: Option<Uuid>, seq: i16) -> String {
    let origin_id = origin_id.map_or("NULL".to_string(), |id| format!("'{id}'"));
    format!(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
            version, created_at, origin_seq)
         VALUES (gen_random_uuid(), '{}', 'receivable', '{}', 'Venda', '{}', '{origin}',
                 {origin_id}, 0, now(), {seq})",
        kit.company_id,
        kit.buyer,
        kit.income().id()
    )
}

#[sqlx::test(migrations = false)]
async fn the_old_origin_key_is_gone_and_the_new_indexes_and_columns_exist(pool: PgPool) {
    migrate(&pool).await;

    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname FROM pg_indexes WHERE schemaname = 'finance' AND tablename = 'titles'
           AND indexname LIKE 'titles_origin%' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let seq: (String, String, Option<String>) = sqlx::query_as(
        "SELECT data_type, is_nullable, column_default FROM information_schema.columns
          WHERE table_schema = 'finance' AND table_name = 'titles' AND column_name = 'origin_seq'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(indexes, ["titles_origin_live_key", "titles_origin_seq_key"]);
    assert_eq!(seq, ("smallint".into(), "NO".into(), Some("1".to_string())));
}

#[sqlx::test(migrations = false)]
async fn the_history_number_of_an_origin_is_unique_even_when_the_first_title_is_reversed(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let origin = Uuid::now_v7();
    reversed(&repositories, &kit, TitleOrigin::Sale(origin)).await;
    let mut tx = pool.begin().await.unwrap();

    let same_seq = run(&mut tx, &raw_title(&kit, "sale", Some(origin), 1))
        .await
        .unwrap_err();
    drop(tx);
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &raw_title(&kit, "sale", Some(origin), 2))
        .await
        .unwrap();
    let second_active = run(&mut tx, &raw_title(&kit, "sale", Some(origin), 3))
        .await
        .unwrap_err();

    assert!(same_seq.contains("titles_origin_seq_key"), "{same_seq}");
    assert!(
        second_active.contains("titles_origin_live_key"),
        "{second_active}"
    );
}

#[sqlx::test(migrations = false)]
async fn only_the_months_guides_may_have_two_live_bills(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    seeded(&pool, &kit).await;
    let month = Uuid::now_v7();
    let guide = |seq| raw_title(&kit, "monthly_withholding", Some(month), seq);
    for origin in ["sale", "sale_allocation", "withdrawal", "purchase"] {
        let id = Uuid::now_v7();
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &raw_title(&kit, origin, Some(id), 1))
            .await
            .unwrap();
        let second = run(&mut tx, &raw_title(&kit, origin, Some(id), 2))
            .await
            .unwrap_err();
        assert!(second.contains("titles_origin_live_key"), "{second}");
    }
    for (refused, reason) in [
        (guide(2), "titles_origin_seq_key"),
        (DROP_ACTIVE_KEY_DOWN.to_string(), "more than one live title"),
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &guide(1)).await.unwrap();
        run(&mut tx, &guide(2)).await.unwrap();

        let error = run(&mut tx, &refused).await.unwrap_err();

        assert!(error.contains(reason), "{error}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_old_protection_only_goes_once_the_new_one_is_there(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, "20270313130000").await;
    let mut tx = pool.begin().await.unwrap();

    let alone = run(&mut tx, DROP_ACTIVE_KEY_UP).await.unwrap_err();

    assert!(
        alone.contains("titles_origin_live_key is missing"),
        "{alone}"
    );
    drop(tx);
    reapply_after(&pool, "20270313130000").await;
}

#[sqlx::test(migrations = false)]
async fn a_removed_title_frees_its_origin_and_other_origins_never_collide(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    seeded(&pool, &kit).await;
    let origin = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &raw_title(&kit, "sale", Some(origin), 1))
        .await
        .unwrap();
    run(
        &mut tx,
        &format!("UPDATE finance.titles SET deleted_at = now() WHERE origin_id = '{origin}'"),
    )
    .await
    .unwrap();

    run(&mut tx, &raw_title(&kit, "sale", Some(origin), 1))
        .await
        .unwrap();
    run(
        &mut tx,
        &raw_title(&kit, "sale_allocation", Some(origin), 1),
    )
    .await
    .unwrap();
    for _ in 0..3 {
        run(&mut tx, &raw_title(&kit, "manual", None, 1))
            .await
            .unwrap();
    }
    let error = run(&mut tx, &raw_title(&kit, "sale", Some(origin), 1))
        .await
        .unwrap_err();

    assert!(
        error.contains("titles_origin_live_key") || error.contains("titles_origin_seq_key"),
        "{error}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_full_reversal_reads_back_retired_with_its_offset_and_reason_code(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;

    let (title, offset) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;

    assert_eq!(title.reversed_by_offset_id(), Some(offset.id()));
    assert_eq!(title_status(&title, 0, 0), "reversed");
    assert_eq!(title.open_amount(), 0);
    let stored = repositories
        .settlements
        .offset(kit.company_id, offset.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.purpose(), OffsetPurpose::Reversal);
    assert_eq!(stored.reason_code(), Some(ReversalReason::SaleCanceled));
    assert_eq!(stored.amount(), 1_000);
    assert_eq!(stored.reason(), Some("Venda cancelada"));
}

#[sqlx::test(migrations = false)]
async fn a_partial_fixation_reversal_commits_and_leaves_the_title_active(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let mut title = stored(
        &repositories,
        &kit,
        TitleOrigin::Fixation(Uuid::now_v7()),
        &[1_000],
    )
    .await;
    let (changes, offset) = reversal_changes(&mut title, Some(300));

    assert!(repositories.unit_of_work.commit(changes).await.unwrap());

    let found = find(&repositories, &kit, title.id()).await;
    assert_eq!(found.reversed_by_offset_id(), None);
    assert_eq!(found.open_amount(), 700);
    let pointer: Option<Uuid> =
        sqlx::query_scalar("SELECT reversed_by_offset_id FROM finance.titles WHERE id = $1")
            .bind(title.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(pointer, None);
    let amount: i64 = sqlx::query_scalar("SELECT amount FROM finance.offsets WHERE id = $1")
        .bind(offset.id())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(amount, 300);
}

#[sqlx::test(migrations = false)]
async fn a_reversed_titles_installments_cannot_grow_or_be_added(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let (title, _) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let statements = [
        format!(
            "UPDATE finance.installments SET amount = amount + 1 WHERE title_id = '{}' AND number = 1",
            title.id()
        ),
        format!(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             SELECT title_id, company_id, 3, due_on, 50, 0 FROM finance.installments
              WHERE title_id = '{}' AND number = 1",
            title.id()
        ),
    ];

    for statement in statements {
        let mut tx = pool.begin().await.unwrap();
        let outcome = match run(&mut tx, &statement).await {
            Ok(()) => tx.commit().await.map_err(|error| error.to_string()),
            Err(error) => Err(error),
        };

        let error = outcome.unwrap_err();

        assert!(
            error.contains("must stay fully settled") || error.contains("not fully reversed"),
            "{statement}: {error}"
        );
    }
}

async fn delete_installments_of_a_reversed_title(pool: PgPool, only_the_second: bool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let (title, _) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;
    let filter = if only_the_second {
        " AND number = 2"
    } else {
        ""
    };
    let statement = format!(
        "DELETE FROM finance.installments WHERE title_id = '{}'{filter}",
        title.id()
    );
    let mut tx = pool.begin().await.unwrap();

    let outcome = match run(&mut tx, &statement).await {
        Ok(()) => tx.commit().await.map_err(|error| error.to_string()),
        Err(error) => Err(error),
    };

    assert!(outcome.is_err(), "{statement}");
}

#[sqlx::test(migrations = false)]
async fn a_reversed_title_never_loses_all_its_installments(pool: PgPool) {
    delete_installments_of_a_reversed_title(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_reversed_title_never_loses_one_installment(pool: PgPool) {
    delete_installments_of_a_reversed_title(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn the_compensacoes_export_labels_a_reversal_and_carries_its_reason(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let repositories = seeded(&pool, &kit).await;
    let (_, offset) = reversed(&repositories, &kit, TitleOrigin::Sale(Uuid::now_v7())).await;

    let files = export_company(&pool, kit.company_id).await.unwrap();

    let (_, bytes) = files
        .into_iter()
        .map(|entry| entry.into_parts())
        .find(|(path, _)| path == "financeiro/compensacoes.csv")
        .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let line = text
        .split("\r\n")
        .find(|line| line.starts_with(&offset.id().to_string()))
        .unwrap_or_else(|| panic!("{text}"));
    let columns: Vec<&str> = line.split(';').collect();
    assert_eq!(columns[7], "Estorno");
    assert_eq!(columns[8], "Venda cancelada");
    assert_eq!(columns[12], "sale_canceled");
}

fn plain(kit: &Kit, purpose: OffsetPurpose) -> OffsetRecord {
    OffsetRecord {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        purpose,
        contract_id: None,
        sale_id: None,
        amount: 100,
        settled_on: today(),
        created_at: chrono::Utc::now(),
        deleted_at: None,
        reason: Some("Cliente quitou por fora".to_string()),
        created_by: Some(Uuid::now_v7()),
        reversed_by: None,
        reversal_reason: None,
        intercompany_settlement_id: None,
        reason_code: None,
        purchase_id: None,
    }
}

#[test]
fn an_offset_has_a_reason_code_only_when_it_is_a_reversal() {
    let kit = Kit::new();
    let mut not_charged = plain(&kit, OffsetPurpose::NotCharged);
    not_charged.reason_code = Some(ReversalReason::SaleCanceled);
    let mut reversal = plain(&kit, OffsetPurpose::Reversal);
    reversal.reason = Some("Venda cancelada".to_string());

    assert!(matches!(
        Offset::restore(not_charged),
        Err(DomainError::Invalid {
            field: "reason_code",
            ..
        })
    ));
    assert!(matches!(
        Offset::restore(reversal),
        Err(DomainError::Invalid {
            field: "reason_code",
            ..
        })
    ));
}

#[test]
fn a_stored_reversal_never_has_a_contract_and_may_keep_its_sale() {
    let kit = Kit::new();
    let mut with_contract = plain(&kit, OffsetPurpose::Reversal);
    with_contract.reason_code = Some(ReversalReason::SaleCanceled);
    with_contract.contract_id = Some(Uuid::now_v7());
    let mut with_sale = plain(&kit, OffsetPurpose::Reversal);
    with_sale.reason_code = Some(ReversalReason::AllocationEnded);
    with_sale.sale_id = Some(Uuid::now_v7());

    assert!(Offset::restore(with_contract).is_err());
    assert_eq!(
        Offset::restore(with_sale).unwrap().purpose(),
        OffsetPurpose::Reversal
    );
}

#[test]
fn a_removed_title_is_not_reversed() {
    let kit = Kit::new();
    let mut title = receivable(&kit, TitleOrigin::Sale(Uuid::now_v7()), &[500]);
    title.remove();

    let result = title.reverse(draft(None));

    assert!(matches!(
        result,
        Err(DomainError::Rule {
            code: "title_removed",
            ..
        })
    ));
    assert!(!title.is_reversed());
}

#[test]
fn a_partial_fixation_reversal_refuses_zero_negative_and_more_than_what_is_open() {
    let kit = Kit::new();
    let mut title = receivable(&kit, TitleOrigin::Fixation(Uuid::now_v7()), &[1_000]);
    title.settle(1, 400).unwrap();

    for amount in [0, -5, 601] {
        let result = title.reverse(draft(Some(amount)));

        assert!(
            matches!(
                result,
                Err(DomainError::Invalid {
                    field: "amount",
                    ..
                })
            ),
            "{amount}"
        );
    }
    let planned = title.reverse(draft(Some(600))).unwrap();
    assert_eq!(planned.offset.amount(), 600);
    assert_eq!(title.open_amount(), 0);
    assert!(!title.is_reversed());
}

#[test]
fn a_full_reversal_settles_each_installment_for_its_whole_amount_on_the_reversal_date() {
    let kit = Kit::new();
    let mut title = receivable(
        &kit,
        TitleOrigin::SaleAllocation(Uuid::now_v7()),
        &[600, 400],
    );
    let sale = Uuid::now_v7();
    let mut reversal = draft(None);
    reversal.sale_id = Some(sale);
    reversal.created_by = Some(Uuid::now_v7());

    let planned = title.reverse(reversal).unwrap();

    let parts: Vec<(i16, i64)> = planned
        .settlements
        .iter()
        .map(|settlement| (settlement.installment_number(), settlement.amount()))
        .collect();
    assert_eq!(parts, [(1, 600), (2, 400)]);
    assert!(planned.settlements.iter().all(|settlement| {
        settlement.offset_id() == Some(planned.offset.id())
            && settlement.settled_on() == today()
            && settlement.title_id() == title.id()
    }));
    assert_eq!(planned.offset.sale_id(), Some(sale));
    assert!(planned.offset.created_by().is_some());
}

#[test]
fn a_payable_fixation_title_is_not_reversed() {
    let kit = Kit::new();
    let mut payable = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.buyer),
        description: "Fixação",
        category_id: kit.income().id(),
        origin: TitleOrigin::Fixation(Uuid::now_v7()),
        installments: vec![InstallmentDraft {
            due_on: today() + Duration::days(5),
            amount: 500,
        }],
    })
    .unwrap();

    let result = payable.reverse(draft(Some(100)));

    assert!(matches!(
        result,
        Err(DomainError::Invalid {
            field: "origin",
            ..
        })
    ));
}
