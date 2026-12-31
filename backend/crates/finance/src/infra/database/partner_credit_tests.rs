//! A reversed payment kept as the customer's credit, against Postgres.
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::bank_statement_repository::PgBankStatementRepository;
use super::company_data_repository::PgCompanyDataRepository;
use super::dashboard_queries::find_receiving_capacity_totals;
use super::document_tests::Docs;
use super::export::export_company;
use crate::application::repositories::traits::bank_statement_repository::{
    BankStatementRepository, SystemOrigin,
};
use crate::application::repositories::traits::transaction_repository::TransactionFilter;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{date, inbox};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::receiving_capacity::{
    ReceivingCapacityRequest, ReceivingCapacityUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::settlement::update::{
    UpdateSettlementRequest, UpdateSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Venda desfeita, o comprador deixou o valor.";
const DOWN: &str =
    include_str!("../../../migrations/20270216100000_create_partner_credits.down.sql");

async fn sold(docs: &Docs) -> (Title, Settlement) {
    let title = docs
        .title_with(
            TitleKind::Receivable,
            &docs.expense,
            TitleOrigin::Sale(Uuid::now_v7()),
        )
        .await;
    let settlement = docs.settle(&title, 40_000, 2_000, 1_000).await;
    (title, settlement)
}

async fn reverse_by_id(docs: &Docs, id: Uuid) -> Result<(), UseCaseError> {
    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id,
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn reverse(docs: &Docs, settlement: &Settlement, keep: bool) -> Result<(), UseCaseError> {
    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .keeping_as_credit(keep)
        .allowing_credit()
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn count(docs: &Docs, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&docs.pool).await.unwrap()
}

const LIVE_ENTRIES: &str = "SELECT count(*) FROM finance.transactions WHERE deleted_at IS NULL";
const CREDITS: &str = "SELECT count(*) FROM finance.partner_credits";

#[sqlx::test(migrations = false)]
async fn the_credit_is_stored_read_and_exported_and_the_money_stays(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;

    reverse(&docs, &settlement, true).await.unwrap();

    assert_eq!(count(&docs, LIVE_ENTRIES).await, 1);
    let shown = GetTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), GetTitleRequest { id: title.id() })
        .await
        .unwrap();
    assert_eq!(shown.data.title.open_amount(), 100_000);
    let [credit] = shown.customer_credits.as_slice() else {
        panic!("one credit: {:?}", shown.customer_credits);
    };
    assert_eq!(credit.line.credit.amount, 41_000);
    assert_eq!(credit.line.credit.settlement_id, Some(settlement.id()));
    assert_eq!(credit.line.title_id, title.id());
    assert_eq!(credit.line.settled_on, settlement.settled_on());
    assert_eq!(credit.line.reason.as_deref(), Some(REASON));

    let files = export_company(&pool, docs.company_id()).await.unwrap();
    let payments = files
        .iter()
        .find(|entry| entry.path() == "financeiro/baixas.csv")
        .unwrap();
    let text = String::from_utf8(payments.bytes().to_vec()).unwrap();
    assert!(
        text.lines()
            .any(|line| line.starts_with(&settlement.id().to_string())
                && line.contains(";Pagamento que ficou como crédito do cliente;")),
        "{text}"
    );
}

#[sqlx::test(migrations = false)]
async fn of_two_people_at_once_one_reverses_and_the_money_has_one_end(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;

    let (kept, returned) = tokio::join!(
        reverse(&docs, &settlement, true),
        reverse(&docs, &settlement, false)
    );

    assert_ne!(kept.is_ok(), returned.is_ok(), "{kept:?} {returned:?}");
    let expected = i64::from(kept.is_ok());
    assert_eq!(count(&docs, CREDITS).await, expected);
    assert_eq!(count(&docs, LIVE_ENTRIES).await, expected);
    let refused = kept.and(returned).unwrap_err();
    assert!(
        matches!(
            refused,
            UseCaseError::NotFound(_)
                | UseCaseError::Repository(RepositoryError::Conflict(_))
                | UseCaseError::Domain(DomainError::Rule { .. })
        ),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_its_credits(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();

    PurgeCompanyFinanceUseCase::new(
        std::sync::Arc::new(PgCompanyDataRepository::new(pool.clone())),
        docs.repositories.unit_of_work.clone(),
        docs.kit.storage.clone(),
    )
    .handle(
        &docs.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert_eq!(count(&docs, CREDITS).await, 0);
    assert_eq!(
        count(&docs, "SELECT count(*) FROM finance.settlements").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_not_taken_back_over_a_credit(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await;

    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("undoing would lose it")
    );
    assert_eq!(count(&docs, CREDITS).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reasons_of_his_own_credits_only(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();
    let forget = ForgetEncontroReasonsUseCase::new(docs.repositories.clone());
    let reason_after = async |partner_id| {
        forget
            .handle(&docs.system(), partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        docs.repositories
            .settlements
            .partner_credits(docs.company_id(), title.partner_id().unwrap())
            .await
            .unwrap()[0]
            .reason
            .clone()
    };

    assert_eq!(reason_after(Uuid::now_v7()).await.as_deref(), Some(REASON));
    assert_eq!(
        reason_after(title.partner_id().unwrap()).await.as_deref(),
        Some("Removido a pedido do titular")
    );
}

#[sqlx::test(migrations = false)]
async fn the_kept_entry_leaves_the_category_of_the_sale_in_the_statement(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = sold(&docs).await;
    let (_, other) = sold(&docs).await;
    reverse(&docs, &settlement, true).await.unwrap();
    let listed = async |category_id| {
        let filter = TransactionFilter {
            category_id,
            ..TransactionFilter::default()
        };
        docs.repositories
            .transactions
            .list(
                docs.company_id(),
                &filter,
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap()
            .items
    };

    let of_the_sale = listed(Some(title.category_id())).await;
    assert_eq!(of_the_sale.len(), 1);
    assert_eq!(
        of_the_sale[0].transaction.origin().origin_id(),
        Some(other.id())
    );
    assert!(!of_the_sale[0].customer_credit);
    let kept: Vec<_> = listed(None)
        .await
        .into_iter()
        .filter(|entry| entry.customer_credit)
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        kept[0].transaction.origin().origin_id(),
        Some(settlement.id())
    );
    assert_eq!(
        (kept[0].category_id, kept[0].title_id),
        (None, Some(title.id()))
    );
    assert_eq!(kept[0].transaction.amount(), 41_000);
}

/// The rows the next version writes when 300,00 of the credit pays a bill of the same customer and
/// 50,00 goes back to him: the bill's payment and the entry out.
async fn moved_by_the_next_version(docs: &Docs, kept: &Settlement, bill: &Title) -> (Uuid, Uuid) {
    let (payment_id, entry_id) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "WITH credit AS (
           SELECT c.id, c.company_id, c.created_by, s.account_id
           FROM finance.partner_credits c
           JOIN finance.settlements s ON s.id = c.settlement_id
           WHERE s.id = $1
         ), used AS (
           INSERT INTO finance.offsets
             (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
           SELECT $2, company_id, 30000, DATE '2026-10-20', now(), 'credit_use',
                  'Crédito do cliente usado nesta conta.', created_by
           FROM credit
         ), payment AS (
           INSERT INTO finance.settlements
             (id, company_id, title_id, installment_number, amount, interest, discount,
              settled_on, created_at, kind, offset_id)
           SELECT $3, company_id, $4, 1, 30000, 0, 0, DATE '2026-10-20', now(), 'offset', $2
           FROM credit
         ), installment AS (
           UPDATE finance.installments SET settled = 30000 WHERE title_id = $4
         ), entry AS (
           INSERT INTO finance.transactions
             (id, company_id, account_id, direction, amount, occurred_on, description, origin,
              origin_id, created_at)
           SELECT $5, company_id, account_id, 'out', 5000, DATE '2026-10-20', 'Conta',
                  'credit_return', $6, now()
           FROM credit
         )
         INSERT INTO finance.partner_credit_moves
           (id, company_id, partner_credit_id, offset_id, transaction_id, document_ids, amount,
            moved_on, created_by, created_at)
         SELECT $7, company_id, id, $2, NULL::uuid, ARRAY[]::uuid[], 30000, DATE '2026-10-20',
                created_by, now()
         FROM credit
         UNION ALL
         SELECT $6, company_id, id, NULL::uuid, $5, ARRAY[$6], 5000, DATE '2026-10-20',
                created_by, now()
         FROM credit",
    )
    .bind(kept.id())
    .bind(Uuid::now_v7())
    .bind(payment_id)
    .bind(bill.id())
    .bind(entry_id)
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&docs.pool)
    .await
    .unwrap();
    (payment_id, entry_id)
}

async fn next_bill(docs: &Docs) -> Title {
    docs.title_with(TitleKind::Receivable, &docs.expense, TitleOrigin::Manual)
        .await
}

/// How much grain the company may still receive, the same in the report and on the panel.
async fn capacity(docs: &Docs) -> i64 {
    let report = ReceivingCapacityUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), ReceivingCapacityRequest)
        .await
        .unwrap()
        .data;
    let mut conn = docs.pool.acquire().await.unwrap();
    let panel = find_receiving_capacity_totals(
        &mut conn,
        docs.company_id(),
        None,
        &[],
        shared_kernel::now(),
    )
    .await
    .unwrap();
    assert_eq!(panel.total, report.capacity);
    report.capacity.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_report_and_the_panel_take_what_is_left_of_a_credit_off_the_capacity(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let own_money = capacity(&docs).await;
    let (sale, kept) = sold(&docs).await;
    let expected = own_money + sale.amount();
    reverse(&docs, &kept, true).await.unwrap();
    assert_eq!(capacity(&docs).await, expected);

    let bill = next_bill(&docs).await;
    moved_by_the_next_version(&docs, &kept, &bill).await;

    assert_eq!(capacity(&docs).await, expected + 30_000);
    for (company_id, left) in [(docs.company_id(), 6_000), (Uuid::now_v7(), 0)] {
        let credits = &docs.repositories.settlements;
        assert_eq!(
            credits.open_partner_credits(company_id).await.unwrap(),
            left
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_credit_the_next_version_moved_is_read_with_what_is_left_and_not_undone(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, kept) = sold(&docs).await;
    reverse(&docs, &kept, true).await.unwrap();
    let bill = next_bill(&docs).await;
    let (payment_id, entry_id) = moved_by_the_next_version(&docs, &kept, &bill).await;
    let shown = async || {
        GetTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
            .handle(&docs.owner(), GetTitleRequest { id: bill.id() })
            .await
            .unwrap()
    };

    let paid = shown().await;
    assert_eq!(paid.data.title.open_amount(), 70_000);
    assert_eq!(paid.customer_credits[0].line.credit.amount, 6_000);
    let received = docs
        .repositories
        .categories
        .report(docs.company_id(), date("2026-01-01"), date("2026-12-31"))
        .await
        .unwrap()
        .into_iter()
        .find(|totals| totals.category_id == docs.expense.id())
        .map(|totals| totals.done);
    assert_eq!(received, Some(30_000));

    let entries = PgBankStatementRepository::new(pool.clone())
        .system_side(docs.company_id(), docs.account.id(), date("2026-10-01"), 10)
        .await
        .unwrap();
    let returned = entries.iter().find(|entry| entry.id == entry_id).unwrap();
    assert_eq!(returned.origin, SystemOrigin::CreditReturn);
    assert_eq!(returned.amount, -5_000);

    let refused = [
        reverse_by_id(&docs, payment_id).await.unwrap_err(),
        UpdateSettlementUseCase::new(docs.repositories.clone())
            .handle(&docs.owner(), UpdateSettlementRequest { id: payment_id })
            .await
            .unwrap_err(),
        RemoveTransactionUseCase::new(docs.repositories.clone())
            .handle(&docs.owner(), RemoveTransactionRequest { id: entry_id })
            .await
            .map(|_| ())
            .unwrap_err(),
    ]
    .map(|error| match error {
        UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
        other => panic!("not refused by a rule: {other:?}"),
    });
    assert_eq!(
        refused,
        [
            "settlement_of_customer_credit",
            "settlement_of_customer_credit",
            "transaction_of_customer_credit",
        ]
    );

    let files = export_company(&pool, docs.company_id()).await.unwrap();
    for (path, label) in [
        ("financeiro/baixas.csv", ";Crédito do cliente usado;"),
        ("financeiro/compensacoes.csv", ";Crédito do cliente usado;"),
        ("financeiro/lancamentos.csv", ";Devolução a cliente;"),
    ] {
        let file = files.iter().find(|entry| entry.path() == path).unwrap();
        let text = String::from_utf8(file.bytes().to_vec()).unwrap();
        assert_eq!(text.matches(label).count(), 1, "{path}: {text}");
    }

    sqlx::query(
        "UPDATE finance.partner_credit_moves SET amount = 36000 WHERE offset_id IS NOT NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(shown().await.customer_credits.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_forgotten_partner_loses_the_reasons_of_what_the_next_version_undid(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, kept) = sold(&docs).await;
    reverse(&docs, &kept, true).await.unwrap();
    let bill = next_bill(&docs).await;
    moved_by_the_next_version(&docs, &kept, &bill).await;
    sqlx::raw_sql(
        "UPDATE finance.offsets
           SET deleted_at = now(), reversed_by = created_by, reversal_reason = 'Digitado para João'
           WHERE purpose = 'credit_use';
         UPDATE finance.settlements SET deleted_at = now(), reversal_reason = 'Digitado para João'
           WHERE offset_id IS NOT NULL;
         UPDATE finance.partner_credit_moves
           SET reversed_by = created_by, reversed_at = now(),
               reversal_reason = 'Digitado para João';",
    )
    .execute(&pool)
    .await
    .unwrap();
    let typed = "SELECT (SELECT count(*) FROM finance.partner_credit_moves
                         WHERE reversal_reason = 'Digitado para João')
                      + (SELECT count(*) FROM finance.offsets
                         WHERE reversal_reason = 'Digitado para João')
                      + (SELECT count(*) FROM finance.settlements
                         WHERE reversal_reason = 'Digitado para João')";
    assert_eq!(count(&docs, typed).await, 4);

    ForgetEncontroReasonsUseCase::new(docs.repositories.clone())
        .handle(
            &docs.system(),
            title.partner_id().unwrap(),
            inbox("finance.PartnerPurged"),
        )
        .await
        .unwrap();

    assert_eq!(count(&docs, typed).await, 0);
    let whole = docs
        .repositories
        .settlements
        .partner_credits(docs.company_id(), title.partner_id().unwrap())
        .await
        .unwrap();
    assert_eq!(whole[0].credit.amount, 41_000);
}
