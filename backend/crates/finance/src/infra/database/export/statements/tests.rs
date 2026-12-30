use chrono::NaiveDate;
use shared_kernel::export::ExportEntry;
use sqlx::PgPool;
use uuid::Uuid;

use super::{export_statements_page, file_path};
use crate::infra::database::export::export_company;
use crate::infra::database::testing::migrate;

const BOM: &str = "\u{feff}";
const STATEMENTS_HEADER: &str = "Id;Id da conta;Mês;Formato;Início do período;Fim do período;Saldo do banco;Data do saldo do banco;Saldo informado;Informado por;Informado em;Linhas no arquivo;Enviado por;Enviado em;Guardar até;SHA-256;Tamanho em bytes;Caminho no arquivo";
const LINES_HEADER: &str = "Id;Id do extrato;Posição;Data;Valor;Identificador do banco;Histórico";
const MATCHES_HEADER: &str = "Id da conciliação;Id do extrato;Id da conta;Mês;Lado;Id da linha ou do lançamento;Conciliada por;Conciliada em";
const ACCOUNT_CLOSES_HEADER: &str = "Id;Id da conta;Mês;Fechada por;Fechada em;Saldo do sistema;Saldo comparado;Origem do saldo comparado;Id do extrato;SHA-256 do extrato;Linhas conciliadas;Reaberta por;Reaberta em;Motivo da reabertura;Causa da reabertura";
const MONTH_CLOSES_HEADER: &str = "Id;Mês;Fechado por;Fechado em;Causa do fechamento;Reaberto por;Reaberto em;Motivo da reabertura;Causa da reabertura";
const MONTH_MARKS_HEADER: &str =
    "Id;Id do fechamento;Mês;Id da nota;Número da nota;Cancelada na SEFAZ em";

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn csv(header: &str, rows: &[String]) -> String {
    let mut lines = vec![header.to_string()];
    lines.extend(rows.iter().cloned());
    format!("{BOM}{}\r\n", lines.join("\r\n"))
}

fn text(entries: &[ExportEntry], path: &str) -> String {
    let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

struct Company {
    id: Uuid,
    account_id: Uuid,
    uploader: Uuid,
    owner: Uuid,
}

async fn company(pool: &PgPool) -> Company {
    let company = Company {
        id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        uploader: Uuid::now_v7(),
        owner: Uuid::now_v7(),
    };
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Sicredi', 'cash', 0, DATE '2026-01-01', now())",
    )
    .bind(company.account_id)
    .bind(company.id)
    .execute(pool)
    .await
    .unwrap();
    company
}

async fn statement(pool: &PgPool, company: &Company, month: NaiveDate, content: &[u8]) -> Uuid {
    let file_id = Uuid::now_v7();
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(file_id)
    .bind(company.id)
    .bind(content)
    .bind(vec![0xabu8; 32])
    .bind(i32::try_from(content.len()).unwrap())
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.bank_statements
           (id, company_id, account_id, month, format, file_id, period_start, period_end,
            ledger_balance, ledger_balance_on, line_count_file, uploaded_by, uploaded_at,
            retain_until)
         VALUES ($1, $2, $3, $4, 'ofx', $5, $4, ($4 + INTERVAL '1 month' - INTERVAL '1 day')::date,
                 -12345, ($4 + INTERVAL '1 month' - INTERVAL '1 day')::date, 3, $6,
                 TIMESTAMPTZ '2026-09-02 13:30:00Z', DATE '2031-12-31')",
    )
    .bind(id)
    .bind(company.id)
    .bind(company.account_id)
    .bind(month)
    .bind(file_id)
    .bind(company.uploader)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn line(pool: &PgPool, company: &Company, statement_id: Uuid, memo: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statement_lines
           (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
         VALUES ($1, $2, $3, 4, DATE '2026-08-05', -4700, 'FIT-90000000017', $4)",
    )
    .bind(id)
    .bind(company.id)
    .bind(statement_id)
    .bind(memo)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test(migrations = false)]
async fn exports_the_statements_with_their_file_path_hash_and_balances(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let id = statement(&pool, &company, day("2026-08-01"), b"OFXHEADER:100").await;

    let files = export_company(&pool, company.id).await.unwrap();

    assert_eq!(
        text(&files, "financeiro/extratos.csv"),
        csv(
            STATEMENTS_HEADER,
            &[format!(
                "{id};{};08/2026;OFX;01/08/2026;31/08/2026;-123,45;31/08/2026;;;;3;{};02/09/2026 10:30;31/12/2031;{};13;financeiro/extratos/{id}.ofx",
                company.account_id,
                company.uploader,
                "ab".repeat(32)
            )]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_lines_with_their_memos_through_the_formula_guard(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let statement_id = statement(&pool, &company, day("2026-08-01"), b"OFX").await;
    let plain = line(&pool, &company, statement_id, "PIX JOAO DA SILVA").await;
    let formula = line(&pool, &company, statement_id, "=HYPERLINK(\"x\")").await;

    let files = export_company(&pool, company.id).await.unwrap();

    assert_eq!(
        text(&files, "financeiro/linhas_dos_extratos.csv"),
        csv(
            LINES_HEADER,
            &[
                format!(
                    "{plain};{statement_id};4;05/08/2026;-47,00;FIT-90000000017;PIX JOAO DA SILVA"
                ),
                format!(
                    "{formula};{statement_id};4;05/08/2026;-47,00;FIT-90000000017;\"'=HYPERLINK(\"\"x\"\")\""
                ),
            ]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_each_side_of_a_manual_match(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let statement_id = statement(&pool, &company, day("2026-08-01"), b"OFX").await;
    let line_id = line(&pool, &company, statement_id, "TARIFA").await;
    let match_id = Uuid::now_v7();
    let transaction_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.statement_matches
           (id, company_id, statement_id, account_id, month, created_by, created_at)
         VALUES ($1, $2, $3, $4, DATE '2026-08-01', $5, TIMESTAMPTZ '2026-09-03 12:00:00Z')",
    )
    .bind(match_id)
    .bind(company.id)
    .bind(statement_id)
    .bind(company.account_id)
    .bind(company.owner)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
         VALUES ($1, $2, $3)",
    )
    .bind(match_id)
    .bind(line_id)
    .bind(company.id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_match_transactions (match_id, transaction_id, company_id)
         VALUES ($1, $2, $3)",
    )
    .bind(match_id)
    .bind(transaction_id)
    .bind(company.id)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    let side = |label: &str, item: Uuid| {
        (
            item,
            format!(
                "{match_id};{statement_id};{};08/2026;{label};{item};{};03/09/2026 09:00",
                company.account_id, company.owner
            ),
        )
    };
    let mut rows = vec![side("Extrato", line_id), side("Sistema", transaction_id)];
    rows.sort_by_key(|(item, _)| *item);
    let rows: Vec<String> = rows.into_iter().map(|(_, row)| row).collect();
    assert_eq!(
        text(&files, "financeiro/conciliacoes.csv"),
        csv(MATCHES_HEADER, &rows)
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_account_closes_with_their_reopen_reasons(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let statement_id = statement(&pool, &company, day("2026-08-01"), b"OFX").await;
    let reopened = Uuid::now_v7();
    let live = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, statement_id, statement_sha256, matched_lines,
            reopened_by, reopened_at, reopen_reason, reopen_cause)
         VALUES ($1, $2, $3, DATE '2026-08-01', $4, TIMESTAMPTZ '2026-09-04 12:00:00Z', -12345,
                 -12345, 'ledger', $5, $6, 1, $4, TIMESTAMPTZ '2026-09-05 12:00:00Z',
                 '=Chegou uma nota atrasada', 'account'),
                ($7, $2, $3, DATE '2026-08-01', $4, TIMESTAMPTZ '2026-09-06 12:00:00Z', 500,
                 500, 'counted', NULL, NULL, 0, NULL, NULL, NULL, NULL)",
    )
    .bind(reopened)
    .bind(company.id)
    .bind(company.account_id)
    .bind(company.owner)
    .bind(statement_id)
    .bind(vec![0xcdu8; 32])
    .bind(live)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    assert_eq!(
        text(&files, "financeiro/fechamentos_das_contas.csv"),
        csv(
            ACCOUNT_CLOSES_HEADER,
            &[
                format!(
                    "{reopened};{account};08/2026;{owner};04/09/2026 09:00;-123,45;-123,45;Saldo do extrato;{statement_id};{hash};1;{owner};05/09/2026 09:00;'=Chegou uma nota atrasada;Reabertura da conta",
                    account = company.account_id,
                    owner = company.owner,
                    hash = "cd".repeat(32)
                ),
                format!(
                    "{live};{account};08/2026;{owner};06/09/2026 09:00;5,00;5,00;Saldo contado;;;0;;;;",
                    account = company.account_id,
                    owner = company.owner
                ),
            ]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_month_closes_with_their_reopen_reasons(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let reopened = Uuid::now_v7();
    let live = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause, reopened_by, reopened_at,
            reopen_reason, reopen_cause)
         VALUES ($1, $2, DATE '2026-08-01', $3, TIMESTAMPTZ '2026-09-04 12:00:00Z', 'last_account',
                 $3, TIMESTAMPTZ '2026-09-05 12:00:00Z', 'Nota de agosto chegou depois',
                 'month_reopen'),
                ($4, $2, DATE '2026-08-01', $3, TIMESTAMPTZ '2026-09-06 12:00:00Z', 'manual',
                 NULL, NULL, NULL, NULL)",
    )
    .bind(reopened)
    .bind(company.id)
    .bind(company.owner)
    .bind(live)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    assert_eq!(
        text(&files, "financeiro/fechamentos_dos_meses.csv"),
        csv(
            MONTH_CLOSES_HEADER,
            &[
                format!(
                    "{reopened};08/2026;{owner};04/09/2026 09:00;Última conta fechada;{owner};05/09/2026 09:00;Nota de agosto chegou depois;Reabrir mês",
                    owner = company.owner
                ),
                format!(
                    "{live};08/2026;{owner};06/09/2026 09:00;Fechar mês;;;;",
                    owner = company.owner
                ),
            ]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_the_notes_canceled_after_a_month_close(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let (close, mark, invoice) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "WITH closed AS (
           INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
           VALUES ($1, $2, DATE '2026-08-01', $3, TIMESTAMPTZ '2026-09-04 12:00:00Z', 'manual')
           RETURNING id)
         INSERT INTO finance.month_close_marks
           (id, company_id, month_close_id, month, kind, invoice_id, invoice_number, occurred_at)
         SELECT $4, $2, id, DATE '2026-08-01', 'sefaz_cancellation', $5, 12,
                TIMESTAMPTZ '2026-09-05 12:00:00Z'
         FROM closed",
    )
    .bind(close)
    .bind(company.id)
    .bind(company.owner)
    .bind(mark)
    .bind(invoice)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    assert_eq!(
        text(&files, "financeiro/alteracoes_apos_o_fechamento.csv"),
        csv(
            MONTH_MARKS_HEADER,
            &[format!(
                "{mark};{close};08/2026;{invoice};12;05/09/2026 09:00"
            )]
        )
    );
}

#[sqlx::test(migrations = false)]
async fn exports_none_of_another_companys_statements_lines_or_closes(pool: PgPool) {
    migrate(&pool).await;
    let ours = company(&pool).await;
    let theirs = company(&pool).await;
    let statement_id = statement(&pool, &theirs, day("2026-08-01"), b"OFX").await;
    line(&pool, &theirs, statement_id, "PIX ALHEIO").await;
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, DATE '2026-08-01', $3, now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(theirs.id)
    .bind(theirs.owner)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, ours.id).await.unwrap();

    for (path, header) in [
        ("financeiro/extratos.csv", STATEMENTS_HEADER),
        ("financeiro/linhas_dos_extratos.csv", LINES_HEADER),
        ("financeiro/conciliacoes.csv", MATCHES_HEADER),
        (
            "financeiro/fechamentos_das_contas.csv",
            ACCOUNT_CLOSES_HEADER,
        ),
        ("financeiro/fechamentos_dos_meses.csv", MONTH_CLOSES_HEADER),
        (
            "financeiro/alteracoes_apos_o_fechamento.csv",
            MONTH_MARKS_HEADER,
        ),
    ] {
        assert_eq!(text(&files, path), csv(header, &[]), "{path}");
    }
    assert_eq!(
        export_statements_page(&pool, ours.id, 1)
            .await
            .unwrap()
            .0
            .len(),
        0
    );
}

#[sqlx::test(migrations = false)]
async fn hands_one_original_file_per_page_in_statement_order(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let other = company_with_statement(&pool).await;
    let first = statement(&pool, &company, day("2026-07-01"), b"FIRST OFX").await;
    let second = statement(&pool, &company, day("2026-08-01"), b"SECOND OFX").await;

    let pages = [
        export_statements_page(&pool, company.id, 1).await.unwrap(),
        export_statements_page(&pool, company.id, 2).await.unwrap(),
        export_statements_page(&pool, company.id, 3).await.unwrap(),
    ];

    let page = |index: usize| {
        let (entries, has_more) = &pages[index];
        (
            entries
                .iter()
                .map(|entry| (entry.path().to_string(), entry.bytes().to_vec()))
                .collect::<Vec<_>>(),
            *has_more,
        )
    };
    assert_eq!(
        page(0),
        (vec![(file_path(first), b"FIRST OFX".to_vec())], true)
    );
    assert_eq!(
        page(1),
        (vec![(file_path(second), b"SECOND OFX".to_vec())], false)
    );
    assert_eq!(page(2), (Vec::new(), false));
    assert_ne!(other, first);
}

#[sqlx::test(migrations = false)]
async fn a_company_without_statements_has_no_file_page(pool: PgPool) {
    migrate(&pool).await;

    let (entries, has_more) = export_statements_page(&pool, Uuid::now_v7(), 1)
        .await
        .unwrap();

    assert!(entries.is_empty());
    assert!(!has_more);
}

#[sqlx::test(migrations = false)]
async fn refuses_page_zero(pool: PgPool) {
    migrate(&pool).await;

    assert!(
        export_statements_page(&pool, Uuid::now_v7(), 0)
            .await
            .is_err()
    );
}

async fn company_with_statement(pool: &PgPool) -> Uuid {
    let other = company(pool).await;
    statement(pool, &other, day("2026-07-01"), b"OTHER OFX").await
}

#[sqlx::test(migrations = false)]
async fn guards_every_free_text_column_against_formulas(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let statement_id = statement(&pool, &company, day("2026-08-01"), b"OFX").await;
    let line_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.bank_statement_lines
           (id, company_id, statement_id, position, posted_on, amount, fitid, memo)
         VALUES ($1, $2, $3, 1, DATE '2026-08-05', 100, '+FIT1', '@memo')",
    )
    .bind(line_id)
    .bind(company.id)
    .bind(statement_id)
    .execute(&pool)
    .await
    .unwrap();
    let close_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause, reopened_by, reopened_at,
            reopen_reason, reopen_cause)
         VALUES ($1, $2, DATE '2026-08-01', $3, TIMESTAMPTZ '2026-09-04 12:00:00Z', 'manual',
                 $3, TIMESTAMPTZ '2026-09-05 12:00:00Z', '-cmd com motivo longo', 'month_reopen')",
    )
    .bind(close_id)
    .bind(company.id)
    .bind(company.owner)
    .execute(&pool)
    .await
    .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    let lines = text(&files, "financeiro/linhas_dos_extratos.csv");
    assert!(lines.contains(";'+FIT1;'@memo"), "{lines}");
    let closes = text(&files, "financeiro/fechamentos_dos_meses.csv");
    assert!(closes.contains(";'-cmd com motivo longo;"), "{closes}");
}

async fn purge(pool: &PgPool, statement_id: Uuid) {
    let file_id: Uuid =
        sqlx::query_scalar("DELETE FROM finance.bank_statements WHERE id = $1 RETURNING file_id")
            .bind(statement_id)
            .fetch_one(pool)
            .await
            .unwrap();
    sqlx::query("DELETE FROM finance.bank_statement_files WHERE id = $1")
        .bind(file_id)
        .execute(pool)
        .await
        .unwrap();
}

async fn paths_of(pool: &PgPool, company_id: Uuid, page: u32) -> (Vec<String>, bool) {
    let (entries, has_more) = export_statements_page(pool, company_id, page)
        .await
        .unwrap();
    (
        entries
            .iter()
            .map(|entry| entry.path().to_string())
            .collect(),
        has_more,
    )
}

#[sqlx::test(migrations = false)]
async fn a_lower_statement_purged_between_pages_never_skips_a_surviving_file(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let first = statement(&pool, &company, day("2026-06-01"), b"FIRST").await;
    let second = statement(&pool, &company, day("2026-07-01"), b"SECOND").await;
    let third = statement(&pool, &company, day("2026-08-01"), b"THIRD").await;

    let page_one = paths_of(&pool, company.id, 1).await;
    purge(&pool, first).await;
    let page_two = paths_of(&pool, company.id, 2).await;
    let page_three = paths_of(&pool, company.id, 3).await;

    assert_eq!(page_one, (vec![file_path(first)], true));
    assert_eq!(page_two, (vec![file_path(second)], true));
    assert_eq!(page_three, (vec![file_path(third)], false));
}

#[sqlx::test(migrations = false)]
async fn a_statement_purged_before_its_page_leaves_that_page_empty_and_the_next_ones_in_place(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let first = statement(&pool, &company, day("2026-06-01"), b"FIRST").await;
    let second = statement(&pool, &company, day("2026-07-01"), b"SECOND").await;
    let third = statement(&pool, &company, day("2026-08-01"), b"THIRD").await;

    let page_one = paths_of(&pool, company.id, 1).await;
    purge(&pool, second).await;
    let page_two = paths_of(&pool, company.id, 2).await;
    let page_three = paths_of(&pool, company.id, 3).await;

    assert_eq!(page_one, (vec![file_path(first)], true));
    assert_eq!(page_two, (Vec::new(), true));
    assert_eq!(page_three, (vec![file_path(third)], false));
}

#[sqlx::test(migrations = false)]
async fn a_statement_uploaded_after_the_first_page_waits_for_the_next_export(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let first = statement(&pool, &company, day("2026-06-01"), b"FIRST").await;
    let second = statement(&pool, &company, day("2026-07-01"), b"SECOND").await;

    let page_one = paths_of(&pool, company.id, 1).await;
    let later = statement(&pool, &company, day("2026-08-01"), b"LATER").await;
    let page_two = paths_of(&pool, company.id, 2).await;
    let next_export = paths_of(&pool, company.id, 1).await;

    assert_eq!(page_one, (vec![file_path(first)], true));
    assert_eq!(page_two, (vec![file_path(second)], false));
    assert_eq!(next_export, (vec![file_path(first)], true));
    assert_ne!(later, second);
}

#[sqlx::test(migrations = false)]
async fn an_export_aborted_midway_and_run_again_takes_a_fresh_snapshot(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let first = statement(&pool, &company, day("2026-06-01"), b"FIRST").await;
    let second = statement(&pool, &company, day("2026-07-01"), b"SECOND").await;
    let third = statement(&pool, &company, day("2026-08-01"), b"THIRD").await;

    let aborted_one = paths_of(&pool, company.id, 1).await;
    let aborted_two = paths_of(&pool, company.id, 2).await;
    purge(&pool, first).await;
    let fourth = statement(&pool, &company, day("2026-09-01"), b"FOURTH").await;
    let mut ordered = [second, third, fourth];
    ordered.sort();
    let mut pages = Vec::new();
    for page in 1..=3 {
        pages.push(paths_of(&pool, company.id, page).await);
    }

    assert_eq!(aborted_one, (vec![file_path(first)], true));
    assert_eq!(aborted_two, (vec![file_path(second)], true));
    assert_eq!(
        pages,
        vec![
            (vec![file_path(ordered[0])], true),
            (vec![file_path(ordered[1])], true),
            (vec![file_path(ordered[2])], false),
        ]
    );
    assert_eq!(paths_of(&pool, company.id, 4).await, (Vec::new(), false));
}

#[sqlx::test(migrations = false)]
async fn exports_of_two_companies_interleaved_never_mix_their_files(pool: PgPool) {
    migrate(&pool).await;
    let a = company(&pool).await;
    let b = company(&pool).await;
    let a_first = statement(&pool, &a, day("2026-06-01"), b"A1").await;
    let b_first = statement(&pool, &b, day("2026-06-01"), b"B1").await;
    let a_second = statement(&pool, &a, day("2026-07-01"), b"A2").await;
    let b_second = statement(&pool, &b, day("2026-07-01"), b"B2").await;

    let a_one = paths_of(&pool, a.id, 1).await;
    let b_one = paths_of(&pool, b.id, 1).await;
    let a_two = paths_of(&pool, a.id, 2).await;
    let b_two = paths_of(&pool, b.id, 2).await;

    assert_eq!(a_one, (vec![file_path(a_first)], true));
    assert_eq!(b_one, (vec![file_path(b_first)], true));
    assert_eq!(a_two, (vec![file_path(a_second)], false));
    assert_eq!(b_two, (vec![file_path(b_second)], false));
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_s_statement_and_file_are_still_exported(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let id = statement(&pool, &company, day("2026-08-01"), b"OFXHEADER:100").await;
    let line_id = line(&pool, &company, id, "TARIFA").await;
    let match_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.statement_matches
           (id, company_id, statement_id, account_id, month, created_by, created_at)
         VALUES ($1, $2, $3, $4, DATE '2026-08-01', $5, now())",
    )
    .bind(match_id)
    .bind(company.id)
    .bind(id)
    .bind(company.account_id)
    .bind(company.owner)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.statement_match_lines (match_id, line_id, company_id)
         VALUES ($1, $2, $3)",
    )
    .bind(match_id)
    .bind(line_id)
    .bind(company.id)
    .execute(&pool)
    .await
    .unwrap();
    let close_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, statement_id, matched_lines)
         VALUES ($1, $2, $3, DATE '2026-08-01', $4, now(), -12345, -12345, 'ledger', $5, 1)",
    )
    .bind(close_id)
    .bind(company.id)
    .bind(company.account_id)
    .bind(company.owner)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(company.account_id)
        .execute(&pool)
        .await
        .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    assert!(text(&files, "financeiro/extratos.csv").contains(&id.to_string()));
    assert!(text(&files, "financeiro/linhas_dos_extratos.csv").contains("TARIFA"));
    let matches = text(&files, "financeiro/conciliacoes.csv");
    assert!(matches.contains(&match_id.to_string()));
    assert!(matches.contains(&line_id.to_string()));
    let closes = text(&files, "financeiro/fechamentos_das_contas.csv");
    assert!(closes.contains(&close_id.to_string()));
    assert!(closes.contains(&company.account_id.to_string()));
    let (paths, _) = paths_of(&pool, company.id, 1).await;
    assert_eq!(paths, [file_path(id)]);
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_s_account_close_is_still_exported(pool: PgPool) {
    migrate(&pool).await;
    let company = company(&pool).await;
    let close_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES ($1, $2, $3, DATE '2026-07-01', $4, now(), 0, 0, 'counted', 0)",
    )
    .bind(close_id)
    .bind(company.id)
    .bind(company.account_id)
    .bind(company.owner)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(company.account_id)
        .execute(&pool)
        .await
        .unwrap();

    let files = export_company(&pool, company.id).await.unwrap();

    let closes = text(&files, "financeiro/fechamentos_das_contas.csv");
    assert!(closes.contains(&close_id.to_string()), "{closes}");
    assert!(closes.contains(&company.account_id.to_string()));
    assert!(text(&files, "financeiro/contas.csv").contains(&company.account_id.to_string()));
}
