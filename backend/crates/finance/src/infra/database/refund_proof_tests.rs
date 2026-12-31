//! The proof that the money of a reversed payment came back, against Postgres.
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures_util::FutureExt;
use futures_util::future::BoxFuture;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, DomainError, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::document_tests::{Docs, body, fields, form, pdf, saved};
use super::export::export_company;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::repositories::traits::document_repository::RefundProof;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::document::create::{CreateForm, CreateOutcome};
use crate::application::usecases::document::fields::{
    UpdateDocumentRequest, UpdateDocumentUseCase,
};
use crate::application::usecases::document::link::{LinkDocumentUseCase, UnlinkDocumentUseCase};
use crate::application::usecases::document::replace::{ReplaceDocumentUseCase, ReplaceForm};
use crate::application::usecases::fixtures::date;
use crate::application::usecases::intercompany::register::{
    RegisterIntercompanyPaymentRequest, RegisterIntercompanyPaymentUseCase,
};
use crate::application::usecases::intercompany::remove::{
    RemoveIntercompanyPaymentRequest, RemoveIntercompanyPaymentUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::sharing::Sharing;
use crate::application::usecases::sharing::register_link::{
    RegisterSharingLinkRequest, RegisterSharingLinkUseCase,
};
use crate::application::usecases::sharing::register_offer::{
    RegisterAccountOfferRequest, RegisterAccountOfferUseCase,
};
use crate::application::usecases::title::get::{GetTitleRequest, GetTitleUseCase};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::document::LinkTarget;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::account_kind::AccountKind;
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
        .views(docs.company_id(), &[proof.view.document.id()], &[])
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
async fn a_payment_typed_by_mistake_keeps_what_was_stated_on_the_bill_and_in_the_export(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let (title, settlement) = paid(&docs).await;
    let other = docs.settle(&title, 10_000, 0, 0).await;

    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .asking_refund_proof()
        .stating_no_money_moved(true)
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: "Digitei na compra errada.".to_string(),
            },
        )
        .await
        .unwrap();
    docs.reverse(&other).await;

    let reversed = async |company_id: Uuid| -> Vec<(Uuid, bool, Option<String>)> {
        docs.repositories
            .settlements
            .reversed_payments(company_id, title.id())
            .await
            .unwrap()
            .iter()
            .map(|settlement| {
                (
                    settlement.id(),
                    settlement.no_money_moved(),
                    settlement.reversal_reason().map(str::to_string),
                )
            })
            .collect()
    };
    assert_eq!(
        reversed(docs.company_id()).await,
        [
            (
                settlement.id(),
                true,
                Some("Digitei na compra errada.".to_string())
            ),
            (
                other.id(),
                false,
                Some("Lançada em duplicidade.".to_string())
            ),
        ]
    );
    assert!(reversed(Uuid::now_v7()).await.is_empty());
    let files = export_company(&pool, docs.company_id()).await.unwrap();
    let file = files
        .iter()
        .find(|entry| entry.path() == "financeiro/baixas.csv")
        .unwrap();
    let text = String::from_utf8(file.bytes().to_vec()).unwrap();
    let stated = "Digitado por engano, nenhum dinheiro saiu nem entrou: Digitei na compra errada.";
    assert_eq!(text.matches(stated).count(), 1, "{text}");
    assert_eq!(text.matches("Digitado por engano").count(), 1, "{text}");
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
        .views(stranger.company_id(), &[proof.view.document.id()], &[])
        .await
        .unwrap();
    assert!(foreign.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_proof_of_a_reversed_payment_is_not_unlinked_replaced_nor_edited(pool: PgPool) {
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
    let updated = UpdateDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            UpdateDocumentRequest {
                id: document_id,
                fields: fields(&[("amount", "1")]),
                description: None,
                version: None,
            },
        )
        .await;
    assert_eq!(code(updated), "refund_proof_kept");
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

/// Runs `act` between what the use case read and its real commit.
struct Meanwhile {
    inner: Arc<dyn UnitOfWork>,
    act: Mutex<Option<BoxFuture<'static, ()>>>,
}

#[async_trait]
impl UnitOfWork for Meanwhile {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let act = self.act.lock().unwrap().take();
        if let Some(act) = act {
            act.await;
        }
        self.inner.commit(changes).await
    }
}

async fn reverse_meanwhile(
    docs: &Docs,
    settlement: &Settlement,
    act: BoxFuture<'static, ()>,
) -> Result<(), UseCaseError> {
    let mut repositories = docs.repositories.clone();
    repositories.unit_of_work = Arc::new(Meanwhile {
        inner: docs.repositories.unit_of_work.clone(),
        act: Mutex::new(Some(act)),
    });
    RemoveSettlementUseCase::new(repositories, docs.kit.ports.clone())
        .asking_refund_proof()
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

fn is_conflict(result: &Result<(), UseCaseError>) -> bool {
    matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    )
}

#[sqlx::test(migrations = false)]
async fn the_commit_refuses_a_proof_unlinked_since_it_was_read(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;
    let document_id = proof.view.document.id();
    let link = proof.view.visible_links().next().unwrap().link.id;
    let usecase = UnlinkDocumentUseCase::new(docs.documents());
    let owner = docs.owner();

    let result = reverse_meanwhile(
        &docs,
        &settlement,
        async move {
            usecase.handle(&owner, document_id, link).await.unwrap();
        }
        .boxed(),
    )
    .await;

    assert!(is_conflict(&result), "{result:?}");
    assert!(is_live(&docs, &settlement).await);
    assert_eq!(docs.audits("finance.settlement.remove").await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_commit_refuses_a_proof_replaced_by_the_file_of_the_payment(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    docs.receipt(&[&settlement], 40_000, "pagamento").await;
    let proof = docs.attach(refund(&settlement), pdf("devolucao")).await;
    let document_id = proof.view.document.id();
    let usecase = ReplaceDocumentUseCase::new(docs.documents());
    let owner = docs.owner();

    let result = reverse_meanwhile(
        &docs,
        &settlement,
        async move {
            let permit = usecase.authorize(&owner, document_id).await.unwrap();
            let form = ReplaceForm {
                captured_at: None,
                original_name: None,
                idempotency_key: Uuid::now_v7(),
                confirm_unverified_signature: false,
            };
            usecase
                .handle(&owner, permit, form, body(pdf("pagamento")))
                .await
                .unwrap();
        }
        .boxed(),
    )
    .await;

    assert!(is_conflict(&result), "{result:?}");
    assert!(is_live(&docs, &settlement).await);
}

#[sqlx::test(migrations = false)]
async fn a_payment_between_two_companies_is_reversed_with_the_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (farm, person) = (Uuid::now_v7(), Uuid::now_v7());
    let owners = Arc::new(FakeOwnerDirectory::default());
    owners.company(docs.company_id(), "Cerealista Pioneiro");
    owners.company(farm, "Fazenda São Carlos");
    owners.own(docs.company_id(), person);
    owners.own(farm, person);
    let sharing = Sharing {
        repositories: docs.repositories.clone(),
        owners,
        credit_offered: false,
    };
    let owner_in = |company| Actor::user(None, person, company, true, BTreeSet::new());
    let card = Account::new(
        farm,
        "Cartão da fazenda",
        AccountKind::Card,
        None,
        0,
        date("2026-01-01"),
    )
    .unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "account",
        card.id(),
    ));
    changes.accounts.push(Stored::New(card.clone()));
    assert!(
        docs.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    let link = RegisterSharingLinkUseCase::new(sharing.clone())
        .handle(
            &owner_in(docs.company_id()),
            RegisterSharingLinkRequest { company_id: farm },
        )
        .await
        .unwrap();
    RegisterAccountOfferUseCase::new(sharing.clone())
        .handle(
            &owner_in(farm),
            RegisterAccountOfferRequest {
                link_id: link.id,
                account_id: card.id(),
            },
        )
        .await
        .unwrap();
    let title = docs
        .title_with(
            TitleKind::Payable,
            &docs.expense.clone(),
            TitleOrigin::Purchase(Uuid::now_v7()),
        )
        .await;
    let payment = RegisterIntercompanyPaymentUseCase::new(sharing.clone())
        .handle(
            &owner_in(docs.company_id()),
            RegisterIntercompanyPaymentRequest {
                installments: None,
                retry: None,
                title_id: title.id(),
                installment_number: 1,
                account_id: card.id(),
                amount: 40_000,
                interest: 0,
                discount: 0,
                settled_on: date("2026-10-12"),
                version: None,
            },
        )
        .await
        .unwrap()
        .data
        .id;
    let reverse = async |company| {
        RemoveIntercompanyPaymentUseCase::new(sharing.clone())
            .asking_refund_proof()
            .handle(
                &owner_in(company),
                RemoveIntercompanyPaymentRequest {
                    id: payment,
                    reason: REASON.to_string(),
                },
            )
            .await
    };

    let Err(UseCaseError::Domain(DomainError::Rule { code, message })) = reverse(farm).await else {
        panic!("reversed without the proof");
    };
    assert_eq!(code, "refund_proof_required");
    assert!(message.contains("na companhia Cerealista Pioneiro"));

    let settlement = docs
        .repositories
        .settlements
        .of_title(docs.company_id(), title.id())
        .await
        .unwrap()
        .remove(0);
    docs.attach(refund(&settlement), pdf("devolucao")).await;
    reverse(farm).await.unwrap();
    assert!(!is_live(&docs, &settlement).await);
    let files = export_company(&pool, farm).await.unwrap();
    let entries = files
        .iter()
        .find(|entry| entry.path() == "financeiro/lancamentos.csv")
        .unwrap();
    let text = String::from_utf8(entries.bytes().to_vec()).unwrap();
    assert!(text.contains(REASON), "{text}");
}

#[sqlx::test(migrations = false)]
async fn a_proof_with_another_amount_warns_and_passes_when_confirmed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    docs.attach(
        CreateForm {
            fields: fields(&[("amount", "39000")]),
            ..refund(&settlement)
        },
        pdf("devolucao"),
    )
    .await;

    let warned = reverse(&docs, &docs.owner(), &settlement).await;
    assert!(
        matches!(
            warned,
            Err(UseCaseError::Conflict {
                code: "refund_proof_amount_differs",
                ..
            })
        ),
        "{warned:?}"
    );
    assert!(is_live(&docs, &settlement).await);

    RemoveSettlementUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .asking_refund_proof()
        .confirming_refund_amount(true)
        .handle(
            &docs.owner(),
            RemoveSettlementRequest {
                id: settlement.id(),
                reason: REASON.to_string(),
            },
        )
        .await
        .unwrap();
    assert!(!is_live(&docs, &settlement).await);
}

#[sqlx::test(migrations = false)]
async fn one_proof_on_a_second_payment_warns_and_links_when_confirmed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (title, first) = paid(&docs).await;
    let second = docs.settle(&title, 20_000, 0, 0).await;
    let proof = docs.attach(refund(&first), pdf("devolucao")).await;
    let link = async |confirmed| {
        LinkDocumentUseCase::new(docs.documents())
            .handle_unless_repeated(
                &docs.owner(),
                proof.view.document.id(),
                vec![LinkTarget::Settlement(second.id())],
                confirmed,
            )
            .await
            .unwrap()
    };

    let CreateOutcome::PossibleDuplicate { duplicates, .. } = link(false).await else {
        panic!("linked with no warning");
    };
    assert_eq!(duplicates.len(), 1);
    assert_eq!(
        docs.repositories
            .documents
            .refund_proof(docs.company_id(), second.id())
            .await
            .unwrap(),
        RefundProof::Missing
    );
    assert_eq!(saved(link(true).await).0.view.visible_links().count(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_payment_with_ten_documents_still_takes_one_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    for number in 0..10 {
        docs.receipt(&[&settlement], 40_000, &format!("pagamento {number}"))
            .await;
    }

    docs.attach(refund(&settlement), pdf("devolucao")).await;

    let another = docs
        .create(&docs.owner(), refund(&settlement), pdf("outra devolucao"))
        .await;
    assert_eq!(code(another), "attachment_limit");
    let receipt = docs
        .create(
            &docs.owner(),
            form(
                DocType::Comprovante,
                &[LinkTarget::Settlement(settlement.id())],
            ),
            pdf("mais um"),
        )
        .await;
    assert_eq!(code(receipt), "attachment_limit");
}

#[sqlx::test(migrations = false)]
async fn the_proof_does_not_take_the_place_of_a_receipt(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let (_, settlement) = paid(&docs).await;
    docs.attach(refund(&settlement), pdf("devolucao")).await;

    for number in 0..10 {
        docs.receipt(&[&settlement], 40_000, &format!("pagamento {number}"))
            .await;
    }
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
