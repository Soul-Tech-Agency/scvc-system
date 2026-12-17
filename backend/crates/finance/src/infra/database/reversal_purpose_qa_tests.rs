use chrono::Duration;
use shared_kernel::Caller;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const GUARD: &str = "SELECT finance.assert_offsets_checks_known();";
const BASE_CODES: [&str; 6] = [
    "ticket_reversed",
    "allocation_ended",
    "sale_canceled",
    "buyer_changed",
    "remainder_repriced",
    "fixation_released",
];
const ALL_CODES: [&str; 11] = [
    "ticket_reversed",
    "allocation_ended",
    "sale_canceled",
    "buyer_changed",
    "remainder_repriced",
    "fixation_released",
    "commission_reversed",
    "grain_debt_charge_reversed",
    "service_ticket_reverted",
    "withholding_left_month",
    "contract_changed",
];

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql.to_string()))
        .execute(&mut *conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn title(pool: &PgPool, kit: &Kit) -> Title {
    let repositories = pg_repositories(pool);
    let category = kit.income();
    let audited = || {
        Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ))
    };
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
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de soja",
        category_id: category.id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: today() + Duration::days(10),
            amount: 900,
        }],
    })
    .unwrap();
    let mut second = audited();
    second.titles.push(Stored::New(title.clone()));
    assert!(repositories.unit_of_work.commit(second).await.unwrap());
    title
}

async fn offset(conn: &mut PgConnection, company: Uuid, purpose: &str, amount: i64) -> Uuid {
    let id = Uuid::now_v7();
    let sql = if purpose == "reversal" {
        format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
             VALUES ('{id}', '{company}', {amount}, '2026-12-16', now(), 'reversal',
                     'Venda cancelada', 'sale_canceled')"
        )
    } else {
        format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
             VALUES ('{id}', '{company}', {amount}, '2026-12-16', now(), 'not_charged',
                     'Cliente quitou por fora', '{company}')"
        )
    };
    run(conn, &sql).await.unwrap();
    id
}

async fn settlement(
    conn: &mut PgConnection,
    company: Uuid,
    title_id: Uuid,
    offset_id: Option<Uuid>,
    amount: i64,
) -> Result<Uuid, String> {
    let id = Uuid::now_v7();
    let (kind, account, link) = match offset_id {
        Some(offset_id) => ("offset", "NULL".to_string(), format!("'{offset_id}'")),
        None => {
            let account = Uuid::now_v7();
            run(
                conn,
                &format!(
                    "INSERT INTO finance.accounts
                       (id, company_id, name, kind, opening_balance, opening_on, created_at)
                     VALUES ('{account}', '{company}', 'Caixa {account}', 'cash', 0,
                             '2026-01-01', now())"
                ),
            )
            .await?;
            ("payment", format!("'{account}'"), "NULL".to_string())
        }
    };
    run(
        conn,
        &format!(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, offset_id, account_id)
             VALUES ('{id}', '{company}', '{title_id}', 1, {amount}, 0, 0, '2026-12-16', now(),
                     '{kind}', {link}, {account})"
        ),
    )
    .await?;
    Ok(id)
}

async fn committed_reversal(pool: &PgPool, kit: &Kit, title: &Title, amount: i64) -> (Uuid, Uuid) {
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "reversal", amount).await;
    let settled = settlement(&mut tx, kit.company_id, title.id(), Some(id), amount)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    (id, settled)
}

fn purging(company_id: Uuid) -> String {
    format!("SELECT set_config('finance.purging_company', '{company_id}:' || txid_current(), true)")
}

fn reason_code_check(codes: &[&str]) -> String {
    let list: Vec<String> = codes.iter().map(|code| format!("'{code}'")).collect();
    format!(
        "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
           ADD CONSTRAINT offsets_reason_code_check
             CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ({}))) NOT VALID",
        list.join(", ")
    )
}

async fn guard_after(pool: &PgPool, replace: &str) -> Result<(), String> {
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, replace).await.unwrap();
    run(&mut tx, GUARD).await
}

#[sqlx::test(migrations = false)]
async fn the_guard_accepts_every_subset_of_the_known_codes_that_has_the_base_codes(pool: PgPool) {
    migrate(&pool).await;

    for size in BASE_CODES.len()..=ALL_CODES.len() {
        let mut shuffled: Vec<&str> = ALL_CODES[..size].to_vec();
        shuffled.reverse();
        guard_after(&pool, &reason_code_check(&shuffled))
            .await
            .unwrap_or_else(|error| panic!("{shuffled:?}: {error}"));
    }
    let mut only_extras: Vec<&str> = BASE_CODES.to_vec();
    only_extras.extend(["withholding_left_month", "contract_changed"]);
    guard_after(&pool, &reason_code_check(&only_extras))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_each_missing_base_code(pool: PgPool) {
    migrate(&pool).await;

    for missing in BASE_CODES {
        let codes: Vec<&str> = ALL_CODES
            .into_iter()
            .filter(|code| *code != missing)
            .collect();

        let error = guard_after(&pool, &reason_code_check(&codes))
            .await
            .unwrap_err();

        assert!(
            error.contains("unknown reason code set"),
            "{missing}: {error}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_edge_texts_of_the_reason_codes(pool: PgPool) {
    migrate(&pool).await;
    let base = BASE_CODES.join("', '");
    let cases = [
        ("upper case code", format!("'{base}', 'Contract_Changed'")),
        ("digit in code", format!("'{base}', 'contract_changed2'")),
        ("space in code", format!("'{base}', 'contract changed'")),
        ("empty code", format!("'{base}', ''")),
        (
            "duplicate code",
            format!("'{base}', 'commission_reversed', 'commission_reversed'"),
        ),
        (
            "code of another purpose",
            format!("'{base}', 'creditor_forgave'"),
        ),
        ("injected quote", format!("'{base}', 'a''b'")),
    ];

    for (name, list) in cases {
        let statement = format!(
            "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check,
               ADD CONSTRAINT offsets_reason_code_check
                 CHECK (reason_code IS NULL OR (purpose = 'reversal' AND reason_code IN ({list}))) NOT VALID"
        );

        let result = guard_after(&pool, &statement).await;

        assert!(result.is_err(), "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_accepts_the_reason_codes_check_not_valid_and_validated(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &reason_code_check(&ALL_CODES)).await.unwrap();
    run(&mut tx, GUARD).await.unwrap();

    run(
        &mut tx,
        "ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_reason_code_check",
    )
    .await
    .unwrap();

    run(&mut tx, GUARD).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_a_purpose_list_that_names_an_unknown_or_drops_a_base_purpose(
    pool: PgPool,
) {
    migrate(&pool).await;
    let lists = [
        "'barter', 'encontro', 'reversal', 'waiver'",
        "'barter', 'reversal'",
        "'encontro', 'reversal'",
        "'barter', 'encontro', 'Reversal'",
    ];

    for list in lists {
        let statement = format!(
            "ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
               ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN ({list})) NOT VALID"
        );

        let result = guard_after(&pool, &statement).await;

        assert!(result.is_err(), "{list}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_guard_refuses_an_unknown_check_added_to_offsets(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    run(
        &mut tx,
        "ALTER TABLE finance.offsets ADD CONSTRAINT offsets_extra CHECK (amount < 1000000)",
    )
    .await
    .unwrap();

    let error = run(&mut tx, GUARD).await.unwrap_err();

    assert!(error.contains("unknown checks"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn a_reversal_with_a_settlement_split_in_two_that_adds_up_commits(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "reversal", 500).await;
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 300)
        .await
        .unwrap();
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 200)
        .await
        .unwrap();

    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversal_settled_above_its_amount_is_refused_at_commit_with_a_check_violation(
    pool: PgPool,
) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "reversal", 500).await;
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 600)
        .await
        .unwrap();

    let error = tx.commit().await.unwrap_err();

    let code = error
        .as_database_error()
        .and_then(|database| database.code().map(|code| code.to_string()));
    assert_eq!(code.as_deref(), Some("23514"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_sum_is_checked_at_commit_not_at_each_insert(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "reversal", 500).await;
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 100)
        .await
        .unwrap();
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 400)
        .await
        .unwrap();
    run(&mut tx, "SET CONSTRAINTS ALL IMMEDIATE").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_sum_rule_does_not_touch_other_purposes_or_settlements_without_an_offset(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "not_charged", 300).await;
    settlement(&mut tx, kit.company_id, title.id(), Some(id), 100)
        .await
        .unwrap();
    settlement(&mut tx, kit.company_id, title.id(), None, 50)
        .await
        .unwrap();

    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversal_offset_alone_is_deleted_only_by_the_purge_of_its_company(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let mut conn = pool.acquire().await.unwrap();
    let id = offset(&mut conn, kit.company_id, "reversal", 500).await;
    let delete = format!("DELETE FROM finance.offsets WHERE id = '{id}'");
    drop(conn);

    for setting in [String::new(), purging(Uuid::now_v7())] {
        let mut tx = pool.begin().await.unwrap();
        if !setting.is_empty() {
            run(&mut tx, &setting).await.unwrap();
        }

        let error = run(&mut tx, &delete).await.unwrap_err();

        assert!(
            error.contains("DELETE of a reversal is not allowed"),
            "{error}"
        );
    }
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &purging(kit.company_id)).await.unwrap();
    run(&mut tx, &delete).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_reversal_settlement_alone_is_deleted_only_by_the_purge_of_its_company(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (_, settled) = committed_reversal(&pool, &kit, &title, 500).await;
    let delete = format!("DELETE FROM finance.settlements WHERE id = '{settled}'");

    for setting in [String::new(), purging(Uuid::now_v7())] {
        let mut tx = pool.begin().await.unwrap();
        if !setting.is_empty() {
            run(&mut tx, &setting).await.unwrap();
        }

        let error = run(&mut tx, &delete).await.unwrap_err();

        assert!(
            error.contains("DELETE of a reversal is not allowed"),
            "{error}"
        );
    }
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &purging(kit.company_id)).await.unwrap();
    run(&mut tx, &delete).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_offset_of_another_purpose_is_still_updated_and_deleted_freely(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let mut tx = pool.begin().await.unwrap();
    let id = offset(&mut tx, kit.company_id, "not_charged", 300).await;

    run(
        &mut tx,
        &format!("UPDATE finance.offsets SET settled_on = '2026-12-17' WHERE id = '{id}'"),
    )
    .await
    .unwrap();
    run(
        &mut tx,
        &format!("DELETE FROM finance.offsets WHERE id = '{id}'"),
    )
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn truncating_a_parent_table_with_cascade_is_refused_while_the_triggers_exist(pool: PgPool) {
    migrate(&pool).await;
    let mut tx = pool.begin().await.unwrap();

    let error = run(&mut tx, "TRUNCATE finance.titles CASCADE")
        .await
        .unwrap_err();

    assert!(error.contains("TRUNCATE is not allowed"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn the_purge_of_one_company_keeps_the_settlements_and_titles_of_the_other(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let other = Kit::new();
    let title_a = title(&pool, &kit).await;
    let title_b = title(&pool, &other).await;
    committed_reversal(&pool, &kit, &title_a, 500).await;
    let (kept_offset, kept_settlement) = committed_reversal(&pool, &other, &title_b, 700).await;
    let repository = PgCompanyDataRepository::new(pool.clone());
    let entry = InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber: "finance.CompanyPurged",
    };
    let action = ActionPerformed::new(
        &Caller::system(None),
        "finance.company.purge",
        "company",
        kit.company_id,
    );

    assert!(
        repository
            .purge(kit.company_id, &action, &entry)
            .await
            .unwrap()
    );
    assert!(
        !repository
            .purge(kit.company_id, &action, &entry)
            .await
            .unwrap()
    );

    let remaining: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.settlements")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, vec![kept_settlement]);
    let offsets: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.offsets")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(offsets, vec![kept_offset]);
}

#[sqlx::test(migrations = false)]
#[ignore = "expected failure until the C1 fix: a reversal with no settlement is never checked"]
async fn c1_a_reversal_offset_with_no_settlement_is_refused_at_commit(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let mut tx = pool.begin().await.unwrap();
    offset(&mut tx, kit.company_id, "reversal", 500).await;

    let result = tx.commit().await;

    assert!(
        result.is_err(),
        "a reversal without settlements was committed"
    );
}

#[sqlx::test(migrations = false)]
#[ignore = "expected failure until the C2 fix: re-pointing a settlement onto a reversal escapes the guard and the sum"]
async fn c2_a_plain_settlement_cannot_be_re_pointed_onto_a_reversal(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (reversal, _) = committed_reversal(&pool, &kit, &title, 500).await;
    let mut tx = pool.begin().await.unwrap();
    let plain = settlement(&mut tx, kit.company_id, title.id(), None, 50)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    let updated = run(
        &mut tx,
        &format!(
            "UPDATE finance.settlements SET offset_id = '{reversal}', kind = 'offset', account_id = NULL WHERE id = '{plain}'"
        ),
    )
    .await;
    let outcome = match updated {
        Ok(()) => tx.commit().await.map_err(|error| error.to_string()),
        Err(error) => Err(error),
    };

    assert!(
        outcome.is_err(),
        "the settlement was re-pointed onto a reversal"
    );
}

#[sqlx::test(migrations = false)]
#[ignore = "expected failure until the C2 fix: re-pointing a settlement onto a reversal escapes the guard and the sum"]
async fn c2_a_settlement_of_another_offset_cannot_be_re_pointed_onto_a_reversal(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (reversal, _) = committed_reversal(&pool, &kit, &title, 500).await;
    let mut tx = pool.begin().await.unwrap();
    let other_offset = offset(&mut tx, kit.company_id, "not_charged", 50).await;
    let moved = settlement(&mut tx, kit.company_id, title.id(), Some(other_offset), 50)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    let updated = run(
        &mut tx,
        &format!("UPDATE finance.settlements SET offset_id = '{reversal}' WHERE id = '{moved}'"),
    )
    .await;
    let outcome = match updated {
        Ok(()) => tx.commit().await.map_err(|error| error.to_string()),
        Err(error) => Err(error),
    };

    assert!(
        outcome.is_err(),
        "the settlement was re-pointed onto a reversal"
    );
}

#[sqlx::test(migrations = false)]
async fn a_settlement_re_pointed_away_from_a_reversal_is_refused(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let title = title(&pool, &kit).await;
    let (_, settled) = committed_reversal(&pool, &kit, &title, 500).await;
    let mut tx = pool.begin().await.unwrap();
    let other_offset = offset(&mut tx, kit.company_id, "not_charged", 500).await;

    let error = run(
        &mut tx,
        &format!(
            "UPDATE finance.settlements SET offset_id = '{other_offset}' WHERE id = '{settled}'"
        ),
    )
    .await
    .unwrap_err();

    assert!(
        error.contains("UPDATE of a reversal is not allowed"),
        "{error}"
    );
}
