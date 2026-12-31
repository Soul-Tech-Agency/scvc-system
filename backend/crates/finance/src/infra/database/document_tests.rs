//! ADR 0016 S1/S2 against Postgres: the document use cases, the views, the purge job, the
//! projection, and the database rules of Amendment 3.
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::ByteStream;
use shared_kernel::{Actor, Caller, DomainError, PageRequest, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::document_repository::PgDocumentRepository;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::ports::fakes::fiscal_note_directory::FakeFiscalNoteDirectory;
use crate::application::ports::fiscal_note_directory::FiscalNoteRef;
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::title_repository::{Presence, TitleFilter};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::contract_attachment::test_photo::photo;
use crate::application::usecases::document::create::{
    CreateDocumentUseCase, CreateForm, CreateOutcome,
};
use crate::application::usecases::document::fields::{
    UpdateDocumentRequest, UpdateDocumentUseCase,
};
use crate::application::usecases::document::fiscal_note::ProjectFiscalNoteUseCase;
use crate::application::usecases::document::link::{
    LinkDocumentUseCase, UnlinkDocumentUseCase, UnlinkOutcome,
};
use crate::application::usecases::document::preview::XmlPreviewUseCase;
use crate::application::usecases::document::purge::PurgeExpiredDocumentsUseCase;
use crate::application::usecases::document::read::{
    DocumentFileUseCase, DuplicatesRequest, DuplicatesUseCase, GetDocumentUseCase,
    ListDocumentsRequest, ListDocumentsUseCase, TitleDocumentsUseCase, VersionsUseCase,
};
use crate::application::usecases::document::replace::{ReplaceDocumentUseCase, ReplaceForm};
use crate::application::usecases::document::summary::title_summaries;
use crate::application::usecases::document::{DocumentAnswer, DocumentPorts, Documents};
use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};
use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};
use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};
use shared_kernel::RepositoryError;
use shared_kernel::events::FiscalNoteChanged;
use shared_kernel::nfe::{
    AccessKey, ChainTrust, ContentDigest, Duplicatas, Environment, NfeData, NfeKind, NoteDirection,
    NoteItems, Party, SignatureProblem, SignatureVerdict,
};
use shared_kernel::storage::OriginalName;
use shared_kernel::value_objects::Document as PersonDocument;

use crate::documents::nfe::{NfeReader, VerifiedNfe};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::document::{FieldInput, LinkTarget};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::doc_type::DocType;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const NF_KEY: &str = "52060433009911002506550120000007800267301615";
const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";
const XML: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><nfeProc versao=\"4.00\"/>";

pub fn pdf(marker: &str) -> Vec<u8> {
    let mut bytes = PDF.to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes
}

pub fn xml(marker: &str) -> Vec<u8> {
    let mut bytes = XML.to_vec();
    bytes.extend_from_slice(marker.as_bytes());
    bytes
}

/// A well-formed digest for a marker: tests only need equal markers to give equal digests.
pub fn content_digest(marker: &str) -> ContentDigest {
    use sha2::{Digest, Sha256};
    let hash = hex::encode(Sha256::digest(marker.as_bytes()));
    ContentDigest::parse(&format!("sha256:{}A=", &hash[..42])).unwrap()
}

/// The shared reader's verdict, as a test sets it.
#[derive(Debug, Clone, Copy)]
pub enum Check {
    Verified,
    Unchained,
    Legacy,
}

/// Stands in for the kernel verifier: answers what the test sets and counts its calls.
#[derive(Default)]
pub struct FakeNfe {
    pub answer: Mutex<Option<VerifiedNfe>>,
    pub calls: AtomicUsize,
    pub thread: Mutex<Option<std::thread::ThreadId>>,
}

impl FakeNfe {
    pub fn set(&self, check: Check, digest: &str) {
        let verdict = SignatureVerdict::Valid {
            signer: PersonDocument::new("11222333000181").unwrap(),
            chain: match check {
                Check::Verified => ChainTrust::Checked,
                Check::Legacy => ChainTrust::Legacy,
                Check::Unchained => ChainTrust::Unchecked,
            },
        };
        self.set_verdict(verdict, Some(content_digest(digest)));
    }

    pub fn set_verdict(&self, verdict: SignatureVerdict, digest: Option<ContentDigest>) {
        let issuer = PersonDocument::new("11222333000181").unwrap();
        *self.answer.lock().unwrap() = Some(VerifiedNfe {
            data: NfeData {
                kind: NfeKind::Nfe,
                model: 55,
                environment: Environment::Production,
                direction: NoteDirection::Outbound,
                access_key: AccessKey::new(NF_KEY).unwrap(),
                number: "780".to_string(),
                series: Some("12".to_string()),
                issued_on: date("2026-10-02"),
                issued_at: None,
                issuer: Party {
                    document: issuer,
                    name: "Fornecedor de Insumos".to_string(),
                    trade_name: None,
                    state_registration: None,
                    address: None,
                    phone: None,
                },
                recipient: None,
                total: 10_000,
                duplicatas: Duplicatas::None,
                nature: None,
                items: NoteItems::None,
                future_delivery: None,
                protocol: None,
                content_digest: digest,
            },
            verdict,
        });
    }
}

impl NfeReader for FakeNfe {
    fn read_verified(&self, _bytes: &[u8]) -> Result<VerifiedNfe, DomainError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.thread.lock().unwrap() = Some(std::thread::current().id());
        self.answer
            .lock()
            .unwrap()
            .clone()
            .ok_or(DomainError::Invalid {
                field: "file",
                message: "Este XML não é de uma NF-e.".to_string(),
            })
    }
}

pub struct Docs {
    pub pool: PgPool,
    pub kit: Kit,
    pub repositories: Repositories,
    pub nfe: Arc<FakeNfe>,
    pub fiscal: Arc<FakeFiscalNoteDirectory>,
    pub expense: Category,
    pub payroll: Category,
    pub account: Account,
}

pub fn body(bytes: Vec<u8>) -> ByteStream {
    futures_util::stream::once(async move { Ok(Bytes::from(bytes)) }).boxed()
}

pub fn form(doc_type: DocType, links: &[LinkTarget]) -> CreateForm {
    CreateForm {
        doc_type,
        fields: FieldInput::new(),
        description: None,
        links: links.to_vec(),
        captured_at: None,
        original_name: None,
        idempotency_key: Uuid::now_v7(),
        confirm_duplicate: false,
        confirm_unverified_signature: false,
        link_existing: false,
        upgrade_existing: false,
        refund: false,
    }
}

pub fn fields(pairs: &[(&str, &str)]) -> FieldInput {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), Some(value.to_string())))
        .collect()
}

pub fn saved(outcome: CreateOutcome) -> (DocumentAnswer, bool, bool) {
    match outcome {
        CreateOutcome::Saved {
            answer,
            created,
            linked_existing,
        } => (*answer, created, linked_existing),
        CreateOutcome::PossibleDuplicate { .. } => panic!("unexpected possible_duplicate"),
        CreateOutcome::ConflictingContent { .. } => panic!("unexpected conflicting_content"),
        CreateOutcome::VerifiedXmlAvailable { .. } => panic!("unexpected verified_xml_available"),
    }
}

impl Docs {
    pub async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        let repositories = pg_repositories(pool);
        let defaults = Category::defaults(kit.company_id).unwrap();
        let action = ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "company",
            kit.company_id,
        );
        repositories
            .categories
            .ensure_defaults(kit.company_id, &defaults, &action)
            .await
            .unwrap();
        let expense = defaults
            .iter()
            .find(|category| {
                category.kind() == CategoryKind::Expense && category.system_key().is_none()
            })
            .unwrap()
            .clone();
        let mut payroll = Category::new(
            kit.company_id,
            "Folha (teste de anexos)",
            CategoryKind::Expense,
        )
        .unwrap();
        payroll.mark_payroll(true).unwrap();
        let account = Account::new(
            kit.company_id,
            "Caixa",
            AccountKind::Cash,
            None,
            1_000_000,
            date("2026-01-01"),
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            kit.company_id,
        ));
        changes.categories.push(Stored::New(payroll.clone()));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(repositories.unit_of_work.commit(changes).await.unwrap());
        Self {
            pool: pool.clone(),
            kit,
            repositories,
            nfe: Arc::new(FakeNfe::default()),
            fiscal: Arc::new(FakeFiscalNoteDirectory::default()),
            expense,
            payroll,
            account,
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.kit.company_id
    }

    pub fn owner(&self) -> Actor {
        self.kit.owner()
    }

    pub fn clerk(&self) -> Actor {
        self.kit.member(&[
            "title:read",
            "settlement:read",
            "settlement:create",
            "title:update",
        ])
    }

    pub fn documents(&self) -> Documents {
        Documents {
            repositories: self.repositories.clone(),
            ports: self.kit.ports.clone(),
            file_storage: self.kit.storage.clone(),
            document_ports: DocumentPorts {
                fiscal_notes: self.fiscal.clone(),
                nfe: self.nfe.clone(),
            },
        }
    }

    pub async fn title_with(
        &self,
        kind: TitleKind,
        category: &Category,
        origin: TitleOrigin,
    ) -> Title {
        let title = Title::new(TitleDraft {
            company_id: self.company_id(),
            kind,
            partner_id: Some(self.kit.supplier),
            description: "Conta",
            category_id: category.id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-10-10"),
                amount: 100_000,
            }],
        })
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "title",
            title.id(),
        ));
        changes.titles.push(Stored::New(title.clone()));
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        title
    }

    pub async fn title(&self) -> Title {
        self.title_with(
            TitleKind::Payable,
            &self.expense.clone(),
            TitleOrigin::Manual,
        )
        .await
    }

    pub async fn payroll_title(&self) -> Title {
        self.title_with(
            TitleKind::Payable,
            &self.payroll.clone(),
            TitleOrigin::Manual,
        )
        .await
    }

    pub async fn settle(
        &self,
        title: &Title,
        amount: i64,
        interest: i64,
        discount: i64,
    ) -> Settlement {
        RegisterSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: self.account.id(),
                    amount,
                    interest,
                    discount,
                    settled_on: date("2026-10-12"),
                },
            )
            .await
            .unwrap()
            .data
    }

    pub async fn reverse(&self, settlement: &Settlement) {
        RemoveSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .stating_correction(Some(false))
            .handle(
                &self.owner(),
                RemoveSettlementRequest {
                    id: settlement.id(),
                    reason: "Lançada em duplicidade.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    pub async fn create(
        &self,
        actor: &Actor,
        form: CreateForm,
        bytes: Vec<u8>,
    ) -> Result<CreateOutcome, UseCaseError> {
        let usecase = CreateDocumentUseCase::new(self.documents());
        let permit = usecase.authorize(actor, form).await?;
        usecase.handle(actor, permit, body(bytes)).await
    }

    pub async fn attach(&self, form: CreateForm, bytes: Vec<u8>) -> DocumentAnswer {
        saved(self.create(&self.owner(), form, bytes).await.unwrap()).0
    }

    pub async fn receipt(
        &self,
        settlements: &[&Settlement],
        amount: i64,
        marker: &str,
    ) -> DocumentAnswer {
        let links: Vec<LinkTarget> = settlements
            .iter()
            .map(|settlement| LinkTarget::Settlement(settlement.id()))
            .collect();
        self.attach(
            CreateForm {
                fields: fields(&[("amount", &amount.to_string()), ("paid_on", "2026-10-12")]),
                ..form(DocType::Comprovante, &links)
            },
            pdf(marker),
        )
        .await
    }

    pub async fn audits(&self, action: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = $1",
        )
        .bind(action)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    pub async fn indicators(&self, title: &Title, actor: &Actor) -> (bool, bool, bool) {
        let summary = title_summaries(
            &self.repositories,
            self.kit.ports.partners.as_ref(),
            actor,
            &[title.id()],
        )
        .await
        .unwrap()
        .remove(&title.id())
        .unwrap();
        (
            summary.missing_receipt,
            summary.missing_invoice,
            summary.receipt_mismatch,
        )
    }

    pub async fn listed(&self, filter: TitleFilter) -> Vec<Uuid> {
        self.repositories
            .titles
            .list(
                self.company_id(),
                &filter,
                date("2026-11-05"),
                &PageRequest::new(None, Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(Title::id)
            .collect()
    }

    pub fn purger(&self) -> PurgeExpiredDocumentsUseCase {
        PurgeExpiredDocumentsUseCase::new(
            Arc::new(PgDocumentRepository::new(self.pool.clone())),
            self.repositories.write_idempotency.clone(),
            self.kit.storage.clone(),
        )
    }

    pub fn system(&self) -> Actor {
        Actor::system(None, self.company_id())
    }

    pub async fn version_keys(&self, document_id: Uuid) -> Vec<String> {
        self.repositories
            .documents
            .versions(self.company_id(), document_id)
            .await
            .unwrap()
            .iter()
            .flat_map(|version| version.keys())
            .collect()
    }
}

fn is_rule(result: &Result<impl Sized, UseCaseError>, expected: &str) -> bool {
    matches!(result, Err(UseCaseError::Domain(DomainError::Rule { code, .. })) if *code == expected)
}

#[sqlx::test(migrations = false)]
async fn a_receipt_is_attached_to_a_settlement_with_its_fields_file_and_audit(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 50_000, 0, 0).await;

    let answer = docs
        .attach(
            CreateForm {
                fields: fields(&[
                    ("amount", "50000"),
                    ("transaction_id", "e123abc"),
                    ("paid_on", "2026-10-12"),
                ]),
                original_name: OriginalName::new("C:\\fotos\\recibo_João.pdf"),
                ..form(
                    DocType::Comprovante,
                    &[LinkTarget::Settlement(settlement.id())],
                )
            },
            pdf("a"),
        )
        .await;

    let view = &answer.view;
    assert_eq!(view.document.doc_type(), DocType::Comprovante);
    assert_eq!(
        view.satellite.as_ref().unwrap().proof_amount(),
        Some(50_000)
    );
    assert_eq!(
        view.satellite
            .as_ref()
            .unwrap()
            .transaction_id()
            .unwrap()
            .as_str(),
        "E123ABC"
    );
    assert_eq!(
        view.current.original_name.as_ref().unwrap().as_str(),
        "recibo_João.pdf"
    );
    assert!(answer.file_name.starts_with("comprovante-2026-"));
    assert!(docs.kit.storage.object(&view.current.key()).is_some());
    assert_eq!(docs.audits("finance.document.create").await, 1);
    let search: String = sqlx::query_scalar(
        "SELECT original_name_search FROM finance.document_versions WHERE id = $1",
    )
    .bind(view.current.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(search, "recibo joao pdf");
    assert_eq!(
        docs.indicators(&title, &docs.owner()).await,
        (false, true, false)
    );
}

#[sqlx::test(migrations = false)]
async fn one_pix_links_five_settlements_in_one_request_and_the_file_is_stored_once(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let mut settlements = Vec::new();
    for _ in 0..5 {
        let title = docs.title().await;
        settlements.push(docs.settle(&title, 10_000, 0, 0).await);
    }
    let refs: Vec<&Settlement> = settlements.iter().collect();

    let answer = docs.receipt(&refs, 50_000, "pix").await;

    assert_eq!(answer.view.visible_links().count(), 5);
    assert_eq!(docs.kit.storage.keys().len(), 1);
    assert_eq!(docs.audits("finance.document.create").await, 1);
    assert_eq!(docs.audits("finance.document.link").await, 4);
    assert!(answer.divergence().is_none());
}

#[sqlx::test(migrations = false)]
async fn one_receipt_across_three_settlements_compares_with_their_effective_sum(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let first = docs.settle(&title, 10_000, 500, 0).await;
    let second = docs.settle(&title, 10_000, 0, 200).await;
    let third = docs.settle(&title, 10_000, 0, 0).await;

    let exact = docs
        .receipt(&[&first, &second, &third], 30_300, "exact")
        .await;
    assert!(exact.divergence().is_none());
    assert!(!docs.indicators(&title, &docs.owner()).await.2);

    let other_title = docs.title().await;
    let other = docs.settle(&other_title, 10_000, 0, 0).await;
    let wrong = docs.receipt(&[&other], 9_999, "wrong").await;
    let (amount, linked) = wrong.divergence().unwrap();
    assert_eq!((amount, linked.total), (9_999, 10_000));
    assert!(docs.indicators(&other_title, &docs.owner()).await.2);
    assert_eq!(
        docs.listed(TitleFilter {
            mismatch: true,
            ..TitleFilter::default()
        })
        .await,
        [other_title.id()]
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversed_settlement_keeps_its_receipt_and_no_longer_counts(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let paid = docs.settle(&title, 10_000, 0, 0).await;
    let reversed = docs.settle(&title, 5_000, 0, 0).await;
    docs.receipt(&[&paid], 10_000, "paid").await;
    let kept = docs.receipt(&[&reversed], 1, "reversed").await;
    assert!(docs.indicators(&title, &docs.owner()).await.2);

    docs.reverse(&reversed).await;

    let view = GetDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), kept.view.document.id())
        .await
        .unwrap();
    assert!(
        view.view
            .visible_links()
            .all(|link| link.settlement_reversed)
    );
    assert!(view.divergence().is_none());
    assert_eq!(
        docs.indicators(&title, &docs.owner()).await,
        (false, true, false)
    );
    assert_eq!(
        docs.listed(TitleFilter {
            receipt: Some(Presence::With),
            ..TitleFilter::default()
        })
        .await,
        [title.id()]
    );
    assert!(
        docs.listed(TitleFilter {
            receipt: Some(Presence::Without),
            ..TitleFilter::default()
        })
        .await
        .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_receipt_and_invoice_filters_follow_the_documents_at_once(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let unpaid = docs.title().await;
    let paid = docs.title().await;
    let settlement = docs.settle(&paid, 10_000, 0, 0).await;
    let without = |presence| TitleFilter {
        receipt: Some(presence),
        ..TitleFilter::default()
    };
    assert_eq!(docs.listed(without(Presence::Without)).await, [paid.id()]);
    assert!(docs.listed(without(Presence::With)).await.is_empty());

    docs.receipt(&[&settlement], 10_000, "r").await;
    assert_eq!(docs.listed(without(Presence::With)).await, [paid.id()]);
    assert!(docs.listed(without(Presence::Without)).await.is_empty());

    let invoice = |presence| TitleFilter {
        invoice: Some(presence),
        ..TitleFilter::default()
    };
    assert_eq!(docs.listed(invoice(Presence::Without)).await.len(), 2);
    docs.attach(
        CreateForm {
            fields: fields(&[("number", "12")]),
            ..form(DocType::NotaFiscal, &[LinkTarget::Title(unpaid.id())])
        },
        pdf("nf"),
    )
    .await;
    assert_eq!(docs.listed(invoice(Presence::With)).await, [unpaid.id()]);
    assert_eq!(docs.listed(invoice(Presence::Without)).await, [paid.id()]);
}

#[sqlx::test(migrations = false)]
async fn sem_nota_fiscal_counts_an_issued_note_for_the_sale_and_an_imported_note_on_the_title(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let sale_id = Uuid::now_v7();
    let category = Category::new(docs.company_id(), "Venda avulsa", CategoryKind::Income).unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "category",
        category.id(),
    ));
    changes.categories.push(Stored::New(category.clone()));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    let sale = docs
        .title_with(TitleKind::Receivable, &category, TitleOrigin::Sale(sale_id))
        .await;
    let manual = docs.title().await;
    assert!(docs.indicators(&sale, &docs.owner()).await.1);
    let project = ProjectFiscalNoteUseCase::new(docs.repositories.documents.clone());
    let sale_note = Uuid::now_v7();
    let note =
        |invoice_id: Uuid, operation: &str, operation_id: Uuid, version: i64, status: &str| {
            FiscalNoteChanged {
                company_id: docs.company_id(),
                invoice_id,
                access_key: None,
                direction: "issued".to_string(),
                status: status.to_string(),
                operation: Some(operation.to_string()),
                operation_id: Some(operation_id),
                version,
                issued_on: None,
                replay: false,
                number: None,
                homologation: false,
            }
        };

    assert!(
        project
            .handle(
                &docs.system(),
                &note(sale_note, "sale", sale_id, 2, "active")
            )
            .await
            .unwrap()
    );
    assert!(
        project
            .handle(
                &docs.system(),
                &note(Uuid::now_v7(), "title", manual.id(), 1, "active")
            )
            .await
            .unwrap()
    );

    assert!(!docs.indicators(&sale, &docs.owner()).await.1);
    assert!(!docs.indicators(&manual, &docs.owner()).await.1);
    let listed = TitleDocumentsUseCase::new(docs.documents())
        .handle(&docs.owner(), sale.id())
        .await
        .unwrap();
    assert_eq!(listed.fiscal_notes, [(sale_note, None)]);
    assert!(
        !project
            .handle(
                &docs.system(),
                &note(sale_note, "sale", sale_id, 1, "inactive")
            )
            .await
            .unwrap(),
        "an older version changes nothing"
    );
    assert!(!docs.indicators(&sale, &docs.owner()).await.1);
    assert!(
        project
            .handle(
                &docs.system(),
                &note(sale_note, "sale", sale_id, 3, "inactive")
            )
            .await
            .unwrap()
    );
    assert!(docs.indicators(&sale, &docs.owner()).await.1);
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_on_the_same_target_answer_the_existing_document(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let links = [LinkTarget::Title(title.id())];
    let first = docs
        .attach(form(DocType::Boleto, &links), pdf("same"))
        .await;

    let (again, created, _) = saved(
        docs.create(&docs.owner(), form(DocType::Boleto, &links), pdf("same"))
            .await
            .unwrap(),
    );

    assert!(!created);
    assert_eq!(again.view.document.id(), first.view.document.id());
    assert_eq!(docs.kit.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_on_another_target_warn_and_confirming_keeps_the_warning(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let original = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Title(first.id())]),
            pdf("dup"),
        )
        .await;

    let warned = docs
        .create(
            &docs.clerk(),
            form(DocType::Outro, &[LinkTarget::Title(second.id())]),
            pdf("dup"),
        )
        .await
        .unwrap();
    let CreateOutcome::PossibleDuplicate {
        duplicates,
        restricted_count,
    } = warned
    else {
        panic!("expected a possible duplicate");
    };
    assert_eq!(duplicates.len(), 1);
    assert_eq!(duplicates[0].document_id, original.view.document.id());
    assert_eq!(restricted_count, 0);
    assert_eq!(docs.kit.storage.keys().len(), 1);

    let (kept, created, _) = saved(
        docs.create(
            &docs.clerk(),
            CreateForm {
                confirm_duplicate: true,
                ..form(DocType::Outro, &[LinkTarget::Title(second.id())])
            },
            pdf("dup"),
        )
        .await
        .unwrap(),
    );
    assert!(created);
    assert_eq!(kept.duplicates.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_eleventh_document_on_a_target_answers_attachment_limit(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    for index in 0..10 {
        docs.attach(
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf(&index.to_string()),
        )
        .await;
    }

    let eleventh = docs
        .create(
            &docs.owner(),
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf("eleventh"),
        )
        .await;

    assert!(is_rule(&eleventh, "attachment_limit"));
}

#[sqlx::test(migrations = false)]
async fn permissions_follow_decision_8_and_another_company_sees_nothing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;

    let editor = docs.kit.member(&["title:read", "title:update"]);
    let on_settlement = docs
        .create(
            &editor,
            form(
                DocType::Comprovante,
                &[LinkTarget::Settlement(settlement.id())],
            ),
            pdf("x"),
        )
        .await;
    assert!(matches!(on_settlement, Err(UseCaseError::Forbidden(_))));
    let (answer, _, _) = saved(
        docs.create(
            &editor,
            form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
            pdf("boleto"),
        )
        .await
        .unwrap(),
    );
    let reader_only = docs.kit.member(&["settlement:read"]);
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&reader_only, answer.view.document.id())
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    let stranger = crate::application::usecases::fixtures::owner(Uuid::now_v7());
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&stranger, answer.view.document.id())
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    assert!(matches!(
        DocumentFileUseCase::new(docs.documents())
            .handle(
                &stranger,
                answer.view.document.id(),
                crate::application::usecases::document::read::Bytes::Current
            )
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    assert!(matches!(
        UnlinkDocumentUseCase::new(docs.documents())
            .handle(
                &editor,
                answer.view.document.id(),
                answer.view.links[0].link.id
            )
            .await,
        Err(UseCaseError::Forbidden(_))
    ));
    assert!(matches!(
        VersionsUseCase::new(docs.documents())
            .handle(&docs.clerk(), answer.view.document.id())
            .await,
        Err(UseCaseError::Forbidden("owner"))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_reversed_settlement_refuses_a_new_receipt(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    docs.reverse(&settlement).await;

    let refused = docs
        .create(
            &docs.owner(),
            form(DocType::Recibo, &[LinkTarget::Settlement(settlement.id())]),
            pdf("late"),
        )
        .await;

    assert!(is_rule(&refused, "settlement_reversed"));
    assert!(docs.kit.storage.keys().is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_idempotency_key_replays_the_saved_document_and_refuses_another_file(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let key = Uuid::now_v7();
    let owner = docs.owner();
    let user = owner.user_id().unwrap();
    let actor = Actor::user(None, user, docs.company_id(), true, BTreeSet::new());
    let keyed = |marker: &str| {
        (
            CreateForm {
                idempotency_key: key,
                ..form(DocType::Pedido, &[LinkTarget::Title(title.id())])
            },
            pdf(marker),
        )
    };
    let (form_one, bytes_one) = keyed("one");
    let (first, created, _) = saved(docs.create(&actor, form_one, bytes_one).await.unwrap());
    assert!(created);

    let (form_again, bytes_again) = keyed("one");
    let (again, created, _) = saved(docs.create(&actor, form_again, bytes_again).await.unwrap());
    assert!(!created);
    assert_eq!(again.view.document.id(), first.view.document.id());

    let (form_other, bytes_other) = keyed("other");
    let reused = docs.create(&actor, form_other, bytes_other).await;
    assert!(is_rule(&reused, "idempotency_key_reused"));
    assert_eq!(docs.kit.storage.keys().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_key_and_a_member_with_the_same_id_and_idempotency_key_do_not_collide(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let id = Uuid::now_v7();
    let key = Uuid::now_v7();
    let granted: BTreeSet<String> = ["title:read", "title:update"]
        .iter()
        .map(|value| value.to_string())
        .collect();
    let member = Actor::user(None, id, docs.company_id(), false, granted.clone());
    let integration = Actor::integration(None, id, docs.company_id(), granted);
    let keyed = |marker: &str| {
        (
            CreateForm {
                idempotency_key: key,
                ..form(DocType::Pedido, &[LinkTarget::Title(title.id())])
            },
            pdf(marker),
        )
    };

    let (form_one, bytes_one) = keyed("member");
    let (by_member, created, _) = saved(docs.create(&member, form_one, bytes_one).await.unwrap());
    assert!(created);

    // ADR 0018 G-7: the same id and key under the other caller kind is another attempt.
    let (form_two, bytes_two) = keyed("integration");
    let (by_key, created, _) = saved(
        docs.create(&integration, form_two, bytes_two)
            .await
            .unwrap(),
    );
    assert!(created, "neither a replay nor idempotency_key_reused");
    assert_ne!(by_key.view.document.id(), by_member.view.document.id());

    // Each caller still replays its own attempt.
    let (form_again, bytes_again) = keyed("integration");
    let (again, created, _) = saved(
        docs.create(&integration, form_again, bytes_again)
            .await
            .unwrap(),
    );
    assert!(!created);
    assert_eq!(again.view.document.id(), by_key.view.document.id());
    let (form_again, bytes_again) = keyed("member");
    let (again, created, _) = saved(docs.create(&member, form_again, bytes_again).await.unwrap());
    assert!(!created);
    assert_eq!(again.view.document.id(), by_member.view.document.id());

    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT caller_kind FROM finance.document_idempotency
         WHERE company_id = $1 AND caller_id = $2 AND key = $3 ORDER BY caller_kind",
    )
    .bind(docs.company_id())
    .bind(id)
    .bind(key)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kinds, ["integration", "user"]);
}

#[sqlx::test(migrations = false)]
async fn a_member_without_folha_sees_correct_indicators_on_a_payroll_account_with_a_restricted_receipt_and_an_empty_documents_list(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let title = docs.payroll_title().await;
    let with_receipt = docs.settle(&title, 10_000, 0, 0).await;
    docs.settle(&title, 5_000, 0, 0).await;
    let receipt = docs.receipt(&[&with_receipt], 9_000, "salary").await;
    let member = docs.clerk();

    assert_eq!(docs.indicators(&title, &member).await, (true, true, true));
    for filter in [
        TitleFilter {
            receipt: Some(Presence::Without),
            ..TitleFilter::default()
        },
        TitleFilter {
            mismatch: true,
            ..TitleFilter::default()
        },
    ] {
        assert_eq!(docs.listed(filter).await, [title.id()]);
    }
    let summary = title_summaries(
        &docs.repositories,
        docs.kit.ports.partners.as_ref(),
        &member,
        &[title.id()],
    )
    .await
    .unwrap()[&title.id()];
    assert!(summary.payroll && summary.documents_restricted);
    assert_eq!(summary.documents_count, None);
    let listed = TitleDocumentsUseCase::new(docs.documents())
        .handle(&member, title.id())
        .await
        .unwrap();
    assert!(listed.own.is_empty() && listed.documents_restricted);
    assert!(
        listed
            .settlements
            .iter()
            .all(|block| block.documents.is_none())
    );
    let id = receipt.view.document.id();
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&member, id)
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    assert!(matches!(
        DocumentFileUseCase::new(docs.documents())
            .handle(
                &member,
                id,
                crate::application::usecases::document::read::Bytes::Current
            )
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    let (found, restricted_count) = DuplicatesUseCase::new(docs.documents())
        .handle(
            &member,
            DuplicatesRequest {
                sha256: Some(receipt.view.current.sha256.clone()),
                access_key: None,
                transaction_id: None,
            },
        )
        .await
        .unwrap();
    assert!(found.is_empty());
    assert_eq!(restricted_count, 0);

    for viewer in [
        docs.owner(),
        docs.kit
            .member(&["title:read", "settlement:read", "payroll:read"]),
    ] {
        let all = TitleDocumentsUseCase::new(docs.documents())
            .handle(&viewer, title.id())
            .await
            .unwrap();
        assert!(!all.documents_restricted);
        let shown: usize = all
            .settlements
            .iter()
            .map(|block| block.documents.as_ref().unwrap().len())
            .sum();
        assert_eq!(shown, 1);
        let answer = GetDocumentUseCase::new(docs.documents())
            .handle(&viewer, id)
            .await
            .unwrap();
        assert!(answer.divergence().is_some());
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_is_attached_to_a_payroll_bill_by_who_may_not_see_the_pay(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.payroll_title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let carla = docs.kit.member(&[
        "title:read",
        "settlement:read",
        "settlement:create",
        WITHOUT_PAY,
    ]);

    for (doc_type, target, entity) in [
        (DocType::Outro, LinkTarget::Title(title.id()), "title"),
        (
            DocType::Comprovante,
            LinkTarget::Settlement(settlement.id()),
            "settlement",
        ),
    ] {
        let refused = async |actor: &Actor| {
            docs.create(actor, form(doc_type, &[target]), pdf("salary"))
                .await
                .err()
        };
        assert!(
            matches!(refused(&carla).await, Some(UseCaseError::NotFound(found)) if found == entity)
        );
        assert!(matches!(
            refused(&docs.clerk()).await,
            Some(UseCaseError::Forbidden("payroll:read"))
        ));
    }
}

#[sqlx::test(migrations = false)]
async fn a_document_linked_to_a_payroll_and_a_normal_title_is_hidden_under_both_for_a_member_without_folha(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    let shared = docs
        .attach(
            form(
                DocType::Outro,
                &[
                    LinkTarget::Title(payroll.id()),
                    LinkTarget::Title(normal.id()),
                ],
            ),
            pdf("shared"),
        )
        .await;
    let member = docs.clerk();

    let listed = TitleDocumentsUseCase::new(docs.documents())
        .handle(&member, normal.id())
        .await
        .unwrap();
    assert!(listed.own.is_empty());
    assert!(listed.documents_restricted);
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&member, shared.view.document.id())
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    let list = ListDocumentsUseCase::new(docs.documents())
        .handle(&member, ListDocumentsRequest::default())
        .await
        .unwrap();
    assert!(list.data.is_empty());
    let summary = title_summaries(
        &docs.repositories,
        docs.kit.ports.partners.as_ref(),
        &member,
        &[normal.id()],
    )
    .await
    .unwrap()[&normal.id()];
    assert_eq!(summary.documents_count, None);
    assert_eq!(
        ListDocumentsUseCase::new(docs.documents())
            .handle(&docs.owner(), ListDocumentsRequest::default())
            .await
            .unwrap()
            .data
            .len(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn a_note_key_held_by_a_restricted_document_answers_restricted_note(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    docs.attach(
        CreateForm {
            fields: fields(&[("access_key", NF_KEY)]),
            ..form(DocType::NotaFiscal, &[LinkTarget::Title(payroll.id())])
        },
        pdf("payroll-note"),
    )
    .await;

    let refused = docs
        .create(
            &docs.clerk(),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(normal.id())])
            },
            pdf("same-note"),
        )
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Conflict {
            code: "restricted_note",
            ..
        })
    ));
    assert_eq!(docs.kit.storage.keys().len(), 1);
    let (linked, created, linked_existing) = saved(
        docs.create(
            &docs.owner(),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(normal.id())])
            },
            pdf("owner-note"),
        )
        .await
        .unwrap(),
    );
    assert!(!created && linked_existing);
    assert_eq!(linked.view.visible_links().count(), 2);
}

#[sqlx::test(migrations = false)]
async fn unlinking_the_payroll_link_keeps_the_document_restricted(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    let shared = docs
        .attach(
            form(
                DocType::Contrato,
                &[
                    LinkTarget::Title(payroll.id()),
                    LinkTarget::Title(normal.id()),
                ],
            ),
            pdf("contract"),
        )
        .await;
    let payroll_link = shared
        .view
        .links
        .iter()
        .find(|link| link.link.target == LinkTarget::Title(payroll.id()))
        .unwrap()
        .link
        .id;

    let response = UnlinkDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), shared.view.document.id(), payroll_link)
        .await
        .unwrap();

    assert_eq!(response.outcome, UnlinkOutcome::Kept);
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&docs.clerk(), shared.view.document.id())
            .await,
        Err(UseCaseError::NotFound(_))
    ));
    let view = GetDocumentUseCase::new(docs.documents())
        .handle(&docs.owner(), shared.view.document.id())
        .await
        .unwrap();
    assert!(view.view.restricted);
}

#[sqlx::test(migrations = false)]
async fn unlinking_the_last_link_purges_an_outro_and_retains_the_others(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let other = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            pdf("outro"),
        )
        .await;
    let boleto = docs
        .attach(
            form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
            pdf("boleto"),
        )
        .await;
    let unlink = UnlinkDocumentUseCase::new(docs.documents());

    let purged = unlink
        .handle(
            &docs.owner(),
            other.view.document.id(),
            other.view.links[0].link.id,
        )
        .await
        .unwrap();
    let retained = unlink
        .handle(
            &docs.owner(),
            boleto.view.document.id(),
            boleto.view.links[0].link.id,
        )
        .await
        .unwrap();

    assert_eq!(
        (purged.last_link, purged.outcome),
        (true, UnlinkOutcome::Purged)
    );
    assert_eq!(retained.outcome, UnlinkOutcome::Retained);
    assert!(docs.kit.storage.object(&other.view.current.key()).is_none());
    assert!(
        docs.kit
            .storage
            .object(&boleto.view.current.key())
            .is_some()
    );
    let stamped: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
        "SELECT objects_deleted_at FROM finance.document_versions WHERE id = $1",
    )
    .bind(other.view.current.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stamped.is_some());
    assert_eq!(docs.audits("finance.document.purge").await, 1);
    assert_eq!(docs.audits("finance.document.unlink").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_receipt_whose_only_settlement_is_reversed_stays_listed_and_is_never_purged(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let other = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Settlement(settlement.id())]),
            pdf("outro"),
        )
        .await;
    let payroll = docs.payroll_title().await;
    let salary = docs.settle(&payroll, 10_000, 0, 0).await;
    let proof = docs.receipt(&[&salary], 10_000, "salary").await;

    docs.reverse(&settlement).await;
    docs.reverse(&salary).await;
    let report = docs
        .purger()
        .handle(&docs.system(), date("2045-01-01"))
        .await
        .unwrap();

    assert_eq!(report.purged, 0);
    for answer in [&other, &proof] {
        let view = GetDocumentUseCase::new(docs.documents())
            .handle(&docs.owner(), answer.view.document.id())
            .await
            .unwrap();
        assert!(
            view.view
                .visible_links()
                .all(|link| link.settlement_reversed)
        );
        assert!(
            docs.kit
                .storage
                .object(&answer.view.current.key())
                .is_some()
        );
    }
    assert!(matches!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&docs.clerk(), proof.view.document.id())
            .await,
        Err(UseCaseError::NotFound(_))
    ));
}

async fn retained_after_title_removal(docs: &Docs, doc_type: DocType) -> DocumentAnswer {
    let title = docs.title().await;
    let answer = docs
        .attach(
            CreateForm {
                fields: if doc_type == DocType::Boleto {
                    fields(&[("due_on", "2020-01-10")])
                } else {
                    FieldInput::new()
                },
                ..form(doc_type, &[LinkTarget::Title(title.id())])
            },
            pdf(&format!("{doc_type}-{}", Uuid::now_v7())),
        )
        .await;
    RemoveTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), RemoveTitleRequest { id: title.id() })
        .await
        .unwrap();
    answer
}

#[sqlx::test(migrations = false)]
async fn the_job_purges_outro_at_once_and_the_others_after_retention(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let other = retained_after_title_removal(&docs, DocType::Outro).await;
    let boleto = retained_after_title_removal(&docs, DocType::Boleto).await;

    let first = docs
        .purger()
        .handle(&docs.system(), date("2025-01-10"))
        .await
        .unwrap();
    assert_eq!(
        first.purged, 1,
        "outro at once; the boleto is kept until 2025-01-10"
    );
    assert!(docs.kit.storage.object(&other.view.current.key()).is_none());
    assert!(
        docs.kit
            .storage
            .object(&boleto.view.current.key())
            .is_some()
    );

    let later = docs
        .purger()
        .handle(&docs.system(), date("2026-11-06"))
        .await
        .unwrap();
    assert_eq!(later.purged, 1);
    let row: (Option<String>, bool) = sqlx::query_as(
        "SELECT v.original_name, NOT EXISTS (SELECT 1 FROM finance.document_boletos b
                                              WHERE b.document_id = v.document_id)
         FROM finance.document_versions v WHERE v.id = $1",
    )
    .bind(boleto.view.current.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, (None, true));
    let again = docs
        .purger()
        .handle(&docs.system(), date("2026-11-06"))
        .await
        .unwrap();
    assert_eq!(again.purged, 0);
}

#[sqlx::test(migrations = false)]
async fn a_relink_committed_during_the_purge_keeps_the_files(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let note = retained_after_title_removal(&docs, DocType::Outro).await;
    let id = note.view.document.id();
    let repository = PgDocumentRepository::new(pool.clone());
    let candidates = repository
        .purge_candidates(date("2026-11-06"), date("2021-11-05"), None, 500)
        .await
        .unwrap();
    assert_eq!(candidates, [(docs.company_id(), id)]);

    let holder = pool.clone();
    let mut relink = holder.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.documents WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *relink)
        .await
        .unwrap();
    let action = |document: &crate::enterprise::entities::document::Document,
                  versions: &[crate::enterprise::entities::document::DocumentVersion],
                  restricted: bool| {
        crate::application::usecases::document::link::purge_action(
            &docs.system(),
            document,
            versions,
            restricted,
        )
    };
    let locked = repository
        .purge(
            docs.company_id(),
            id,
            date("2026-11-06"),
            date("2021-11-05"),
            &action,
        )
        .await
        .unwrap();
    assert!(
        locked.is_none(),
        "SKIP LOCKED leaves a document another transaction holds"
    );
    let title = docs.title().await;
    sqlx::query(
        "INSERT INTO finance.document_links
           (id, company_id, document_id, doc_type, target, title_id, linked_by, linked_at)
         VALUES ($1, $2, $3, 'outro', 'title', $4, $5, now())",
    )
    .bind(Uuid::now_v7())
    .bind(docs.company_id())
    .bind(id)
    .bind(title.id())
    .bind(Uuid::now_v7())
    .execute(&mut *relink)
    .await
    .unwrap();
    relink.commit().await.unwrap();

    let rechecked = repository
        .purge(
            docs.company_id(),
            id,
            date("2026-11-06"),
            date("2021-11-05"),
            &action,
        )
        .await
        .unwrap();

    assert!(
        rechecked.is_none(),
        "the re-check under the lock sees the new link"
    );
    assert!(docs.kit.storage.object(&note.view.current.key()).is_some());
    assert!(
        GetDocumentUseCase::new(docs.documents())
            .handle(&docs.owner(), id)
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = false)]
async fn a_failed_object_delete_is_retried_by_the_next_run(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let note = retained_after_title_removal(&docs, DocType::Outro).await;
    docs.kit.storage.fail_deletes(true);

    let first = docs
        .purger()
        .handle(&docs.system(), date("2026-11-06"))
        .await
        .unwrap();

    assert_eq!((first.purged, first.failures.len()), (1, 1));
    assert!(docs.kit.storage.object(&note.view.current.key()).is_some());
    let pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.document_versions
         WHERE purged_at IS NOT NULL AND objects_deleted_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pending, 1);

    docs.kit.storage.fail_deletes(false);
    let second = docs
        .purger()
        .handle(&docs.system(), date("2026-11-07"))
        .await
        .unwrap();

    assert_eq!((second.purged, second.objects_retried), (0, 1));
    assert!(second.failures.is_empty());
    assert!(docs.kit.storage.object(&note.view.current.key()).is_none());
}

#[sqlx::test(migrations = false)]
async fn purging_a_title_with_a_reversed_settlement_that_has_a_receipt_unlinks_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let proof = docs.receipt(&[&settlement], 10_000, "proof").await;
    let boleto = docs
        .attach(
            form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
            pdf("boleto"),
        )
        .await;
    docs.reverse(&settlement).await;

    PurgeTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), PurgeTitleRequest { id: title.id() })
        .await
        .unwrap();

    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.document_links")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 0);
    assert_eq!(docs.audits("finance.document.unlink").await, 2);
    for answer in [&proof, &boleto] {
        assert!(matches!(
            GetDocumentUseCase::new(docs.documents())
                .handle(&docs.owner(), answer.view.document.id())
                .await,
            Err(UseCaseError::NotFound(_))
        ));
    }
}

#[sqlx::test(migrations = false)]
async fn a_link_to_another_companys_title_is_refused_by_the_database(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let own = docs.title().await;
    let document = docs
        .attach(
            form(DocType::Outro, &[LinkTarget::Title(own.id())]),
            pdf("mine"),
        )
        .await;
    let foreign = Kit::new();
    let theirs_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.titles (id, company_id, kind, partner_id, description, category_id,
                                     origin, created_at)
         VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', now())",
    )
    .bind(theirs_id)
    .bind(foreign.company_id)
    .bind(foreign.supplier)
    .bind(docs.expense.id())
    .execute(&pool)
    .await
    .unwrap();

    let crossed = sqlx::query(
        "INSERT INTO finance.document_links
           (id, company_id, document_id, doc_type, target, title_id, linked_by, linked_at)
         VALUES ($1, $2, $3, 'outro', 'title', $4, $5, now())",
    )
    .bind(Uuid::now_v7())
    .bind(docs.company_id())
    .bind(document.view.document.id())
    .bind(theirs_id)
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();

    assert_eq!(
        crossed.as_database_error().unwrap().constraint(),
        Some("document_links_title_fkey")
    );
}

#[sqlx::test(migrations = false)]
async fn an_attached_xml_verified_without_the_chain_needs_confirmation_and_is_marked_not_verified(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.nfe.set(Check::Unchained, "digest-a");
    let links = [LinkTarget::Title(title.id())];

    let refused = docs
        .create(&docs.owner(), form(DocType::NotaFiscal, &links), xml("a"))
        .await;
    assert!(is_rule(&refused, "signature_not_verified"));
    assert!(docs.kit.storage.keys().is_empty());

    let kept = docs
        .attach(
            CreateForm {
                confirm_unverified_signature: true,
                ..form(DocType::NotaFiscal, &links)
            },
            xml("a"),
        )
        .await;
    let invoice = kept
        .view
        .satellite
        .as_ref()
        .unwrap()
        .invoice()
        .unwrap()
        .clone();
    assert_eq!(
        invoice.signature,
        Some(crate::enterprise::entities::document::SignatureStatus::ValidUnchained)
    );
    assert_eq!(invoice.access_key.unwrap().as_str(), NF_KEY);
    assert_eq!(kept.view.current.media.as_str(), "xml");
    assert_eq!(
        kept.view.satellite.as_ref().unwrap().locked_fields().len(),
        8
    );
    assert!(!docs.indicators(&title, &docs.owner()).await.1);
}

#[sqlx::test(migrations = false)]
async fn attachments_and_import_share_read_verified(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.nfe.set(Check::Verified, "digest");

    let answer = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())]),
            xml("x"),
        )
        .await;

    assert_eq!(docs.nfe.calls.load(Ordering::SeqCst), 1);
    let invoice = answer
        .view
        .satellite
        .as_ref()
        .unwrap()
        .invoice()
        .unwrap()
        .clone();
    assert_eq!(invoice.number.as_deref(), Some("780"));
    assert_eq!(
        invoice.issuer_name.as_deref(),
        Some("Fornecedor de Insumos")
    );
    assert_eq!(
        invoice.content_digest.as_deref(),
        Some(content_digest("digest").as_str())
    );
    docs.attach(
        form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
        pdf("pdf"),
    )
    .await;
    assert_eq!(
        docs.nfe.calls.load(Ordering::SeqCst),
        1,
        "only XML reaches the reader"
    );
    let refused = docs
        .create(
            &docs.owner(),
            form(DocType::Boleto, &[LinkTarget::Title(title.id())]),
            xml("b"),
        )
        .await;
    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            ..
        }))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_different_content_digest_for_the_same_key_is_flagged_as_conflicting_content(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let verified = Check::Verified;
    docs.nfe.set(verified, "digest-one");
    let original = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())]),
            xml("one"),
        )
        .await;
    docs.nfe.set(verified, "digest-two");

    let conflict = docs
        .create(
            &docs.owner(),
            form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())]),
            xml("two"),
        )
        .await
        .unwrap();

    let CreateOutcome::ConflictingContent { existing, message } = conflict else {
        panic!("expected conflicting_content");
    };
    assert_eq!(existing.unwrap().0, original.view.document.id());
    assert_eq!(
        message,
        "O conteúdo deste XML é diferente da nota já cadastrada com esta chave."
    );
    assert_eq!(docs.audits("finance.document.conflict_detected").await, 1);
    assert_eq!(docs.kit.storage.keys().len(), 1);
    let (linked, _, linked_existing) = saved(
        docs.create(
            &docs.owner(),
            CreateForm {
                link_existing: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            xml("two"),
        )
        .await
        .unwrap(),
    );
    assert!(linked_existing);
    assert_eq!(linked.view.document.id(), original.view.document.id());

    docs.fiscal.insert(
        docs.company_id(),
        NF_KEY,
        FiscalNoteRef {
            invoice_id: Uuid::now_v7(),
            direction: "received".to_string(),
            active: true,
            content_digest: Some(content_digest("digest-fiscal")),
        },
    );
    let third = docs.title().await;
    let typed_same_key = docs
        .create(
            &docs.owner(),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(third.id())])
            },
            pdf("typed"),
        )
        .await
        .unwrap();
    assert!(matches!(
        typed_same_key,
        CreateOutcome::Saved {
            linked_existing: true,
            ..
        }
    ));
}

#[sqlx::test(migrations = false)]
async fn a_verified_xml_upgrades_an_unverified_note_document_with_an_audited_replace(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let typed = docs
        .attach(
            CreateForm {
                fields: fields(&[("access_key", NF_KEY), ("number", "780")]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())])
            },
            pdf("typed"),
        )
        .await;
    docs.nfe.set(Check::Verified, "digest");
    let links = [LinkTarget::Title(second.id())];

    let offered = docs
        .create(
            &docs.owner(),
            form(DocType::NotaFiscal, &links),
            xml("verified"),
        )
        .await
        .unwrap();
    assert!(matches!(
        offered,
        CreateOutcome::VerifiedXmlAvailable { .. }
    ));

    let (upgraded, _, linked_existing) = saved(
        docs.create(
            &docs.owner(),
            CreateForm {
                upgrade_existing: true,
                ..form(DocType::NotaFiscal, &links)
            },
            xml("verified"),
        )
        .await
        .unwrap(),
    );

    assert!(linked_existing);
    assert_eq!(upgraded.view.document.id(), typed.view.document.id());
    assert_eq!(upgraded.view.current.number, 2);
    assert_eq!(upgraded.view.current.media.as_str(), "xml");
    let invoice = upgraded
        .view
        .satellite
        .as_ref()
        .unwrap()
        .invoice()
        .unwrap()
        .clone();
    assert_eq!(
        invoice.signature,
        Some(crate::enterprise::entities::document::SignatureStatus::Valid)
    );
    assert_eq!(upgraded.view.visible_links().count(), 2);
    let reason: String = sqlx::query_scalar(
        "SELECT payload->'payload'->'after'->>'reason' FROM outbox.events
         WHERE payload->'payload'->>'action' = 'finance.document.replace'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reason, "verified_xml");
    assert!(docs.kit.storage.object(&typed.view.current.key()).is_some());
}

#[sqlx::test(migrations = false)]
async fn an_attach_racing_an_import_of_the_same_key_ends_linked(pool: PgPool) {
    let docs = Arc::new(Docs::new(&pool).await);
    for round in 0..6u128 {
        let title = docs.title().await;
        let key = {
            let base = format!(
                "5206043300991100250655012000000{:03}0026730161",
                round + 100
            );
            let digit = shared_kernel::nfe::check_digit(&base.as_bytes()[..43]);
            format!("{}{digit}", &base[..43])
        };
        let invoice_id = Uuid::now_v7();
        let attach = {
            let docs = docs.clone();
            let key = key.clone();
            tokio::spawn(async move {
                docs.attach(
                    CreateForm {
                        fields: fields(&[("access_key", &key)]),
                        ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
                    },
                    pdf(&key),
                )
                .await
            })
        };
        let import = {
            let docs = docs.clone();
            let key = key.clone();
            tokio::spawn(async move {
                ProjectFiscalNoteUseCase::new(docs.repositories.documents.clone())
                    .handle(
                        &docs.system(),
                        &FiscalNoteChanged {
                            company_id: docs.company_id(),
                            invoice_id,
                            access_key: Some(key),
                            direction: "received".to_string(),
                            status: "active".to_string(),
                            operation: None,
                            operation_id: None,
                            version: 1,
                            issued_on: None,
                            replay: false,
                            number: None,
                            homologation: false,
                        },
                    )
                    .await
                    .unwrap()
            })
        };
        let answer = attach.await.unwrap();
        import.await.unwrap();
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT fiscal_invoice_id FROM finance.document_invoices WHERE document_id = $1",
        )
        .bind(answer.view.document.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(linked, Some(invoice_id), "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn attaching_or_linking_a_document_never_moves_stock(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let purchase = docs
        .title_with(
            TitleKind::Payable,
            &docs.expense.clone(),
            TitleOrigin::Purchase(Uuid::now_v7()),
        )
        .await;
    let income = Category::new(docs.company_id(), "Venda", CategoryKind::Income).unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "category",
        income.id(),
    ));
    changes.categories.push(Stored::New(income.clone()));
    docs.repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    let sale = docs
        .title_with(
            TitleKind::Receivable,
            &income,
            TitleOrigin::Sale(Uuid::now_v7()),
        )
        .await;
    let snapshot = || async {
        sqlx::query_as::<_, (i64, i64, i64, i64)>(
            "SELECT (SELECT count(*) FROM finance.purchases), (SELECT count(*) FROM finance.sales),
                    (SELECT count(*) FROM finance.withdrawals),
                    (SELECT count(*) FROM finance.input_purchases)",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = snapshot().await;
    docs.nfe.set(Check::Verified, "digest");

    let note = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(purchase.id())]),
            xml("stock"),
        )
        .await;
    let linked = LinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            note.view.document.id(),
            vec![LinkTarget::Title(sale.id())],
        )
        .await
        .unwrap();
    let usecase = ReplaceDocumentUseCase::new(docs.documents());
    let permit = usecase
        .authorize(&docs.owner(), note.view.document.id())
        .await
        .unwrap();
    usecase
        .handle(
            &docs.owner(),
            permit,
            ReplaceForm {
                captured_at: None,
                original_name: None,
                idempotency_key: Uuid::now_v7(),
                confirm_unverified_signature: false,
            },
            body(xml("again")),
        )
        .await
        .unwrap();
    UnlinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            note.view.document.id(),
            linked.view.links[1].link.id,
        )
        .await
        .unwrap();

    let types: Vec<String> = sqlx::query_scalar("SELECT DISTINCT event_type FROM outbox.events")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        types.iter().all(|kind| kind == "ActionPerformed"),
        "{types:?}"
    );
    assert_eq!(snapshot().await, before);
}

#[sqlx::test(migrations = false)]
async fn editing_fields_takes_the_version_and_refuses_locked_ones(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let boleto = docs
        .attach(
            CreateForm {
                fields: fields(&[(
                    "digitable_line",
                    "23791234546789012345767890123457817650000050000",
                )]),
                ..form(DocType::Boleto, &[LinkTarget::Title(title.id())])
            },
            pdf("boleto"),
        )
        .await;
    let usecase = UpdateDocumentUseCase::new(docs.documents());
    let locked = usecase
        .handle(
            &docs.owner(),
            UpdateDocumentRequest {
                id: boleto.view.document.id(),
                fields: fields(&[("amount", "1")]),
                description: None,
                version: None,
            },
        )
        .await;
    assert!(is_rule(&locked, "field_read_from_file"));

    let edited = usecase
        .handle(
            &docs.owner(),
            UpdateDocumentRequest {
                id: boleto.view.document.id(),
                fields: fields(&[("beneficiary_name", "Energia SA")]),
                description: None,
                version: Some(0),
            },
        )
        .await
        .unwrap();
    assert_eq!(edited.view.document.version(), 1);
    let stale = usecase
        .handle(
            &docs.owner(),
            UpdateDocumentRequest {
                id: boleto.view.document.id(),
                fields: fields(&[("beneficiary_name", "Outra")]),
                description: None,
                version: Some(0),
            },
        )
        .await;
    assert!(matches!(
        stale,
        Err(UseCaseError::Conflict {
            code: "conflict",
            ..
        })
    ));
    assert_eq!(docs.audits("finance.document.update").await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_replace_keeps_the_prior_version_for_the_owner(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let contract = docs
        .attach(
            form(DocType::Contrato, &[LinkTarget::Title(title.id())]),
            pdf("v1"),
        )
        .await;
    let usecase = ReplaceDocumentUseCase::new(docs.documents());
    let permit = usecase
        .authorize(&docs.owner(), contract.view.document.id())
        .await
        .unwrap();

    let replaced = usecase
        .handle(
            &docs.owner(),
            permit,
            ReplaceForm {
                captured_at: None,
                original_name: OriginalName::new("contrato-assinado.pdf"),
                idempotency_key: Uuid::now_v7(),
                confirm_unverified_signature: false,
            },
            body(pdf("v2")),
        )
        .await
        .unwrap();

    assert_eq!(replaced.view.current.number, 2);
    assert_eq!(replaced.view.previous_versions, 1);
    let prior = VersionsUseCase::new(docs.documents())
        .handle(&docs.owner(), contract.view.document.id())
        .await
        .unwrap();
    assert_eq!(prior.len(), 1);
    assert_eq!(prior[0].0.id, contract.view.current.id);
    let file = DocumentFileUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            contract.view.document.id(),
            crate::application::usecases::document::read::Bytes::Version(1),
        )
        .await
        .unwrap();
    assert_eq!(file.version.id, contract.view.current.id);
    assert_eq!(
        docs.version_keys(contract.view.document.id()).await.len(),
        2
    );
}

#[sqlx::test(migrations = false)]
async fn the_list_searches_the_original_name_without_accents_or_separators(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    for name in ["Recibo_José-123.pdf", "outro.pdf"] {
        docs.attach(
            CreateForm {
                original_name: OriginalName::new(name),
                ..form(DocType::Outro, &[LinkTarget::Title(title.id())])
            },
            pdf(name),
        )
        .await;
    }

    let found = ListDocumentsUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            ListDocumentsRequest {
                q: Some("jose 123".to_string()),
                ..ListDocumentsRequest::default()
            },
        )
        .await
        .unwrap();

    assert_eq!(found.data.len(), 1);
    assert_eq!(found.meta.total, 1);
    let percent = ListDocumentsUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            ListDocumentsRequest {
                q: Some("%".to_string()),
                ..ListDocumentsRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        percent.data.len(),
        2,
        "a wildcard is normalized away, matching everything"
    );
}

#[sqlx::test(migrations = false)]
async fn the_migration_goes_down_and_up_again(pool: PgPool) {
    migrate(&pool).await;
    let down = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261105130000_add_documents.down.sql"
    ))
    .unwrap();
    let up = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261105130000_add_documents.up.sql"
    ))
    .unwrap();
    // 20261107130300 (ADR 0020) adds a foreign key on titles_id_company_key, which this
    // migration owns: undo the later step first and redo it at the end, as a rollback would.
    let fkey_down = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261107130300_add_installments_title_company_fkey.down.sql"
    ))
    .unwrap();
    let fkey_up = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261107130300_add_installments_title_company_fkey.up.sql"
    ))
    .unwrap();
    // 20261111210000 (ADR 0025 Delta 8) redefines four of this migration's views and drops its
    // settlements_active_payment_idx: undo it first and redo it at the end too. The latest
    // migrations (ADR 0034 D15) hold foreign keys on titles_id_company_key: undo them before.
    super::testing::revert_latest(&pool).await;
    let receipts_down = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261111210000_count_intercompany_receipts.down.sql"
    ))
    .unwrap();
    let receipts_up = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/migrations/20261111210000_count_intercompany_receipts.up.sql"
    ))
    .unwrap();
    for sql in [
        &receipts_down,
        &fkey_down,
        &down,
        &up,
        &down,
        &up,
        &fkey_up,
        &receipts_up,
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    super::testing::reapply_latest(&pool).await;
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.attach(
        form(DocType::Outro, &[LinkTarget::Title(title.id())]),
        pdf("x"),
    )
    .await;
    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(down))
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("cannot be reverted"));
}

#[sqlx::test(migrations = false)]
async fn a_jpeg_that_still_carries_exif_answers_photo_has_metadata(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let mut photo = crate::application::usecases::contract_attachment::test_photo::photo(
        20,
        20,
        image::ImageFormat::Jpeg,
    );
    let exif = [vec![0xFF, 0xE1, 0x00, 0x0C], b"Exif\0\0MM\0*".to_vec()].concat();
    photo.splice(2..2, exif);

    let refused = docs
        .create(
            &docs.owner(),
            form(DocType::Outro, &[LinkTarget::Title(title.id())]),
            photo,
        )
        .await;

    assert!(is_rule(&refused, "photo_has_metadata"));
    assert!(docs.kit.storage.keys().is_empty());
}

/// A minimal NF-e the kernel reader accepts (the kernel's own fixture shape).
pub fn real_nfe(number: u32) -> Vec<u8> {
    let body = format!(
        "41261011222333000181550010{number:08}1{:08}",
        number % 100_000_000
    );
    let key = format!("{body}{}", shared_kernel::nfe::check_digit(body.as_bytes()));
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><NFe xmlns="http://www.portalfiscal.inf.br/nfe"><infNFe Id="NFe{key}" versao="4.00"><ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>{number}</nNF><dhEmi>2026-10-01T22:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide><emit><CNPJ>11222333000181</CNPJ><xNome>Cerealista Boa Safra Ltda</xNome></emit><dest><CNPJ>45723174000110</CNPJ><xNome>Fazenda Dois Irmãos</xNome></dest><total><ICMSTot><vNF>21960.50</vNF></ICMSTot></total></infNFe><Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo><Reference URI="#NFe{key}"><DigestValue>c2lnbmVk</DigestValue></Reference></SignedInfo><SignatureValue>AAAA</SignatureValue></Signature></NFe>"##
    )
    .into_bytes()
}

#[sqlx::test(migrations = false)]
async fn an_xml_the_shared_verifier_cannot_verify_takes_the_confirm_to_keep_path(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let documents = Documents {
        document_ports: DocumentPorts {
            nfe: Arc::new(crate::documents::nfe::KernelNfeReader::new(
                shared_kernel::nfe::TrustAnchors::empty(),
            )),
            ..docs.documents().document_ports
        },
        ..docs.documents()
    };
    let create = |confirm: bool| {
        let documents = documents.clone();
        let owner = docs.owner();
        let title_id = title.id();
        async move {
            let usecase = CreateDocumentUseCase::new(documents);
            let permit = usecase
                .authorize(
                    &owner,
                    CreateForm {
                        confirm_unverified_signature: confirm,
                        ..form(DocType::NotaFiscal, &[LinkTarget::Title(title_id)])
                    },
                )
                .await?;
            usecase.handle(&owner, permit, body(real_nfe(1234))).await
        }
    };

    assert!(is_rule(&create(false).await, "signature_not_verified"));
    assert!(docs.kit.storage.keys().is_empty());
    let (kept, created, _) = saved(create(true).await.unwrap());

    assert!(created);
    let invoice = kept
        .view
        .satellite
        .as_ref()
        .unwrap()
        .invoice()
        .unwrap()
        .clone();
    assert_eq!(invoice.number.as_deref(), Some("1234"));
    assert_eq!(
        invoice.issuer_name.as_deref(),
        Some("Cerealista Boa Safra Ltda")
    );
    assert_eq!(invoice.total, Some(2_196_050));
    let signature = invoice.signature.unwrap();
    assert!(!signature.is_verified(), "{signature:?}");
    assert_eq!(kept.view.current.media.as_str(), "xml");
    let hostile = b"<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"b\">]><NFe/>".to_vec();
    let usecase = CreateDocumentUseCase::new(documents.clone());
    let permit = usecase
        .authorize(
            &docs.owner(),
            CreateForm {
                confirm_unverified_signature: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        usecase.handle(&docs.owner(), permit, body(hostile)).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            ..
        }))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_legacy_chain_note_is_kept_without_confirmation_and_shown_as_verified(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.nfe.set(Check::Legacy, "digest");

    let kept = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())]),
            xml("legacy"),
        )
        .await;

    let signature = kept
        .view
        .satellite
        .as_ref()
        .unwrap()
        .invoice()
        .unwrap()
        .signature;
    assert_eq!(
        signature,
        Some(crate::enterprise::entities::document::SignatureStatus::ValidLegacyChain)
    );
    assert!(signature.unwrap().is_verified());
}

#[sqlx::test(migrations = false)]
async fn the_xml_preview_answers_the_real_verdict_and_stores_nothing(pool: PgPool) {
    use crate::application::usecases::document::preview::XmlPreviewUseCase;

    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    docs.nfe.set(Check::Unchained, "digest");
    let preview = XmlPreviewUseCase::new(docs.documents())
        .handle(&docs.clerk(), body(xml("first")))
        .await
        .unwrap();
    assert_eq!(preview.signature, "valid_unchained");
    assert!(preview.existing_document.is_none());
    assert!(docs.kit.storage.keys().is_empty());
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.documents")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    docs.nfe.set(Check::Verified, "digest");
    let held = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(payroll.id())]),
            xml("held"),
        )
        .await;
    let for_member = XmlPreviewUseCase::new(docs.documents())
        .handle(&docs.clerk(), body(xml("held")))
        .await
        .unwrap();
    assert_eq!(for_member.signature, "valid");
    assert!(
        for_member.existing_document.is_none(),
        "restricted: hidden without Folha"
    );
    assert!(for_member.duplicates.is_empty());
    assert_eq!(for_member.restricted_count, 0);
    let for_owner = XmlPreviewUseCase::new(docs.documents())
        .handle(&docs.owner(), body(xml("held")))
        .await
        .unwrap();
    assert_eq!(
        for_owner.existing_document.map(|(id, _)| id),
        Some(held.view.document.id())
    );
    assert_eq!(for_owner.duplicates.len(), 1);
    assert!(matches!(
        XmlPreviewUseCase::new(docs.documents())
            .handle(&docs.owner(), body(pdf("not-xml")))
            .await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "file",
            ..
        }))
    ));
    assert!(matches!(
        XmlPreviewUseCase::authorize(&docs.kit.member(&["title:read"])),
        Err(UseCaseError::Forbidden(_))
    ));
}

#[sqlx::test(migrations = false)]
async fn a_member_without_folha_reuploading_a_restricted_document_to_a_normal_account_gets_no_restricted_data(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    let shared = docs
        .attach(
            CreateForm {
                description: Some("holerite março".to_string()),
                original_name: OriginalName::new("holerite.pdf"),
                ..form(
                    DocType::Outro,
                    &[
                        LinkTarget::Title(payroll.id()),
                        LinkTarget::Title(normal.id()),
                    ],
                )
            },
            pdf("shared-bytes"),
        )
        .await;

    let outcome = docs
        .create(
            &docs.clerk(),
            form(DocType::Outro, &[LinkTarget::Title(normal.id())]),
            pdf("shared-bytes"),
        )
        .await
        .unwrap();

    let (answer, created, _) = saved(outcome);
    assert!(created, "a new document, never the restricted one");
    assert_ne!(answer.view.document.id(), shared.view.document.id());
    assert!(!answer.view.restricted);
    assert!(answer.view.document.description().is_none());
    assert!(answer.view.current.original_name.is_none());
    assert!(answer.duplicates.is_empty());
    assert!(
        answer
            .view
            .links
            .iter()
            .all(|link| link.link.target != LinkTarget::Title(payroll.id()))
    );
}

#[sqlx::test(migrations = false)]
async fn a_verified_upgrade_needs_the_replace_permission(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    docs.attach(
        CreateForm {
            fields: fields(&[("access_key", NF_KEY)]),
            ..form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())])
        },
        pdf("typed"),
    )
    .await;
    docs.nfe.set(Check::Verified, "digest");
    let editor = docs.kit.member(&["title:read", "title:update"]);

    let refused = docs
        .create(
            &editor,
            CreateForm {
                upgrade_existing: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            xml("upgrade"),
        )
        .await;

    // L-1: without the link right `upgrade_existing` is ignored; with no proof of the same
    // content the answer is the one a plain attach gets.
    assert_note_already_attached(refused);
    assert_eq!(docs.audits("finance.document.replace").await, 0);
}

#[sqlx::test(migrations = false)]
async fn an_upgrade_request_without_the_link_right_links_on_the_proof(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    docs.nfe.set(Check::Unchained, "digest");
    let held = docs
        .attach(
            CreateForm {
                confirm_unverified_signature: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())])
            },
            xml("unchained"),
        )
        .await;
    docs.nfe.set(Check::Verified, "digest");

    let (linked, created, linked_existing) = saved(
        docs.create(
            &attach_only(&docs),
            CreateForm {
                upgrade_existing: true,
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            xml("verified"),
        )
        .await
        .unwrap(),
    );

    assert!(!created);
    assert!(
        linked_existing,
        "the same content links on the attach right"
    );
    assert_eq!(linked.view.document.id(), held.view.document.id());
    assert_eq!(
        linked.view.current.number, 1,
        "no upgrade without the link right"
    );
    assert_eq!(docs.audits("finance.document.replace").await, 0);
}

async fn purge_manual_title(docs: &Docs, title: &Title) {
    PurgeTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(&docs.owner(), PurgeTitleRequest { id: title.id() })
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_hard_purge_of_a_payroll_title_keeps_its_retained_note_restricted(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let held = docs
        .attach(
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(payroll.id())])
            },
            pdf("payroll-note"),
        )
        .await;

    purge_manual_title(&docs, &payroll).await;

    let sticky: (bool, bool) = sqlx::query_as(
        "SELECT restricted_sticky, detached_at IS NOT NULL FROM finance.documents WHERE id = $1",
    )
    .bind(held.view.document.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sticky, (true, true));
    let normal = docs.title().await;
    let refused = docs
        .create(
            &docs.clerk(),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(normal.id())])
            },
            pdf("member-note"),
        )
        .await;
    assert!(matches!(
        refused,
        Err(UseCaseError::Conflict {
            code: "restricted_note",
            ..
        })
    ));
    let (found, restricted_count) = DuplicatesUseCase::new(docs.documents())
        .handle(
            &docs.clerk(),
            DuplicatesRequest {
                sha256: Some(held.view.current.sha256.clone()),
                access_key: None,
                transaction_id: None,
            },
        )
        .await
        .unwrap();
    assert!(found.is_empty());
    assert_eq!(restricted_count, 0);
}

async fn change_category(docs: &Docs, actor: &Actor, title: &Title, category: &Category) {
    UpdateTitleUseCase::new(docs.repositories.clone(), docs.kit.ports.clone())
        .handle(
            actor,
            UpdateTitleRequest {
                id: title.id(),
                version: None,
                description: None,
                category_id: Some(category.id()),
                installments: None,
                planting_id: None,
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .unwrap();
}

async fn sticky(docs: &Docs, document_id: Uuid) -> bool {
    sqlx::query_scalar("SELECT restricted_sticky FROM finance.documents WHERE id = $1")
        .bind(document_id)
        .fetch_one(&docs.pool)
        .await
        .unwrap()
}

async fn opens(docs: &Docs, actor: &Actor, document_id: Uuid) -> bool {
    match GetDocumentUseCase::new(docs.documents())
        .handle(actor, document_id)
        .await
    {
        Ok(_) => true,
        Err(UseCaseError::NotFound(_)) => false,
        Err(error) => panic!("{error:?}"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_document_of_a_payroll_title_stays_restricted_when_the_title_changes_category(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let title = docs.payroll_title().await;
    let settlement = docs.settle(&title, 100_000, 0, 0).await;
    let receipt = docs.receipt(&[&settlement], 100_000, "receipt").await;
    let contract = docs
        .attach(
            form(DocType::Contrato, &[LinkTarget::Title(title.id())]),
            pdf("contract"),
        )
        .await;
    let member = docs.clerk();

    change_category(&docs, &member, &title, &docs.expense).await;

    for document in [&receipt, &contract] {
        let id = document.view.document.id();
        assert!(sticky(&docs, id).await);
        assert!(!opens(&docs, &member, id).await);
        assert!(opens(&docs, &docs.owner(), id).await);
    }
    let listed = TitleDocumentsUseCase::new(docs.documents())
        .handle(&member, title.id())
        .await
        .unwrap();
    assert!(listed.own.is_empty());
    assert!(listed.documents_restricted);
}

#[sqlx::test(migrations = false)]
async fn an_ordinary_change_of_category_restricts_no_document(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 100_000, 0, 0).await;
    let receipt = docs.receipt(&[&settlement], 100_000, "receipt").await;
    let other = Category::new(docs.company_id(), "Oficina", CategoryKind::Expense).unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "category",
        other.id(),
    ));
    changes.categories.push(Stored::New(other.clone()));
    assert!(
        docs.repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    let member = docs.clerk();

    change_category(&docs, &member, &title, &other).await;

    let id = receipt.view.document.id();
    assert!(!sticky(&docs, id).await);
    assert!(opens(&docs, &member, id).await);
}

#[sqlx::test(migrations = false)]
async fn the_payroll_mark_of_a_category_still_decides_for_a_title_that_never_changed(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.payroll_title().await;
    let contract = docs
        .attach(
            form(DocType::Contrato, &[LinkTarget::Title(title.id())]),
            pdf("contract"),
        )
        .await;
    let id = contract.view.document.id();
    let member = docs.clerk();
    assert!(!opens(&docs, &member, id).await);

    sqlx::query("UPDATE finance.categories SET is_payroll = false WHERE id = $1")
        .bind(docs.payroll.id())
        .execute(&pool)
        .await
        .unwrap();
    assert!(opens(&docs, &member, id).await);

    change_category(&docs, &member, &title, &docs.expense).await;
    assert!(!sticky(&docs, id).await);
}

#[sqlx::test(migrations = false)]
async fn the_documents_of_the_inter_company_titles_stay_restricted_with_the_paid_title(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let paid = docs.payroll_title().await;
    let settlement = docs.settle(&paid, 100_000, 0, 0).await;
    let payable = docs.title().await;
    let contract = docs
        .attach(
            form(DocType::Contrato, &[LinkTarget::Title(payable.id())]),
            pdf("contract"),
        )
        .await;
    let (other_company, category, receivable, other_document) = (
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
        Uuid::now_v7(),
    );
    for sql in [
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($category, $other, 'Receita', 'income', now())",
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, created_at)
         VALUES ($receivable, $other, 'receivable', gen_random_uuid(), 'Conta', $category,
                 'manual', now())",
        "INSERT INTO finance.documents
           (id, company_id, doc_type, version, created_by, created_at, updated_at)
         VALUES ($document, $other, 'contrato', 0, gen_random_uuid(), now(), now())",
        "INSERT INTO finance.document_links
           (id, company_id, document_id, doc_type, target, title_id, linked_by, linked_at)
         VALUES (gen_random_uuid(), $other, $document, 'contrato', 'title', $receivable,
                 gen_random_uuid(), now())",
        "INSERT INTO finance.intercompany_payments
           (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
            account_id, transaction_id, receivable_title_id, expense_company_name,
            account_company_name, account_name, description, net_amount, settled_on, created_by,
            created_at)
         VALUES (gen_random_uuid(), $company, $settlement, $payable, $other, gen_random_uuid(),
                 gen_random_uuid(), $receivable, 'A', 'B', 'Caixa', 'Conta', 100000,
                 DATE '2026-10-12', gen_random_uuid(), now())",
    ] {
        let sql = [
            ("$category", category),
            ("$other", other_company),
            ("$receivable", receivable),
            ("$document", other_document),
            ("$company", docs.company_id()),
            ("$settlement", settlement.id()),
            ("$payable", payable.id()),
        ]
        .iter()
        .fold(sql.to_string(), |sql, (name, id)| {
            sql.replace(name, &format!("'{id}'::uuid"))
        });
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap();
    }

    change_category(&docs, &docs.clerk(), &paid, &docs.expense).await;

    assert!(sticky(&docs, contract.view.document.id()).await);
    assert!(sticky(&docs, other_document).await);
    assert!(!opens(&docs, &docs.clerk(), contract.view.document.id()).await);
}

#[sqlx::test(migrations = false)]
async fn an_old_receipt_of_a_hard_purged_title_keeps_the_30_day_floor(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let old = docs
        .attach(
            CreateForm {
                fields: fields(&[("due_on", "2019-01-10")]),
                ..form(DocType::Boleto, &[LinkTarget::Title(title.id())])
            },
            pdf("old-boleto"),
        )
        .await;
    purge_manual_title(&docs, &title).await;

    let tonight = chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive();
    let report = docs.purger().handle(&docs.system(), tonight).await.unwrap();

    assert_eq!(report.purged, 0, "detached tonight: kept for 30 days");
    assert!(docs.kit.storage.object(&old.view.current.key()).is_some());
    let later = docs
        .purger()
        .handle(&docs.system(), tonight + chrono::Duration::days(31))
        .await
        .unwrap();
    assert_eq!(later.purged, 1);
}

#[sqlx::test(migrations = false)]
async fn the_duplicate_filter_ignores_restricted_twins_for_a_member_without_folha(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    docs.attach(
        form(DocType::Outro, &[LinkTarget::Title(payroll.id())]),
        pdf("twin"),
    )
    .await;
    docs.attach(
        CreateForm {
            confirm_duplicate: true,
            ..form(DocType::Outro, &[LinkTarget::Title(normal.id())])
        },
        pdf("twin"),
    )
    .await;
    let duplicates = |actor: Actor| {
        let documents = docs.documents();
        async move {
            ListDocumentsUseCase::new(documents)
                .handle(
                    &actor,
                    ListDocumentsRequest {
                        duplicate: Some(true),
                        ..ListDocumentsRequest::default()
                    },
                )
                .await
                .unwrap()
                .data
                .len()
        }
    };

    assert_eq!(duplicates(docs.clerk()).await, 0);
    assert_eq!(duplicates(docs.owner()).await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_member_cannot_unlink_a_settlement_link_it_may_not_see(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let shared = docs
        .attach(
            form(
                DocType::Outro,
                &[
                    LinkTarget::Title(title.id()),
                    LinkTarget::Settlement(settlement.id()),
                ],
            ),
            pdf("both"),
        )
        .await;
    let settlement_link = shared
        .view
        .links
        .iter()
        .find(|link| link.link.target == LinkTarget::Settlement(settlement.id()))
        .unwrap()
        .link
        .id;
    let member = docs.kit.member(&["title:read", "settlement:create"]);

    let refused = UnlinkDocumentUseCase::new(docs.documents())
        .handle(&member, shared.view.document.id(), settlement_link)
        .await;

    assert!(matches!(refused, Err(UseCaseError::NotFound(_))));
}

#[sqlx::test(migrations = false)]
async fn a_receipt_attaches_to_a_payable_without_a_payee(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    // build/be-payables-payee makes titles.partner_id nullable (DBA N-M2).
    sqlx::raw_sql(
        "ALTER TABLE finance.titles ALTER COLUMN partner_id DROP NOT NULL;
         UPDATE finance.titles SET partner_id = NULL",
    )
    .execute(&pool)
    .await
    .unwrap();

    let answer = docs.receipt(&[&settlement], 10_000, "no-payee").await;

    assert_eq!(answer.view.visible_links().count(), 1);
    assert_eq!(docs.audits("finance.document.create").await, 1);
}

fn message_of(result: &Result<impl Sized, UseCaseError>) -> &str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { message, .. })) => message,
        _ => panic!("expected a rule refusal"),
    }
}

#[sqlx::test(migrations = false)]
async fn a_replayed_upload_of_a_document_restricted_meanwhile_answers_restricted_note(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let normal = docs.title().await;
    let payroll = docs.payroll_title().await;
    let clerk = docs.clerk();
    let keyed = CreateForm {
        idempotency_key: Uuid::now_v7(),
        ..form(DocType::Pedido, &[LinkTarget::Title(normal.id())])
    };
    let (first, _, _) = saved(
        docs.create(&clerk, keyed.clone(), pdf("replayed"))
            .await
            .unwrap(),
    );
    LinkDocumentUseCase::new(docs.documents())
        .handle(
            &docs.owner(),
            first.view.document.id(),
            vec![LinkTarget::Title(payroll.id())],
        )
        .await
        .unwrap();

    let replay = docs.create(&clerk, keyed, pdf("replayed")).await;

    assert!(matches!(
        replay,
        Err(UseCaseError::Conflict {
            code: "restricted_note",
            ..
        })
    ));
}

#[sqlx::test(migrations = false)]
async fn a_signature_that_does_not_verify_says_what_was_found(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let links = [LinkTarget::Title(title.id())];
    for (verdict, text) in [
        (
            SignatureVerdict::Invalid(SignatureProblem::DigestMismatch),
            "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado.",
        ),
        (
            SignatureVerdict::Invalid(SignatureProblem::UntrustedChain),
            "Não reconhecemos o certificado que assinou esta nota.",
        ),
        (
            SignatureVerdict::Absent,
            "Este XML não tem assinatura digital.",
        ),
    ] {
        docs.nfe.set_verdict(verdict.clone(), None);

        let refused = docs
            .create(&docs.owner(), form(DocType::NotaFiscal, &links), xml("a"))
            .await;
        assert!(is_rule(&refused, "signature_not_verified"));
        assert_eq!(message_of(&refused), text, "{verdict:?}");

        let preview = XmlPreviewUseCase::new(docs.documents())
            .handle(&docs.owner(), body(xml("a")))
            .await
            .unwrap();
        assert_eq!(preview.signature_text, Some(text), "{verdict:?}");
    }

    docs.nfe.set(Check::Unchained, "digest");
    let preview = XmlPreviewUseCase::new(docs.documents())
        .handle(&docs.owner(), body(xml("a")))
        .await
        .unwrap();
    assert_eq!(preview.signature, "valid_unchained");
    assert_eq!(
        preview.signature_text,
        Some("Não reconhecemos o certificado que assinou esta nota.")
    );

    for check in [Check::Verified, Check::Legacy] {
        docs.nfe.set(check, "digest");
        let preview = XmlPreviewUseCase::new(docs.documents())
            .handle(&docs.owner(), body(xml("a")))
            .await
            .unwrap();
        assert_eq!(preview.signature_text, None, "{check:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_verified_xml_without_a_content_digest_neither_conflicts_nor_upgrades(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let held = docs
        .attach(
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())])
            },
            pdf("typed"),
        )
        .await;
    docs.nfe.set_verdict(
        SignatureVerdict::Valid {
            signer: PersonDocument::new("11222333000181").unwrap(),
            chain: ChainTrust::Checked,
        },
        None,
    );

    let (answer, created, linked_existing) = saved(
        docs.create(
            &docs.owner(),
            form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())]),
            xml("no-digest"),
        )
        .await
        .unwrap(),
    );

    assert!(!created);
    assert!(linked_existing);
    assert_eq!(answer.view.document.id(), held.view.document.id());
    assert_eq!(docs.audits("finance.document.conflict_detected").await, 0);
    assert_eq!(docs.audits("finance.document.replace").await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_content_digest_the_kernel_did_not_compute(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.nfe.set(Check::Verified, "digest");
    let kept = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())]),
            xml("kept"),
        )
        .await;
    let invoice = kept.view.satellite.as_ref().unwrap().invoice().unwrap();
    assert!(invoice.digest().is_some());

    let refused = sqlx::query(
        "UPDATE finance.document_invoices SET content_digest = 'claimed-digest-value='
         WHERE document_id = $1",
    )
    .bind(kept.view.document.id())
    .execute(&pool)
    .await;

    assert!(refused.is_err());
    let not_canonical = format!("sha256:{}B=", "A".repeat(42));
    let refused = sqlx::query(
        "UPDATE finance.document_invoices SET content_digest = $2 WHERE document_id = $1",
    )
    .bind(kept.view.document.id())
    .bind(&not_canonical)
    .execute(&pool)
    .await;
    assert!(refused.is_err(), "the last character's padding bits");
    assert!(ContentDigest::parse(&not_canonical).is_none());
}

#[sqlx::test(migrations = false)]
async fn the_verifier_runs_off_the_async_worker(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    docs.nfe.set(Check::Verified, "digest");

    XmlPreviewUseCase::new(docs.documents())
        .handle(&docs.owner(), body(xml("a")))
        .await
        .unwrap();

    let thread = docs.nfe.thread.lock().unwrap().unwrap();
    assert_ne!(thread, std::thread::current().id());
}

#[sqlx::test(migrations = false)]
async fn a_settlement_only_reader_lists_only_the_documents_it_may_open(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 10_000, 0, 0).await;
    let on_settlement = docs.receipt(&[&settlement], 10_000, "on-settlement").await;
    docs.attach(
        form(DocType::Pedido, &[LinkTarget::Title(title.id())]),
        pdf("on-title"),
    )
    .await;
    let reader = docs.kit.member(&["settlement:read"]);

    let listed = ListDocumentsUseCase::new(docs.documents())
        .handle(&reader, ListDocumentsRequest::default())
        .await
        .unwrap();

    let ids: Vec<Uuid> = listed
        .data
        .iter()
        .map(|answer| answer.view.document.id())
        .collect();
    assert_eq!(ids, [on_settlement.view.document.id()]);
    assert!(matches!(
        ListDocumentsUseCase::new(docs.documents())
            .handle(
                &docs.kit.member(&["settlement:create"]),
                ListDocumentsRequest::default()
            )
            .await,
        Err(UseCaseError::Forbidden(_))
    ));
}

#[sqlx::test(migrations = false)]
async fn the_unlink_audits_of_a_purged_title_carry_its_read_permission(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    for (title, permission) in [
        (docs.payroll_title().await, "payroll:read"),
        (docs.title().await, "title:read"),
    ] {
        let attached = docs
            .attach(
                form(DocType::Pedido, &[LinkTarget::Title(title.id())]),
                pdf(permission),
            )
            .await;
        let link = attached.view.links[0].link.id;

        purge_manual_title(&docs, &title).await;

        let read_permission: Option<String> = sqlx::query_scalar(
            "SELECT payload->'payload'->>'read_permission' FROM outbox.events
             WHERE payload->'payload'->>'action' = 'finance.document.unlink'
               AND payload->'payload'->>'entity_id' = $1",
        )
        .bind(link.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(read_permission.as_deref(), Some(permission));
    }
}

#[sqlx::test(migrations = false)]
async fn a_restricted_title_lists_its_fiscal_notes_without_their_keys(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    docs.attach(
        form(DocType::Pedido, &[LinkTarget::Title(payroll.id())]),
        pdf("restricted"),
    )
    .await;
    let invoice_id = Uuid::now_v7();
    ProjectFiscalNoteUseCase::new(docs.repositories.documents.clone())
        .handle(
            &docs.system(),
            &FiscalNoteChanged {
                company_id: docs.company_id(),
                invoice_id,
                access_key: Some(NF_KEY.to_string()),
                direction: "received".to_string(),
                status: "active".to_string(),
                operation: Some("title".to_string()),
                operation_id: Some(payroll.id()),
                version: 1,
                issued_on: None,
                replay: false,
                number: None,
                homologation: false,
            },
        )
        .await
        .unwrap();
    let notes = |actor: Actor| {
        let documents = docs.documents();
        let title_id = payroll.id();
        async move {
            TitleDocumentsUseCase::new(documents)
                .handle(&actor, title_id)
                .await
                .unwrap()
                .fiscal_notes
        }
    };

    assert_eq!(notes(docs.clerk()).await, [(invoice_id, None)]);
    assert_eq!(
        notes(docs.owner()).await,
        [(invoice_id, Some(NF_KEY.to_string()))]
    );
}

#[sqlx::test(migrations = false)]
async fn a_purged_fiscal_note_is_a_tombstone_a_late_event_cannot_bring_back(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let invoice_id = Uuid::now_v7();
    let project = ProjectFiscalNoteUseCase::new(docs.repositories.documents.clone());
    let event = |status: &str, version: i64| FiscalNoteChanged {
        company_id: docs.company_id(),
        invoice_id,
        access_key: Some(NF_KEY.to_string()),
        direction: "received".to_string(),
        status: status.to_string(),
        operation: Some("title".to_string()),
        operation_id: Some(title.id()),
        version,
        issued_on: None,
        replay: false,
        number: None,
        homologation: false,
    };
    let attached = docs
        .attach(
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
            },
            pdf("note"),
        )
        .await;
    project
        .handle(&docs.system(), &event("active", 1))
        .await
        .unwrap();
    let pointer = || {
        sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT fiscal_invoice_id FROM finance.document_invoices WHERE document_id = $1",
        )
        .bind(attached.view.document.id())
        .fetch_one(&pool)
    };
    assert_eq!(pointer().await.unwrap(), Some(invoice_id));

    assert!(
        project
            .handle(&docs.system(), &event("purged", 3))
            .await
            .unwrap()
    );
    assert_eq!(pointer().await.unwrap(), None);
    assert!(
        !project
            .handle(&docs.system(), &event("active", 2))
            .await
            .unwrap(),
        "a redelivered older event changes nothing"
    );

    let row: (String, Option<String>, Option<Uuid>, i64) = sqlx::query_as(
        "SELECT status, access_key, title_id, source_version FROM finance.fiscal_notes
         WHERE invoice_id = $1",
    )
    .bind(invoice_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, ("inactive".to_string(), None, None, 3));
}

#[sqlx::test(migrations = false)]
async fn a_link_added_after_the_purge_audit_makes_the_purge_a_conflict(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let attached = docs
        .attach(
            form(DocType::Pedido, &[LinkTarget::Title(title.id())]),
            pdf("late-link"),
        )
        .await;

    let refused = docs
        .repositories
        .unit_of_work
        .commit(Changes {
            purged_titles: vec![title.clone()],
            purged_title_links: Vec::new(),
            ..Changes::default()
        })
        .await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    let links: i64 =
        sqlx::query_scalar("SELECT count(*) FROM finance.document_links WHERE document_id = $1")
            .bind(attached.view.document.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(links, 1);
}

#[sqlx::test(migrations = false)]
async fn a_version_cannot_be_superseded_by_a_version_of_another_document(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let links = [LinkTarget::Title(title.id())];
    let one = docs.attach(form(DocType::Pedido, &links), pdf("one")).await;
    let other = docs
        .attach(form(DocType::Pedido, &links), pdf("other"))
        .await;

    let refused =
        sqlx::query("UPDATE finance.document_versions SET superseded_by = $2 WHERE id = $1")
            .bind(one.view.current.id)
            .bind(other.view.current.id)
            .execute(&pool)
            .await;

    assert!(refused.is_err());
}

fn attach_only(docs: &Docs) -> Actor {
    docs.kit.member(&["title:read", "title:update"])
}

const NOTE_ALREADY_ATTACHED: &str = "Esta nota já está anexada em outro registro. Nada foi guardado. Peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta.";

async fn live_links(pool: &PgPool, document_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM finance.document_links WHERE document_id = $1 AND unlinked_at IS NULL",
    )
    .bind(document_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn assert_note_already_attached(result: Result<CreateOutcome, UseCaseError>) {
    match result {
        Err(UseCaseError::Conflict { code, message }) => {
            assert_eq!(code, "note_already_attached");
            assert_eq!(message, NOTE_ALREADY_ATTACHED);
        }
        Err(other) => panic!("unexpected error {other:?}"),
        Ok(_) => panic!("expected note_already_attached"),
    }
}

async fn typed_note(docs: &Docs, title: &Title, marker: &str) -> DocumentAnswer {
    docs.attach(
        CreateForm {
            fields: fields(&[("access_key", NF_KEY)]),
            ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
        },
        pdf(marker),
    )
    .await
}

#[sqlx::test(migrations = false)]
async fn a_typed_key_needs_the_link_right_to_link_the_note_that_holds_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let held = typed_note(&docs, &first, "held").await;
    let id = held.view.document.id();
    let typed = |marker: &str| {
        (
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            pdf(marker),
        )
    };
    let objects = docs.kit.storage.keys().len();

    let (typed_form, bytes) = typed("danfe");
    assert_note_already_attached(docs.create(&attach_only(&docs), typed_form, bytes).await);

    assert_eq!(live_links(&pool, id).await, 1);
    assert_eq!(docs.kit.storage.keys().len(), objects, "nothing kept");

    let (typed_form, bytes) = typed("danfe");
    let (linked, created, linked_existing) =
        saved(docs.create(&docs.clerk(), typed_form, bytes).await.unwrap());
    assert!(!created);
    assert!(linked_existing, "with the link right nothing changes");
    assert_eq!(linked.view.document.id(), id);
}

#[sqlx::test(migrations = false)]
async fn a_danfe_photo_needs_the_link_right_to_link_the_note_that_holds_it(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let held = typed_note(&docs, &first, "held").await;
    let objects = docs.kit.storage.keys().len();

    let refused = docs
        .create(
            &attach_only(&docs),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            photo(8, 8, image::ImageFormat::Jpeg),
        )
        .await;

    assert_note_already_attached(refused);
    assert_eq!(live_links(&pool, held.view.document.id()).await, 1);
    assert_eq!(docs.kit.storage.keys().len(), objects, "nothing kept");
}

#[sqlx::test(migrations = false)]
async fn a_link_existing_override_needs_the_link_right(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    docs.nfe.set(Check::Verified, "digest-one");
    let held = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())]),
            xml("one"),
        )
        .await;
    let objects = docs.kit.storage.keys().len();
    docs.nfe.set(Check::Verified, "digest-two");

    for link_existing in [false, true] {
        let answer = docs
            .create(
                &attach_only(&docs),
                CreateForm {
                    link_existing,
                    ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
                },
                xml("two"),
            )
            .await
            .unwrap();

        let CreateOutcome::ConflictingContent { existing, message } = answer else {
            panic!("expected conflicting_content");
        };
        assert!(existing.is_none(), "names no document, offers no link");
        assert_eq!(
            message,
            "O conteúdo deste XML é diferente da nota já cadastrada com esta chave. Nada foi guardado. Se a nota é a mesma, peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta."
        );
    }

    assert_eq!(live_links(&pool, held.view.document.id()).await, 1);
    assert_eq!(docs.kit.storage.keys().len(), objects, "nothing kept");
}

#[sqlx::test(migrations = false)]
async fn the_same_content_links_on_the_attach_right_alone(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let third = docs.title().await;
    docs.nfe.set(Check::Verified, "digest");
    let held = docs
        .attach(
            form(DocType::NotaFiscal, &[LinkTarget::Title(first.id())]),
            xml("signed"),
        )
        .await;

    // The same signed digest in other bytes (a re-serialized XML).
    let (by_digest, _, linked_existing) = saved(
        docs.create(
            &attach_only(&docs),
            form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())]),
            xml("signed-again"),
        )
        .await
        .unwrap(),
    );
    assert!(linked_existing);
    assert_eq!(by_digest.view.document.id(), held.view.document.id());

    // The same bytes.
    let (by_bytes, _, linked_existing) = saved(
        docs.create(
            &attach_only(&docs),
            form(DocType::NotaFiscal, &[LinkTarget::Title(third.id())]),
            xml("signed"),
        )
        .await
        .unwrap(),
    );
    assert!(linked_existing);
    assert_eq!(by_bytes.view.document.id(), held.view.document.id());
}

#[sqlx::test(migrations = false)]
async fn the_same_bytes_of_a_typed_note_link_on_the_attach_right_alone(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    let held = typed_note(&docs, &first, "same-pdf").await;

    let (linked, _, linked_existing) = saved(
        docs.create(
            &attach_only(&docs),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())])
            },
            pdf("same-pdf"),
        )
        .await
        .unwrap(),
    );

    assert!(linked_existing);
    assert_eq!(linked.view.document.id(), held.view.document.id());
}

#[sqlx::test(migrations = false)]
async fn a_restricted_key_answers_restricted_note_before_the_link_right(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let payroll = docs.payroll_title().await;
    let normal = docs.title().await;
    typed_note(&docs, &payroll, "payroll-note").await;

    let refused = docs
        .create(
            &attach_only(&docs),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(normal.id())])
            },
            pdf("danfe"),
        )
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Conflict {
            code: "restricted_note",
            ..
        })
    ));
}

#[sqlx::test(migrations = false)]
async fn a_verified_xml_for_a_typed_note_is_no_proof_and_no_offer_without_the_link_right(
    pool: PgPool,
) {
    let docs = Docs::new(&pool).await;
    let first = docs.title().await;
    let second = docs.title().await;
    typed_note(&docs, &first, "typed").await;
    docs.nfe.set(Check::Verified, "digest");

    let refused = docs
        .create(
            &attach_only(&docs),
            form(DocType::NotaFiscal, &[LinkTarget::Title(second.id())]),
            xml("verified"),
        )
        .await;

    assert_note_already_attached(refused);
}

#[sqlx::test(migrations = false)]
async fn link_existing_on_a_fiscal_only_conflict_keeps_nothing(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    docs.fiscal.insert(
        docs.company_id(),
        NF_KEY,
        FiscalNoteRef {
            invoice_id: Uuid::now_v7(),
            direction: "received".to_string(),
            active: true,
            content_digest: Some(content_digest("digest-fiscal")),
        },
    );
    docs.nfe.set(Check::Verified, "digest-other");

    for actor in [docs.owner(), attach_only(&docs)] {
        for link_existing in [false, true] {
            let answer = docs
                .create(
                    &actor,
                    CreateForm {
                        link_existing,
                        ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
                    },
                    xml("conflicting"),
                )
                .await
                .unwrap();
            let CreateOutcome::ConflictingContent { existing, message } = answer else {
                panic!("expected conflicting_content");
            };
            assert!(existing.is_none());
            assert_eq!(
                message,
                "O conteúdo deste XML é diferente da nota já cadastrada com esta chave."
            );
        }
    }

    assert!(docs.kit.storage.keys().is_empty(), "nothing kept");
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.document_invoices")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
}

#[sqlx::test(migrations = false)]
async fn a_fiscal_only_key_keeps_the_attach_right(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let invoice_id = Uuid::now_v7();
    docs.fiscal.insert(
        docs.company_id(),
        NF_KEY,
        FiscalNoteRef {
            invoice_id,
            direction: "received".to_string(),
            active: true,
            content_digest: Some(content_digest("digest-fiscal")),
        },
    );

    let (answer, created, _) = saved(
        docs.create(
            &attach_only(&docs),
            CreateForm {
                fields: fields(&[("access_key", NF_KEY)]),
                ..form(DocType::NotaFiscal, &[LinkTarget::Title(title.id())])
            },
            pdf("danfe"),
        )
        .await
        .unwrap(),
    );

    assert!(created);
    let invoice = answer.view.satellite.as_ref().unwrap().invoice().unwrap();
    assert_eq!(invoice.fiscal_invoice_id, Some(invoice_id));
}

#[sqlx::test(migrations = false)]
async fn a_hard_title_purge_locks_the_documents_before_the_title(pool: PgPool) {
    let docs = Arc::new(Docs::new(&pool).await);
    let title = docs.title().await;
    let attached = docs
        .attach(
            form(DocType::Pedido, &[LinkTarget::Title(title.id())]),
            pdf("locked"),
        )
        .await;
    let mut linker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.documents WHERE id = $1 FOR UPDATE")
        .bind(attached.view.document.id())
        .execute(&mut *linker)
        .await
        .unwrap();

    let purge = {
        let docs = docs.clone();
        let title = title.clone();
        tokio::spawn(async move { purge_manual_title(&docs, &title).await })
    };
    let mut waiting = false;
    for _ in 0..200 {
        waiting = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(waiting, "the purge waits on the document");

    // While it waits for the document it holds no title lock, so `link` cannot deadlock with it.
    let mut other = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.titles WHERE id = $1 FOR UPDATE NOWAIT")
        .bind(title.id())
        .execute(&mut *other)
        .await
        .unwrap();
    other.rollback().await.unwrap();

    linker.commit().await.unwrap();
    purge.await.unwrap();
    assert_eq!(live_links(&pool, attached.view.document.id()).await, 0);
}

async fn proof_paid_on(docs: &Docs, settlement: &Settlement, marker: &str) -> DocumentAnswer {
    docs.attach(
        CreateForm {
            fields: fields(&[("amount", "10000"), ("paid_on", "2026-10-12")]),
            ..form(
                DocType::Comprovante,
                &[LinkTarget::Settlement(settlement.id())],
            )
        },
        pdf(marker),
    )
    .await
}

#[sqlx::test(migrations = false)]
async fn documents_created_together_whose_names_collide_get_distinct_export_paths(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 50_000, 0, 0).await;
    let first = proof_paid_on(&docs, &settlement, "first").await;
    let second = proof_paid_on(&docs, &settlement, "second").await;
    assert_eq!(first.file_name, second.file_name, "the names collide");

    let (files, _) =
        crate::infra::database::export::export_company_page(&pool, docs.company_id(), None, 1)
            .await
            .unwrap();
    let mut paths: Vec<String> = files
        .iter()
        .map(|entry| entry.path().to_string())
        .filter(|path| path.starts_with("financeiro/documentos/"))
        .collect();
    paths.sort();
    let (stem, extension) = first.file_name.rsplit_once('.').unwrap();
    let folder = DocType::Comprovante.file_prefix();
    let mut expected: Vec<String> = [&first, &second]
        .iter()
        .map(|answer| {
            format!(
                "financeiro/documentos/{folder}/{stem}-{}.{extension}",
                answer.view.current.id
            )
        })
        .collect();
    expected.sort();
    assert_eq!(paths, expected);
    assert_ne!(
        paths[0], paths[1],
        "documents created together still get distinct paths"
    );
}

/// QA (independent) for the document export collision suffix (full version id): three
/// documents created back to back with the same name, one with another name, all in the CSV.
#[sqlx::test(migrations = false)]
async fn qa_colliding_documents_get_unique_case_insensitive_paths_matching_the_csv(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let title = docs.title().await;
    let settlement = docs.settle(&title, 50_000, 0, 0).await;
    let a = proof_paid_on(&docs, &settlement, "a").await;
    let b = proof_paid_on(&docs, &settlement, "b").await;
    let c = proof_paid_on(&docs, &settlement, "c").await;
    let other = docs
        .attach(
            CreateForm {
                fields: fields(&[("amount", "10000"), ("paid_on", "2026-10-13")]),
                ..form(
                    DocType::Comprovante,
                    &[LinkTarget::Settlement(settlement.id())],
                )
            },
            pdf("d"),
        )
        .await;
    assert_eq!(a.file_name, b.file_name);
    assert_eq!(a.file_name, c.file_name);
    assert_ne!(a.file_name, other.file_name);

    let (files, more) =
        crate::infra::database::export::export_company_page(&pool, docs.company_id(), None, 1)
            .await
            .unwrap();
    let csv: String = files
        .iter()
        .filter(|entry| entry.path().starts_with("financeiro/documentos"))
        .map(|entry| String::from_utf8_lossy(entry.bytes()).to_string())
        .collect();
    let paths: Vec<String> = files
        .iter()
        .map(|entry| entry.path().to_string())
        .filter(|path| path.starts_with("financeiro/documentos/"))
        .collect();

    assert!(!more);
    assert_eq!(paths.len(), 4, "one stored file per document");
    let lowered: std::collections::HashSet<String> =
        paths.iter().map(|p| p.to_lowercase()).collect();
    assert_eq!(lowered.len(), 4, "no two paths collide, ignoring case");
    for path in &paths {
        assert!(csv.contains(path.as_str()), "the CSV lists {path}");
    }
    for answer in [&a, &b, &c] {
        let id = answer.view.current.id.to_string();
        assert!(
            paths.iter().any(|p| p.contains(&id)),
            "a colliding document carries its full version id"
        );
    }
    let (stem, extension) = other.file_name.rsplit_once('.').unwrap();
    let plain = format!(
        "financeiro/documentos/{}/{stem}.{extension}",
        DocType::Comprovante.file_prefix()
    );
    assert!(
        paths.contains(&plain),
        "the unique name stays unsuffixed: {paths:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_note_canceled_after_the_close_marks_the_month(pool: PgPool) {
    let docs = Docs::new(&pool).await;
    let project = ProjectFiscalNoteUseCase::new(docs.repositories.documents.clone());
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, DATE '2026-08-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(docs.company_id())
    .execute(&pool)
    .await
    .unwrap();
    let invoice_id = Uuid::now_v7();
    let event = |status: &str, version: i64| FiscalNoteChanged {
        company_id: docs.company_id(),
        invoice_id,
        access_key: None,
        direction: "issued".to_string(),
        status: status.to_string(),
        operation: None,
        operation_id: None,
        version,
        issued_on: chrono::NaiveDate::from_ymd_opt(2026, 8, 10),
        replay: false,
        number: Some(42),
        homologation: false,
    };
    for (status, version) in [("active", 1), ("inactive", 2), ("inactive", 3)] {
        project
            .handle(&docs.system(), &event(status, version))
            .await
            .unwrap();
    }
    let marks: Vec<Option<i64>> =
        sqlx::query_scalar("SELECT invoice_number FROM finance.month_close_marks")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(marks, vec![Some(42)]);
    for (status, version) in [("active", 1), ("inactive", 2)] {
        let test_note = FiscalNoteChanged {
            invoice_id: Uuid::from_u128(7),
            homologation: true,
            ..event(status, version)
        };
        project.handle(&docs.system(), &test_note).await.unwrap();
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.month_close_marks")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}
