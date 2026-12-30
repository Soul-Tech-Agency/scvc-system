//! A reversed payment kept as the customer's credit, against Postgres.
use shared_kernel::{DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::document_tests::Docs;
use super::export::export_company;
use crate::application::repositories::traits::transaction_repository::TransactionFilter;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::inbox;
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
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
