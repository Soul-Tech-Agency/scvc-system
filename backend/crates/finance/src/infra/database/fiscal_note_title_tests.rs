//! ADR 0018 S3 against PostgreSQL: M2 (the column, its CHECK, the unique index, the "sem nota
//! fiscal" view), the `nfe-title:` lock, the second confirm and its race, and the public queries
//! fiscal reads.
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{CompanyRole, Duplicata};
use shared_kernel::{Caller, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::fiscal_note_titles::{
    PgFiscalNoteTitles, find_matching_operations, find_title_by_fiscal_invoice,
};
use super::queries::find_operation_ids;
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::ports::fiscal_note_reader::{NoteForTitle, NoteMark, NoteOperationKind};
use crate::application::queries::fiscal_note::{MAX_MATCHES, MatchQuery, MatchVisibility};
use crate::application::queries::operation::OperationKind;
use crate::application::repositories::traits::fiscal_note_title_repository::{
    FiscalNoteTitleRepository, TitleFromNote,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::title::from_fiscal_note::{
    CreateTitleFromFiscalNoteRequest, CreateTitleFromFiscalNoteResponse,
    CreateTitleFromFiscalNoteUseCase, FromNoteDeps, TitleDraftFromFiscalNoteUseCase,
    TitleDraftRequest,
};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::infra::database::document_tests::Docs;

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

struct Case {
    docs: Docs,
    notes: Arc<FakeFiscalNoteReader>,
    deps: FromNoteDeps,
}

impl Case {
    async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        let notes = Arc::new(FakeFiscalNoteReader::default());
        let deps = FromNoteDeps {
            repositories: docs.repositories.clone(),
            ports: docs.kit.ports.clone(),
            notes: notes.clone(),
            titles: Arc::new(PgFiscalNoteTitles::new(pool.clone())),
        };
        Self { docs, notes, deps }
    }

    fn company_id(&self) -> Uuid {
        self.docs.company_id()
    }

    fn note(&self) -> NoteForTitle {
        let note = NoteForTitle {
            invoice_id: Uuid::now_v7(),
            number: "77".to_string(),
            issued_on: date("2026-11-01"),
            recorded_month: None,
            total: 200_000,
            company_role: CompanyRole::Recipient,
            cte: false,
            partner_id: Some(self.docs.kit.supplier),
            duplicatas: vec![
                Duplicata {
                    position: 1,
                    number: Some("001".to_string()),
                    due_on: date("2026-12-10"),
                    amount: 120_000,
                },
                Duplicata {
                    position: 2,
                    number: Some("002".to_string()),
                    due_on: date("2027-01-10"),
                    amount: 80_000,
                },
            ],
            operation: None,
            mark: NoteMark::SignatureNotVerified,
            xml_sha256: Some("a".repeat(64)),
            active: true,
        };
        self.notes.insert(self.company_id(), note.clone());
        note
    }

    async fn hash(&self, invoice_id: Uuid) -> String {
        TitleDraftFromFiscalNoteUseCase::new(self.deps.clone())
            .handle(
                &self.docs.owner(),
                TitleDraftRequest {
                    invoice_id,
                    today: date("2026-11-07"),
                },
            )
            .await
            .unwrap()
            .draft_sha256
    }

    fn create(
        &self,
        invoice_id: Uuid,
        hash: String,
    ) -> impl std::future::Future<Output = Result<CreateTitleFromFiscalNoteResponse, UseCaseError>>
    + Send
    + 'static {
        let deps = self.deps.clone();
        let actor = self.docs.owner();
        let category_id = self.docs.expense.id();
        async move {
            CreateTitleFromFiscalNoteUseCase::new(deps)
                .handle(
                    &actor,
                    CreateTitleFromFiscalNoteRequest {
                        invoice_id,
                        category_id,
                        description: None,
                        draft_sha256: hash,
                        confirm_duplicate: false,
                    },
                )
                .await
        }
    }

    async fn live_titles_of(&self, invoice_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.titles
             WHERE company_id = $1 AND fiscal_invoice_id = $2 AND deleted_at IS NULL",
        )
        .bind(self.company_id())
        .bind(invoice_id)
        .fetch_one(&self.docs.pool)
        .await
        .unwrap()
    }

    fn seed(&self) -> Seed {
        Seed {
            pool: self.docs.pool.clone(),
            company_id: self.company_id(),
            category_id: self.docs.expense.id(),
            payroll_category_id: self.docs.payroll.id(),
        }
    }
}

async fn wait_for_a_blocked_advisory_lock(pool: &PgPool) {
    for _ in 0..100 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND NOT granted",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the create never waited for the nfe-title lock");
}

#[sqlx::test(migrations = false)]
async fn the_confirm_stores_a_manual_title_naming_the_note_once(pool: PgPool) {
    let case = Case::new(&pool).await;
    let note = case.note();
    let hash = case.hash(note.invoice_id).await;

    let first = case.create(note.invoice_id, hash.clone()).await.unwrap();
    let second = case.create(note.invoice_id, hash).await.unwrap();

    assert!(first.created);
    assert!(!second.created);
    let title = first.data.unwrap().title;
    assert_eq!(second.data.unwrap().title.id(), title.id());
    let stored = case
        .docs
        .repositories
        .titles
        .find(case.company_id(), title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.fiscal_invoice_id(), Some(note.invoice_id));
    assert_eq!(stored.amount(), 200_000);
    assert_eq!(stored.installments().len(), 2);
    assert_eq!(case.live_titles_of(note.invoice_id).await, 1);
    assert_eq!(case.docs.audits("finance.title.register").await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_confirms_at_once_leave_one_title_and_answer_it_to_both(pool: PgPool) {
    let case = Case::new(&pool).await;
    let note = case.note();
    let hash = case.hash(note.invoice_id).await;

    let (a, b) = tokio::join!(
        tokio::spawn(case.create(note.invoice_id, hash.clone())),
        tokio::spawn(case.create(note.invoice_id, hash)),
    );
    let (a, b) = (a.unwrap().unwrap(), b.unwrap().unwrap());

    assert_ne!(a.created, b.created);
    assert_eq!(a.data.unwrap().title.id(), b.data.unwrap().title.id());
    assert_eq!(case.live_titles_of(note.invoice_id).await, 1);
}

/// Amendment 2 L6: fiscal's link holds the `nfe-title:` lock while it reads finance and links;
/// the create waits for it and then sees the link.
#[sqlx::test(migrations = false)]
async fn linking_and_creating_a_title_for_the_same_note_at_once_leaves_one_payable(pool: PgPool) {
    let case = Case::new(&pool).await;
    let note = case.note();
    let hash = case.hash(note.invoice_id).await;

    let mut link = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))")
        .bind(note.invoice_id)
        .execute(&mut *link)
        .await
        .unwrap();
    assert_eq!(
        find_title_by_fiscal_invoice(&pool, case.company_id(), note.invoice_id)
            .await
            .unwrap(),
        None
    );
    let create = tokio::spawn(case.create(note.invoice_id, hash));
    wait_for_a_blocked_advisory_lock(&pool).await;
    // Fiscal links the note to a purchase and commits.
    case.notes
        .change(case.company_id(), note.invoice_id, |note| {
            note.operation = Some((NoteOperationKind::Purchase, Uuid::now_v7()));
        });
    link.commit().await.unwrap();

    let error = create.await.unwrap().unwrap_err();
    assert!(matches!(
        error,
        UseCaseError::Domain(DomainError::Rule {
            code: "invoice_operation_has_title",
            ..
        })
    ));
    assert_eq!(case.live_titles_of(note.invoice_id).await, 0);
}

fn manual_payable(case: &Case) -> Title {
    Title::new(TitleDraft {
        company_id: case.company_id(),
        kind: TitleKind::Payable,
        partner_id: Some(case.docs.kit.supplier),
        description: "Conta da nota",
        category_id: case.docs.expense.id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: date("2026-12-10"),
            amount: 200_000,
        }],
    })
    .unwrap()
}

async fn commit_title(case: &Case, change: Stored<Title>) {
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "title",
        change.entity().id(),
    ));
    changes.titles.push(change);
    assert!(
        case.docs
            .repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrations = false)]
async fn a_title_of_a_closed_month_is_not_written(pool: PgPool) {
    let case = Case::new(&pool).await;
    let note = case.note();
    let hash = case.hash(note.invoice_id).await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, '2026-12-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(case.company_id())
    .execute(&pool)
    .await
    .unwrap();

    assert!(matches!(
        case.create(note.invoice_id, hash).await,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-12-01")
    ));
    assert_eq!(case.live_titles_of(note.invoice_id).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_unique_index_answers_the_existing_title_and_a_removal_frees_the_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = Uuid::now_v7();
    let mut first = manual_payable(&case);
    first.name_fiscal_invoice(invoice_id).unwrap();
    commit_title(&case, Stored::New(first.clone())).await;
    let titles = PgFiscalNoteTitles::new(pool.clone());
    let action = ActionPerformed::new(&Caller::system(None), "finance.test", "title", invoice_id);

    // Past the live check (a race): the index catches it, nothing is written.
    let mut second = manual_payable(&case);
    second.name_fiscal_invoice(invoice_id).unwrap();
    let lock = titles
        .lock(case.company_id(), invoice_id, &[])
        .await
        .unwrap();
    assert_eq!(
        lock.create(&second, &[], &action).await.unwrap(),
        TitleFromNote::Existing(first.id())
    );
    assert_eq!(case.live_titles_of(invoice_id).await, 1);

    // A removed title no longer holds the note; its column stays as history.
    let mut removed = first.clone();
    removed.remove();
    commit_title(&case, Stored::Changed(removed)).await;
    assert_eq!(
        titles
            .by_fiscal_invoice(case.company_id(), invoice_id)
            .await
            .unwrap(),
        None
    );
    let lock = titles
        .lock(case.company_id(), invoice_id, &[])
        .await
        .unwrap();
    assert_eq!(
        lock.create(&second, &[], &action).await.unwrap(),
        TitleFromNote::Created
    );
    assert_eq!(
        titles
            .by_fiscal_invoice(case.company_id(), invoice_id)
            .await
            .unwrap()
            .map(|title| title.id()),
        Some(second.id())
    );
    let kept: Option<Uuid> =
        sqlx::query_scalar("SELECT fiscal_invoice_id FROM finance.titles WHERE id = $1")
            .bind(first.id())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(kept, Some(invoice_id));
}

#[sqlx::test(migrations = false)]
async fn an_update_keeps_the_note_of_the_title(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = Uuid::now_v7();
    let mut title = manual_payable(&case);
    title.name_fiscal_invoice(invoice_id).unwrap();
    commit_title(&case, Stored::New(title.clone())).await;

    title.describe("Outra descrição").unwrap();
    commit_title(&case, Stored::Changed(title.clone())).await;

    let stored = case
        .docs
        .repositories
        .titles
        .find(case.company_id(), title.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.description(), "Outra descrição");
    assert_eq!(stored.fiscal_invoice_id(), Some(invoice_id));
}

#[sqlx::test(migrations = false)]
async fn only_a_manual_title_names_a_note_in_the_table(pool: PgPool) {
    let case = Case::new(&pool).await;
    let title = manual_payable(&case);
    commit_title(&case, Stored::New(title.clone())).await;

    let error = sqlx::query(
        "UPDATE finance.titles SET origin = 'purchase', origin_id = $2, fiscal_invoice_id = $3
         WHERE id = $1",
    )
    .bind(title.id())
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().constraint(),
        Some("titles_fiscal_invoice_manual_check")
    );
}

async fn project_note(pool: &PgPool, company_id: Uuid, invoice_id: Uuid, status: &str) {
    sqlx::query(
        "INSERT INTO finance.fiscal_notes
           (invoice_id, company_id, access_key, direction, status, source_version, updated_at)
         VALUES ($1, $2, NULL, 'received', $3, 1, now())
         ON CONFLICT (invoice_id) DO UPDATE SET status = EXCLUDED.status",
    )
    .bind(invoice_id)
    .bind(company_id)
    .bind(status)
    .execute(pool)
    .await
    .unwrap();
}

async fn missing_invoice(pool: &PgPool, company_id: Uuid, title_id: Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.titles_missing_invoice
                        WHERE company_id = $1 AND title_id = $2)",
    )
    .bind(company_id)
    .bind(title_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_title_made_from_an_active_note_has_its_nota_fiscal(pool: PgPool) {
    let case = Case::new(&pool).await;
    let company_id = case.company_id();
    let invoice_id = Uuid::now_v7();
    let mut title = manual_payable(&case);
    title.name_fiscal_invoice(invoice_id).unwrap();
    commit_title(&case, Stored::New(title.clone())).await;
    let plain = manual_payable(&case);
    commit_title(&case, Stored::New(plain.clone())).await;

    // Before fiscal's projection arrives, and for a note of another company with the same id.
    assert!(missing_invoice(&pool, company_id, title.id()).await);
    project_note(&pool, Uuid::now_v7(), invoice_id, "active").await;
    assert!(missing_invoice(&pool, company_id, title.id()).await);
    sqlx::query("DELETE FROM finance.fiscal_notes WHERE invoice_id = $1")
        .bind(invoice_id)
        .execute(&pool)
        .await
        .unwrap();

    project_note(&pool, company_id, invoice_id, "active").await;
    assert!(!missing_invoice(&pool, company_id, title.id()).await);
    assert!(missing_invoice(&pool, company_id, plain.id()).await);

    project_note(&pool, company_id, invoice_id, "inactive").await;
    assert!(missing_invoice(&pool, company_id, title.id()).await);
}

#[sqlx::test(migrations = false)]
async fn title_by_fiscal_invoice_reads_the_live_title_of_the_company_only(pool: PgPool) {
    let case = Case::new(&pool).await;
    let note = case.note();
    let hash = case.hash(note.invoice_id).await;
    let title = case
        .create(note.invoice_id, hash)
        .await
        .unwrap()
        .data
        .unwrap()
        .title;

    let found = find_title_by_fiscal_invoice(&pool, case.company_id(), note.invoice_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, title.id());
    assert_eq!(found.kind, "payable");
    assert_eq!(found.description, "NF-e 77 – Posto Estrada");
    assert!(!found.payroll);
    assert_eq!(
        find_title_by_fiscal_invoice(&pool, Uuid::now_v7(), note.invoice_id)
            .await
            .unwrap(),
        None
    );

    let mut payroll = manual_payable(&case);
    payroll.categorize(case.docs.payroll.id());
    let invoice_id = Uuid::now_v7();
    payroll.name_fiscal_invoice(invoice_id).unwrap();
    commit_title(&case, Stored::New(payroll)).await;
    assert!(
        find_title_by_fiscal_invoice(&pool, case.company_id(), invoice_id)
            .await
            .unwrap()
            .unwrap()
            .payroll
    );
}

struct Seed {
    pool: PgPool,
    company_id: Uuid,
    category_id: Uuid,
    payroll_category_id: Uuid,
}

impl Seed {
    async fn purchase(&self, producer: Uuid, on: &str, status: &str, values: &[i64]) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, status, created_at)
             VALUES ($1, $2, $3, $4, 60000, $5, $6, now())",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(producer)
        .bind(Uuid::now_v7())
        .bind(date(on))
        .bind(status)
        .execute(&self.pool)
        .await
        .unwrap();
        for (line, value) in (1_i16..).zip(values) {
            sqlx::query(
                "INSERT INTO finance.purchase_items
                   (purchase_id, line, quantity, price_per_sack, value)
                 VALUES ($1, $2, 60000, 10000, $3)",
            )
            .bind(id)
            .bind(line)
            .bind(value)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }

    async fn input_purchase(&self, supplier: Uuid, on: &str, status: &str, cost: i64) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, now())",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(supplier)
        .bind(date(on))
        .bind(self.category_id)
        .bind(status)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.input_purchase_items
               (input_purchase_id, line, product_id, quantity, cost)
             VALUES ($1, 1, $2, 10, $3)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(cost)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn freight(
        &self,
        carrier: Uuid,
        value: Option<i64>,
        informed: Option<i64>,
        removed: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.freights
               (id, company_id, carrier_id, terms, company_pays, informed_value, created_at,
                deleted_at)
             VALUES ($1, $2, $3, 'cif', $4, $5, now(), $6)",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(carrier)
        .bind(value.is_some())
        .bind(informed)
        .bind(removed.then(Utc::now))
        .execute(&self.pool)
        .await
        .unwrap();
        if let Some(value) = value {
            sqlx::query(
                "INSERT INTO finance.freight_payments (freight_id, method, rate, value, due_on)
                 VALUES ($1, 'fixed', $2, $2, '2026-12-01')",
            )
            .bind(id)
            .bind(value)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }

    async fn sale(&self, buyer: Uuid, on: &str, status: &str, value: i64) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
                sold_on, occurred_at, status, created_at)
             VALUES ($1, $2, $3, 'exit', $4, $5, 60000, $6, now(), $7, now())",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(Uuid::now_v7())
        .bind(buyer)
        .bind(Uuid::now_v7())
        .bind(date(on))
        .bind(status)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.sale_items (sale_id, line, quantity, price_per_sack, value)
             VALUES ($1, 1, 60000, 10000, $2)",
        )
        .bind(id)
        .bind(value)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn title(&self, partner: Uuid, kind: &str, amounts: &[i64], flags: TitleFlags) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at,
                deleted_at, fiscal_invoice_id)
             VALUES ($1, $2, $3, $4, 'Conta manual', $5, 'manual', now(), $6, $7)",
        )
        .bind(id)
        .bind(self.company_id)
        .bind(kind)
        .bind(partner)
        .bind(if flags.payroll {
            self.payroll_category_id
        } else {
            self.category_id
        })
        .bind(flags.removed.then(Utc::now))
        .bind(flags.fiscal_invoice_id)
        .execute(&self.pool)
        .await
        .unwrap();
        for (number, amount) in (1_i16..).zip(amounts) {
            sqlx::query(
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $2, $3, '2026-12-01', $4, 0)",
            )
            .bind(id)
            .bind(self.company_id)
            .bind(number)
            .bind(amount)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }
}

#[derive(Default, Clone, Copy)]
struct TitleFlags {
    payroll: bool,
    removed: bool,
    fiscal_invoice_id: Option<Uuid>,
}

fn query(partner_id: Uuid, total: i64, role: CompanyRole) -> MatchQuery {
    MatchQuery {
        partner_id,
        total,
        role,
        issued_on: date("2026-11-01"),
    }
}

const ALL: MatchVisibility = MatchVisibility {
    titles: true,
    payroll: true,
};

fn sorted(mut items: Vec<(OperationKind, Uuid)>) -> Vec<(OperationKind, Uuid)> {
    items.sort_by_key(|(_, id)| *id);
    items
}

#[sqlx::test(migrations = false)]
async fn matching_operations_reads_alive_operations_of_the_partner_for_exactly_the_total(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let seed = case.seed();
    let plain = TitleFlags::default();
    let (supplier, buyer, other) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let purchase = seed
        .purchase(supplier, "2026-10-30", "priced", &[60_000, 40_000])
        .await;
    let input = seed
        .input_purchase(supplier, "2026-10-20", "registered", 100_000)
        .await;
    let with_freight = seed
        .input_purchase(supplier, "2026-10-19", "registered", 90_000)
        .await;
    sqlx::query("UPDATE finance.input_purchases SET freight_value = 10000 WHERE id = $1")
        .bind(with_freight)
        .execute(&pool)
        .await
        .unwrap();
    let freight = seed.freight(supplier, Some(100_000), None, false).await;
    let informed = seed.freight(supplier, None, Some(100_000), false).await;
    let payable = seed
        .title(supplier, "payable", &[50_000, 50_000], plain)
        .await;
    // Not matches: another total, canceled or reverted, removed, another partner, a title made
    // from a note, a removed title.
    seed.purchase(supplier, "2026-10-30", "priced", &[100_001])
        .await;
    seed.purchase(supplier, "2026-10-30", "canceled", &[100_000])
        .await;
    seed.input_purchase(supplier, "2026-10-20", "reverted", 100_000)
        .await;
    seed.freight(supplier, Some(100_000), None, true).await;
    seed.purchase(other, "2026-10-30", "priced", &[100_000])
        .await;
    seed.title(
        supplier,
        "payable",
        &[100_000],
        TitleFlags {
            fiscal_invoice_id: Some(Uuid::now_v7()),
            ..plain
        },
    )
    .await;
    seed.title(
        supplier,
        "payable",
        &[100_000],
        TitleFlags {
            removed: true,
            ..plain
        },
    )
    .await;
    let supplier_receivable = seed.title(supplier, "receivable", &[100_000], plain).await;
    let sale = seed.sale(buyer, "2026-11-02", "pending", 100_000).await;
    seed.sale(buyer, "2026-11-02", "reverted", 100_000).await;
    let receivable = seed.title(buyer, "receivable", &[100_000], plain).await;
    // Another company's purchase of the same partner and total.
    Seed {
        company_id: Uuid::now_v7(),
        ..case.seed()
    }
    .purchase(supplier, "2026-10-30", "priced", &[100_000])
    .await;

    let matches = find_matching_operations(
        &pool,
        case.company_id(),
        &[
            query(supplier, 100_000, CompanyRole::Recipient),
            query(buyer, 100_000, CompanyRole::Issuer),
            query(supplier, 100_000, CompanyRole::Issuer),
        ],
        ALL,
    )
    .await
    .unwrap();

    let of = |index: usize| {
        sorted(
            matches
                .iter()
                .filter(|matched| matched.query == index)
                .map(|matched| (matched.kind, matched.id))
                .collect(),
        )
    };
    assert_eq!(
        of(0),
        sorted(vec![
            (OperationKind::Purchase, purchase),
            (OperationKind::InputPurchase, input),
            (OperationKind::InputPurchase, with_freight),
            (OperationKind::Freight, freight),
            (OperationKind::Freight, informed),
            (OperationKind::Title, payable),
        ])
    );
    assert_eq!(
        of(1),
        sorted(vec![
            (OperationKind::Sale, sale),
            (OperationKind::Title, receivable),
        ])
    );
    assert_eq!(of(2), [(OperationKind::Title, supplier_receivable)]);

    let first = matches.iter().find(|matched| matched.query == 0).unwrap();
    assert_eq!(first.id, purchase, "the closest to the note's date first");
    assert_eq!(first.label, "Compra de 30/10/2026");
    assert_eq!(
        matches
            .iter()
            .find(|matched| matched.id == payable)
            .unwrap()
            .label,
        "Conta manual"
    );
    assert_eq!(
        find_matching_operations(
            &pool,
            Uuid::now_v7(),
            &[query(supplier, 100_000, CompanyRole::Recipient)],
            ALL
        )
        .await
        .unwrap(),
        []
    );
}

#[sqlx::test(migrations = false)]
async fn matching_operations_hides_titles_by_visibility_and_caps_each_query(pool: PgPool) {
    let case = Case::new(&pool).await;
    let seed = case.seed();
    let supplier = Uuid::now_v7();
    let plain = seed
        .title(supplier, "payable", &[100_000], TitleFlags::default())
        .await;
    let payroll = seed
        .title(
            supplier,
            "payable",
            &[100_000],
            TitleFlags {
                payroll: true,
                ..TitleFlags::default()
            },
        )
        .await;
    let purchase = seed
        .purchase(supplier, "2026-11-01", "priced", &[100_000])
        .await;
    let ask = [query(supplier, 100_000, CompanyRole::Recipient)];
    let ids = |visibility: MatchVisibility| {
        let pool = pool.clone();
        let company_id = case.company_id();
        let ask = ask.clone();
        async move {
            let mut ids: Vec<Uuid> = find_matching_operations(&pool, company_id, &ask, visibility)
                .await
                .unwrap()
                .into_iter()
                .map(|matched| matched.id)
                .collect();
            ids.sort();
            ids
        }
    };
    let ordered = |mut ids: Vec<Uuid>| {
        ids.sort();
        ids
    };

    assert_eq!(ids(ALL).await, ordered(vec![plain, payroll, purchase]));
    assert_eq!(
        ids(MatchVisibility {
            titles: true,
            payroll: false
        })
        .await,
        ordered(vec![plain, purchase])
    );
    assert_eq!(
        ids(MatchVisibility {
            titles: false,
            payroll: true
        })
        .await,
        vec![purchase]
    );

    let many = Uuid::now_v7();
    for _ in 0..MAX_MATCHES + 3 {
        seed.purchase(many, "2026-11-01", "pending", &[5_000]).await;
    }
    let capped = find_matching_operations(
        &pool,
        case.company_id(),
        &[query(many, 5_000, CompanyRole::Recipient)],
        ALL,
    )
    .await
    .unwrap();
    assert_eq!(capped.len(), MAX_MATCHES);
}

#[sqlx::test(migrations = false)]
async fn operation_ids_of_titles_are_live_manual_titles_of_the_company_without_a_note(
    pool: PgPool,
) {
    let case = Case::new(&pool).await;
    let seed = case.seed();
    let partner = Uuid::now_v7();
    let live = seed
        .title(partner, "payable", &[1_000], TitleFlags::default())
        .await;
    let removed = seed
        .title(
            partner,
            "payable",
            &[1_000],
            TitleFlags {
                removed: true,
                ..TitleFlags::default()
            },
        )
        .await;
    // ADR 0018 Note 2 CR-I1: the title made from note A's duplicatas cannot be note B's.
    let from_note = seed
        .title(
            partner,
            "payable",
            &[1_000],
            TitleFlags {
                fiscal_invoice_id: Some(Uuid::now_v7()),
                ..TitleFlags::default()
            },
        )
        .await;

    assert_eq!(
        find_operation_ids(
            &pool,
            case.company_id(),
            OperationKind::Title,
            &[live, removed, from_note, Uuid::now_v7()]
        )
        .await
        .unwrap(),
        [live]
    );
    assert_eq!(
        find_operation_ids(&pool, Uuid::now_v7(), OperationKind::Title, &[live])
            .await
            .unwrap(),
        Vec::<Uuid>::new()
    );
}
