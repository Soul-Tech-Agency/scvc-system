//! The proof that the money of a reversed payment came back, against Postgres.
use shared_kernel::{Actor, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::document_tests::{Docs, fields, form, pdf, saved};
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::repositories::traits::document_repository::RefundProof;
use crate::application::usecases::document::create::CreateForm;
use crate::application::usecases::document::link::{LinkDocumentUseCase, UnlinkDocumentUseCase};
use crate::application::usecases::document::replace::ReplaceDocumentUseCase;
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Compra desfeita, o produtor devolveu o dinheiro.";

fn code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::NotFound(_)) => "not_found",
        Err(UseCaseError::Forbidden(_)) => "forbidden",
        Err(error) => panic!("unexpected error: {error:?}"),
        Ok(_) => "ok",
    }
}

fn refund(settlement: &Settlement) -> CreateForm {
    CreateForm {
        refund: true,
        ..form(
            DocType::Comprovante,
            &[LinkTarget::Settlement(settlement.id())],
        )
    }
}

async fn paid(docs: &Docs) -> (Title, Settlement) {
    let title = docs
        .title_with(
            TitleKind::Payable,
            &docs.expense.clone(),
            TitleOrigin::Purchase(Uuid::now_v7()),
        )
        .await;
    let settlement = docs.settle(&title, 40_000, 0, 0).await;
    (title, settlement)
}

async fn reverse(docs: &Docs, actor: &Actor, settlement: &Settlement) -> Result<(), UseCaseError> {
    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .asking_refund_proof()
        .handle(
            actor,
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .map(|_| ())
}

async fn is_live(docs: &Docs, settlement: &Settlement) -> bool {
    sqlx::query_scalar("SELECT deleted_at IS NULL FROM finance.settlements WHERE id = $1")
        .bind(settlement.id())
        .fetch_one(&docs.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_payment_is_reversed_with_its_proof_which_stays_on_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    assert_eq!(
        code(reverse(&docs, &docs.owner(), &settlement).await),
        "refund_proof_required"
    );
    assert!(is_live(&docs, &settlement).await);

    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;
    assert_eq!(code(reverse(&docs, &docs.owner(), &settlement).await), "ok");

    assert!(!is_live(&docs, &settlement).await);
    let views = docs
        .repositories
        .documents
        .views(docs.company_id(), &[proof.view.document.id()])
        .await
        .unwrap();
    assert!(views[0].document.is_refund());
    assert!(
        views[0]
            .visible_links()
            .all(|link| link.settlement_reversed)
    );
    let audited: serde_json::Value = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->'refund_document_ids' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.settlement.remove'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, serde_json::json!([proof.view.document.id()]));
    assert_eq!(
        docs.repositories
            .titles
            .find(docs.company_id(), title.id())
            .await
            .unwrap()
            .unwrap()
            .open_amount(),
        100_000
    );
}

#[sqlx::test(migrations = false)]
async fn a_second_reversal_finds_nothing_and_changes_nothing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    docs.attach(refund(&settlement), pdf("devolucao")).await;
    reverse(&docs, &docs.owner(), &settlement).await.unwrap();

    assert_eq!(
        code(reverse(&docs, &docs.owner(), &settlement).await),
        "not_found"
    );
    assert_eq!(docs.audits("finance.settlement.remove").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_upload_sent_again_attaches_one_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let sent = refund(&settlement);

    let first = docs.attach(sent.clone(), pdf("devolucao")).await;
    let again = docs.attach(sent, pdf("devolucao")).await;

    assert_eq!(first.view.document.id(), again.view.document.id());
    assert_eq!(docs.audits("finance.document.create").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_proof_of_the_payment_is_not_the_proof_of_the_refund(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    docs.receipt(&[&settlement], 40_000, "pagamento").await;

    assert_eq!(
        code(reverse(&docs, &docs.owner(), &settlement).await),
        "refund_proof_required"
    );
    let sent = docs
        .create(&docs.owner(), refund(&settlement), pdf("pagamento"))
        .await;
    assert_eq!(code(sent), "refund_proof_is_payment_proof");
    assert!(is_live(&docs, &settlement).await);
}

#[sqlx::test(migrations = false)]
async fn the_payment_file_unlinked_and_sent_again_is_still_refused(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let receipt = docs.receipt(&[&settlement], 40_000, "pagamento").await;
    let link = receipt.view.visible_links().next().unwrap().link.id;
    UnlinkDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), receipt.view.document.id(), link)
        .await
        .unwrap();
    docs.attach(
        CreateForm {
            confirm_duplicate: true,
            ..refund(&settlement)
        },
        pdf("pagamento"),
    )
    .await;

    assert_eq!(
        docs.repositories
            .documents
            .refund_proof(docs.company_id(), settlement.id())
            .await
            .unwrap(),
        RefundProof::OfThePayment
    );
    assert_eq!(
        code(reverse(&docs, &docs.owner(), &settlement).await),
        "refund_proof_is_payment_proof"
    );
}

#[sqlx::test(migrations = false)]
async fn a_file_of_another_company_proves_nothing_here(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let stranger = Actor::system(None, Uuid::now_v7());

    assert_eq!(
        docs.repositories
            .documents
            .refund_proof(stranger.company_id(), settlement.id())
            .await
            .unwrap(),
        RefundProof::Missing
    );
    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;
    assert_eq!(
        docs.repositories
            .documents
            .refund_proof(stranger.company_id(), settlement.id())
            .await
            .unwrap(),
        RefundProof::Missing
    );
    let foreign = docs
        .repositories
        .documents
        .views(stranger.company_id(), &[proof.view.document.id()])
        .await
        .unwrap();
    assert!(foreign.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_proof_of_a_reversed_payment_is_not_unlinked_nor_replaced(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;
    let document_id = proof.view.document.id();
    let link = proof.view.visible_links().next().unwrap().link.id;
    reverse(&docs, &docs.owner(), &settlement).await.unwrap();

    let unlinked = UnlinkDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), document_id, link)
        .await;
    assert_eq!(code(unlinked), "refund_proof_kept");
    let replaced = ReplaceDocumentUseCase::new(docs.documents())
        .authorize(&docs.owner(), document_id)
        .await;
    assert_eq!(code(replaced), "refund_proof_kept");
}

#[sqlx::test(migrations = false)]
async fn a_proof_of_a_refund_is_not_the_receipt_of_the_payment(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    docs.attach(
        CreateForm {
            fields: fields(&[("amount", "39000"), ("paid_on", "2026-10-20")]),
            ..refund(&settlement)
        },
        pdf("devolucao"),
    )
    .await;

    let (missing_receipt, _, mismatch) = docs.indicators(&title, &docs.owner()).await;

    assert!(missing_receipt);
    assert!(!mismatch);
}

#[sqlx::test(migrations = false)]
async fn a_proof_is_only_sent_by_who_reverses_and_for_the_four_operations(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let manual = docs.title().await;
    let other = docs.settle(&manual, 10_000, 0, 0).await;

    let clerk = docs
        .create(&docs.clerk(), refund(&settlement), pdf("devolucao"))
        .await;
    assert_eq!(code(clerk), "forbidden");
    let uncovered = docs
        .create(&docs.owner(), refund(&other), pdf("devolucao"))
        .await;
    assert_eq!(code(uncovered), "refund_proof_not_asked");
    assert_eq!(code(reverse(&docs, &docs.owner(), &other).await), "ok");
}

#[sqlx::test(migrations = false)]
async fn a_proof_is_not_linked_to_an_account(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;

    let linked = LinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            proof.view.document.id(),
            vec![LinkTarget::Title(title.id())],
        )
        .await;

    assert!(linked.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_bill_says_which_payments_still_need_the_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    let missing = async || {
        GetTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
            .asking_refund_proof()
            .handle(&docs.owner(), GetTitleRequest { id: title.id() })
            .await
            .unwrap()
            .refund_proofs_missing
    };

    assert_eq!(missing().await, [settlement.id()]);
    docs.attach(refund(&settlement), pdf("devolucao")).await;
    assert!(missing().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_commit_refuses_a_proof_unlinked_since_it_was_read(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let mut conn = pool.acquire().await.unwrap();

    let held = super::document_repository::hold_refund_proof(
        &mut conn,
        docs.company_id(),
        settlement.id(),
    )
    .await;

    assert!(matches!(
        held,
        Err(shared_kernel::RepositoryError::Conflict(_))
    ));
}

#[sqlx::test(migrations = false)]
async fn the_migration_keeps_every_document_as_it_was(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    docs.receipt(&[&settlement], 40_000, "pagamento").await;
    let snapshot = "SELECT coalesce(jsonb_agg(to_jsonb(d) - 'refund' ORDER BY d.id), '[]')
                    FROM finance.documents d";
    let before: serde_json::Value = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();

    revert_after(&pool, "20270214100100").await;
    reapply_after(&pool, "20270214100100").await;

    let after: serde_json::Value = sqlx::query_scalar(snapshot).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before);
    let refunds: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.documents WHERE refund")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(refunds, 0);
    let (missing_receipt, _, mismatch) = docs.indicators(&title, &docs.owner()).await;
    assert!(!missing_receipt && !mismatch);
}

#[sqlx::test(migrations = false)]
async fn only_a_comprovante_is_the_proof_of_a_refund_in_the_database(pool: PgPool) {
    migrate(&pool).await;
    let known: bool = sqlx::query_scalar(
        "SELECT convalidated FROM pg_constraint WHERE conname = 'documents_refund_check'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(known);
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let answer = saved(
        docs.create(
            &docs.owner(),
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf("contrato"),
        )
        .await
        .unwrap(),
    )
    .0;

    let refused = sqlx::query("UPDATE finance.documents SET refund = true WHERE id = $1")
        .bind(answer.view.document.id())
        .execute(&pool)
        .await;

    assert!(refused.is_err());
}
