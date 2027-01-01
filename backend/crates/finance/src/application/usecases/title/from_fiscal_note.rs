//! "Criar conta a pagar/receber a partir das duplicatas" (ADR 0018 Decision 9, Amendment 1
//! L6, Amendment 2 L5/L6; spec AC-25): the preview and the create of a manual title from a
//! fiscal note's duplicatas.
use std::sync::Arc;

use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{CompanyRole, FutureDelivery, NoteDirection, NoteReading};
use shared_kernel::value_objects::{PAYROLL_READ, PartnerType};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::repeated::{NewTitle, repeated};
use super::{InstallmentInput, TitleView, capped_installments, drafts, label_ids, title_json};
use crate::application::ports::fiscal_note_reader::{
    FiscalNoteReader, NoteForTitle, NoteMark, NoteOperationKind,
};
use crate::application::queries::fiscal_note::{MatchQuery, MatchVisibility};
use crate::application::queries::operation::OperationKind;
use crate::application::repositories::traits::fiscal_note_title_repository::{
    FiscalNoteTitleRepository, TitleFromNote,
};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::paid_by_other::is_payroll;
use crate::application::usecases::period_lock::due_months;
use crate::application::usecases::{
    Labels, Ports, Repositories, conflict, hides_pay, invalid, load_labels, rule,
};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::title::{Title, TitleDraft};
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The note's permission finance checks besides `title:create` (user decision 3a).
pub const INVOICE_READ: &str = "invoice:read";

/// How many days from the note's date something already registered may be the same bill.
const SAME_BILL_DAYS: i64 = 30;

pub const ALREADY_REGISTERED: &str = "Este parceiro já tem um registro com este valor, perto da data da nota. Confira antes de salvar.";

/// Owner, or both `title:create` and `invoice:read`.
fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("title:create")?;
    actor.require(INVOICE_READ)
}

/// What the dependencies of both usecases are.
#[derive(Clone)]
pub struct FromNoteDeps {
    pub repositories: Repositories,
    pub ports: Ports,
    pub notes: Arc<dyn FiscalNoteReader>,
    pub titles: Arc<dyn FiscalNoteTitleRepository>,
}

/// One installment of the draft, numbered by due date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftInstallment {
    pub number: i16,
    pub due_on: NaiveDate,
    pub amount: i64,
}

/// The title the duplicatas would make, as the preview shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteTitleDraft {
    pub invoice_id: Uuid,
    pub kind: TitleKind,
    pub partner_id: Option<Uuid>,
    pub installments: Vec<DraftInstallment>,
    pub total: i64,
    pub note_total: i64,
    pub note_number: String,
    pub mark: NoteMark,
}

impl NoteTitleDraft {
    /// The draft of a live note, or the refusal that stops any title from it.
    fn of(note: &NoteForTitle) -> Result<Self, UseCaseError> {
        match note.operation {
            Some((NoteOperationKind::Title, _)) => {
                return Err(rule(
                    "invoice_linked_to_title",
                    "Esta nota já está ligada a uma conta.",
                ));
            }
            Some(_) => {
                return Err(rule(
                    "invoice_operation_has_title",
                    "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta.",
                ));
            }
            None => {}
        }
        if note.duplicatas.is_empty() {
            return Err(rule(
                "fiscal_note_without_duplicatas",
                "A nota não tem duplicatas para criar a conta.",
            ));
        }
        let mut duplicatas: Vec<(NaiveDate, u16, i64)> = note
            .duplicatas
            .iter()
            .map(|duplicata| (duplicata.due_on, duplicata.position, duplicata.amount))
            .collect();
        duplicatas.sort();
        let installments: Vec<DraftInstallment> = duplicatas
            .into_iter()
            .zip(1_i16..)
            .map(|((due_on, _, amount), number)| DraftInstallment {
                number,
                due_on,
                amount,
            })
            .collect();
        // Fiscal keeps each `vDup` as read (any positive i64): the sum is taken wide and a
        // total past i64 is refused, so the preview and the confirm fail the same way.
        let total = installments
            .iter()
            .map(|installment| i128::from(installment.amount))
            .sum::<i128>();
        let total = i64::try_from(total).map_err(|_| {
            invalid(
                "installments",
                "A soma das duplicatas da nota passa do valor máximo aceito.",
            )
        })?;
        capped_installments(&inputs(&installments))?;
        Ok(Self {
            invoice_id: note.invoice_id,
            kind: match note.company_role {
                CompanyRole::Recipient => TitleKind::Payable,
                CompanyRole::Issuer => TitleKind::Receivable,
            },
            partner_id: note.partner_id,
            total,
            installments,
            note_total: note.total,
            note_number: note.number.clone(),
            mark: note.mark,
        })
    }

    pub fn total_differs(&self) -> bool {
        self.total != self.note_total
    }

    pub fn past_due(&self, today: NaiveDate) -> usize {
        self.installments
            .iter()
            .filter(|installment| installment.due_on < today)
            .count()
    }

    /// "NF-e {número} – {parceiro}", or without the partner when its name is unknown.
    pub fn description(&self, partner_name: Option<&str>) -> String {
        match partner_name {
            Some(name) => format!("NF-e {} – {name}", self.note_number),
            None => format!("NF-e {}", self.note_number),
        }
    }

    /// The hash the confirm must send back: what the title would be made of. The existing
    /// title, the warnings, and the description are left out.
    pub fn sha256(&self) -> String {
        let mut canonical = format!(
            "v1|{}|{}|{}|{}|{}",
            self.invoice_id,
            self.kind.as_str(),
            self.partner_id.map(|id| id.to_string()).unwrap_or_default(),
            self.note_total,
            self.mark.as_str(),
        );
        for installment in &self.installments {
            canonical.push_str(&format!(
                "|{}:{}:{}",
                installment.number, installment.due_on, installment.amount
            ));
        }
        hex::encode(Sha256::digest(canonical.as_bytes()))
    }

    fn inputs(&self) -> Vec<InstallmentInput> {
        inputs(&self.installments)
    }
}

fn inputs(installments: &[DraftInstallment]) -> Vec<InstallmentInput> {
    installments
        .iter()
        .map(|installment| InstallmentInput {
            due_on: installment.due_on,
            amount: installment.amount,
        })
        .collect()
}

/// An entry note (`tpNF` 0) brings goods in for its issuer, a purchase or a return, so it never
/// makes a title here, whoever issued it.
fn refuse_entry(note: &NoteForTitle, reading: Option<NoteReading>) -> Result<(), UseCaseError> {
    if reading.map(|reading| reading.direction) != Some(NoteDirection::Inbound) {
        return Ok(());
    }
    Err(rule(
        "fiscal_note_is_entry",
        match note.company_role {
            CompanyRole::Issuer => {
                "Esta é uma nota de entrada da própria empresa e não vira conta. Se for compra de grão, registre a compra."
            }
            CompanyRole::Recipient => {
                "Esta é uma nota de entrada de outra empresa e não vira conta. Se ela comprou de você, registre a venda."
            }
        },
    ))
}

/// One sale for future delivery is one debt, whatever its notes (user, FIS-50): neither the note of
/// the whole value nor the one of each trip makes a title, because the purchase or the sale does.
fn refuse_future_delivery(
    note: &NoteForTitle,
    reading: Option<NoteReading>,
) -> Result<(), UseCaseError> {
    let Some(kind) = reading.and_then(|reading| reading.future_delivery) else {
        return Ok(());
    };
    Err(rule(
        "fiscal_note_future_delivery",
        match (note.company_role, kind) {
            (CompanyRole::Recipient, FutureDelivery::Invoice) => {
                "Esta é uma nota de venda para entrega futura: a mercadoria vem depois, em outras notas. Para a dívida não entrar duas vezes, ela não vira conta aqui. Registre a compra de insumos (a conta nasce dela) ou, se for grão, o contrato. O que não é do estoque, lance em Contas a pagar."
            }
            (CompanyRole::Recipient, FutureDelivery::Trip) => {
                "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para a dívida não entrar duas vezes, ela não vira conta. Se a compra ainda não está no sistema, registre a compra."
            }
            (CompanyRole::Issuer, FutureDelivery::Invoice) => {
                "Esta é uma nota de venda para entrega futura: a mercadoria sai depois, em outras notas. Para o valor não entrar duas vezes, ela não vira conta aqui. Registre a venda (a conta nasce dela) ou, se for grão, o contrato."
            }
            (CompanyRole::Issuer, FutureDelivery::Trip) => {
                "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para o valor não entrar duas vezes, ela não vira conta. Se a venda ainda não está no sistema, registre a venda."
            }
        },
    ))
}

/// Something of the note's partner already registered with the note's amount, near its date: the
/// new title may be a second bill of the same deal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    pub kind: OperationKind,
    /// Which one it is, for the server alone: what the person sees is `id`.
    pub operation_id: Uuid,
    /// `None`, as the label, without the permission to read its kind.
    pub id: Option<Uuid>,
    pub label: Option<String>,
    pub date: NaiveDate,
    pub amount: i64,
}

pub fn read_permission(kind: OperationKind) -> &'static str {
    match kind {
        OperationKind::Purchase => "purchase:read",
        OperationKind::Sale => "sale:read",
        OperationKind::InputPurchase => "input_purchase:read",
        OperationKind::Freight => "freight:read",
        OperationKind::Title => "title:read",
    }
}

/// Looks for the note's total and for the sum of its installments, which may be net of the
/// withholdings.
async fn registered(
    deps: &FromNoteDeps,
    actor: &Actor,
    note: &NoteForTitle,
    draft: &NoteTitleDraft,
) -> Result<Vec<Registered>, UseCaseError> {
    let Some(partner_id) = draft.partner_id else {
        return Ok(Vec::new());
    };
    let totals = [draft.note_total, draft.total];
    registered_near(deps.titles.as_ref(), actor, note, partner_id, totals).await
}

/// What the partner already has for exactly one of `totals`, near the note's date.
pub async fn registered_near(
    titles: &dyn FiscalNoteTitleRepository,
    actor: &Actor,
    note: &NoteForTitle,
    partner_id: Uuid,
    totals: [i64; 2],
) -> Result<Vec<Registered>, UseCaseError> {
    let mut totals = totals.to_vec();
    totals.dedup();
    let queries: Vec<MatchQuery> = totals
        .into_iter()
        .map(|total| MatchQuery {
            partner_id,
            total,
            role: note.company_role,
            issued_on: note.issued_on,
        })
        .collect();
    let visibility = MatchVisibility {
        titles: true,
        payroll: sees_payroll(actor),
    };
    let found = titles
        .matching(actor.company_id(), &queries, visibility)
        .await?;
    Ok(found
        .into_iter()
        .filter(|found| (found.date - note.issued_on).num_days().abs() <= SAME_BILL_DAYS)
        .filter_map(|found| {
            let amount = queries.get(found.query)?.total;
            let shown = actor.has(read_permission(found.kind));
            Some(Registered {
                kind: found.kind,
                operation_id: found.id,
                id: shown.then_some(found.id),
                label: shown.then_some(found.label),
                date: found.date,
                amount,
            })
        })
        .collect())
}

/// The title already made from the note, as the caller may see it (ADR 0018 Amendment 1 M3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExistingTitle {
    Visible {
        id: Uuid,
        kind: TitleKind,
        description: String,
    },
    /// Without `title:read`, or a payroll title without `payroll:read`.
    Hidden,
}

async fn note(
    deps: &FromNoteDeps,
    actor: &Actor,
    invoice_id: Uuid,
) -> Result<NoteForTitle, UseCaseError> {
    deps.notes
        .note_for_title(actor.company_id(), invoice_id)
        .await?
        .filter(|note| note.active && note.invoice_id == invoice_id)
        .ok_or(UseCaseError::NotFound("fiscal_note"))
}

/// A note linked to a payroll bill doesn't exist for who can't see the payroll, as on its own page.
/// Never under the note's lock, which can't wait for a second connection (CR-L2).
pub async fn hide_payroll_note(
    repositories: &Repositories,
    actor: &Actor,
    note: &NoteForTitle,
) -> Result<(), UseCaseError> {
    match note.operation {
        Some((NoteOperationKind::Title, title_id)) => {
            hide_note_of_payroll(repositories, actor, title_id).await
        }
        _ => Ok(()),
    }
}

/// `hide_payroll_note`, for a note whose bill is `title_id`, linked to it or made from it.
pub async fn hide_note_of_payroll(
    repositories: &Repositories,
    actor: &Actor,
    title_id: Uuid,
) -> Result<(), UseCaseError> {
    if sees_payroll(actor) {
        return Ok(());
    }
    match repositories
        .titles
        .find_any(actor.company_id(), title_id)
        .await?
    {
        Some(title) if is_payroll(repositories, actor, &title).await? => {
            Err(UseCaseError::NotFound("fiscal_note"))
        }
        _ => Ok(()),
    }
}

async fn visible(deps: &FromNoteDeps, actor: &Actor, title: &Title) -> Result<bool, UseCaseError> {
    if !actor.has("title:read") {
        return Ok(false);
    }
    if actor.has(PAYROLL_READ) {
        return Ok(true);
    }
    let payroll = deps
        .repositories
        .categories
        .find(actor.company_id(), title.category_id())
        .await?
        .is_some_and(|category| category.is_payroll());
    Ok(!payroll)
}

async fn partner_name(
    deps: &FromNoteDeps,
    company_id: Uuid,
    partner_id: Option<Uuid>,
) -> Result<Option<String>, UseCaseError> {
    let Some(partner_id) = partner_id else {
        return Ok(None);
    };
    Ok(deps
        .ports
        .partners
        .names(company_id, &[partner_id])
        .await?
        .remove(&partner_id))
}

pub struct TitleDraftRequest {
    pub invoice_id: Uuid,
    pub today: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleDraftResponse {
    pub draft: NoteTitleDraft,
    pub partner_name: Option<String>,
    pub description: String,
    pub past_due: usize,
    pub registered: Vec<Registered>,
    /// The bill of a producer: the title comes out without the Funrural.
    pub from_producer: bool,
    /// The kept file can't be read any more, so nothing says whether the note is an entry.
    pub file_unread: bool,
    pub existing_title: Option<ExistingTitle>,
    pub draft_sha256: String,
}

/// `GET /fiscal-notes/{invoice_id}/title-draft`: a pure read.
pub struct TitleDraftFromFiscalNoteUseCase {
    deps: FromNoteDeps,
}

impl TitleDraftFromFiscalNoteUseCase {
    pub fn new(deps: FromNoteDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: TitleDraftRequest,
    ) -> Result<TitleDraftResponse, UseCaseError> {
        authorize(actor)?;
        let note = note(&self.deps, actor, request.invoice_id).await?;
        hide_payroll_note(&self.deps.repositories, actor, &note).await?;
        let purchase = self
            .deps
            .titles
            .purchase_using(
                actor.company_id(),
                request.invoice_id,
                note.linked_purchase(),
            )
            .await?;
        let note = note.used_by(purchase);
        let draft = NoteTitleDraft::of(&note)?;
        let reading = self
            .deps
            .notes
            .reading(actor.company_id(), request.invoice_id)
            .await?;
        let registered = registered(&self.deps, actor, &note, &draft).await?;
        let from_producer = self.is_from_producer(actor.company_id(), &draft).await?;
        let partner_name = partner_name(&self.deps, actor.company_id(), draft.partner_id).await?;
        let existing_title = match self
            .deps
            .titles
            .by_fiscal_invoice(actor.company_id(), request.invoice_id)
            .await?
        {
            None => None,
            Some(title) if visible(&self.deps, actor, &title).await? => {
                Some(ExistingTitle::Visible {
                    id: title.id(),
                    kind: title.kind(),
                    description: title.description().to_string(),
                })
            }
            Some(_) => Some(ExistingTitle::Hidden),
        };
        if existing_title.is_none() {
            refuse_entry(&note, reading)?;
            refuse_future_delivery(&note, reading)?;
        }
        Ok(TitleDraftResponse {
            description: draft.description(partner_name.as_deref()),
            past_due: draft.past_due(request.today),
            draft_sha256: draft.sha256(),
            partner_name,
            registered,
            from_producer,
            file_unread: reading.is_none(),
            existing_title,
            draft,
        })
    }

    async fn is_from_producer(
        &self,
        company_id: Uuid,
        draft: &NoteTitleDraft,
    ) -> Result<bool, UseCaseError> {
        let payable = draft.kind == TitleKind::Payable;
        let Some(partner_id) = draft.partner_id.filter(|_| payable) else {
            return Ok(false);
        };
        let types = self
            .deps
            .ports
            .partners
            .types(company_id, &[partner_id])
            .await?;
        Ok(types
            .get(&partner_id)
            .is_some_and(|types| types.contains(&PartnerType::Producer)))
    }
}

pub struct CreateTitleFromFiscalNoteRequest {
    pub invoice_id: Uuid,
    pub category_id: Uuid,
    pub description: Option<String>,
    pub draft_sha256: String,
    /// Save it although a live title looks the same (FIN-P4), something is already registered
    /// with the note's amount, or the note's file can't be read.
    pub confirm_duplicate: bool,
}

#[derive(Debug)]
pub struct CreateTitleFromFiscalNoteResponse {
    pub created: bool,
    /// `None` when the existing title is hidden from the caller.
    pub data: Option<TitleView>,
    pub labels: Labels,
}

/// What the create reads before taking the lock (CR-L2).
struct Prepared {
    category: Option<Category>,
    /// The note all of this was read for: under the lock, it must still be the same.
    note: Option<NoteForTitle>,
    reading: Result<Option<NoteReading>, UseCaseError>,
    partner_exists: bool,
    partner_name: Option<String>,
    unconfirmed: Option<UseCaseError>,
}

/// `POST /titles/from-fiscal-note`.
pub struct CreateTitleFromFiscalNoteUseCase {
    deps: FromNoteDeps,
}

impl CreateTitleFromFiscalNoteUseCase {
    pub fn new(deps: FromNoteDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CreateTitleFromFiscalNoteRequest,
    ) -> Result<CreateTitleFromFiscalNoteResponse, UseCaseError> {
        authorize(actor)?;
        let company_id = actor.company_id();
        // The reads the lock does not need come first, so the locked transaction never waits
        // for a second pool connection on them (CR-L2). Nothing is refused here: the refusals
        // keep the order below.
        let prepared = self.prepare(actor, &request).await?;
        // Fiscal's link reads finance under the same lock: neither side reads the other until
        // the first one commits (Amendment 2 L6). Only the note, the purchase that uses it and the
        // live title are read under it.
        let mut lock = self
            .deps
            .titles
            .lock(company_id, request.invoice_id, &[])
            .await?;
        let note = note(&self.deps, actor, request.invoice_id).await?;
        let purchase = lock
            .purchase_using(request.invoice_id, note.linked_purchase())
            .await?;
        let note = note.used_by(purchase);
        if let Some(existing) = lock.live_title().await? {
            drop(lock);
            return self.existing(actor, existing).await;
        }
        let draft = match NoteTitleDraft::of(&note) {
            Ok(draft) => draft,
            Err(refusal) => {
                drop(lock);
                hide_payroll_note(&self.deps.repositories, actor, &note).await?;
                return Err(refusal);
            }
        };
        let reading = prepared.reading?;
        refuse_entry(&note, reading)?;
        refuse_future_delivery(&note, reading)?;
        let Some(partner_id) = draft.partner_id else {
            return Err(rule(
                "partner_missing",
                "Cadastre o parceiro da nota antes de criar a conta.",
            ));
        };
        if draft.sha256() != request.draft_sha256 || prepared.note.as_ref() != Some(&note) {
            // The second check: the note changed between the read above and the lock.
            return Err(conflict(
                "fiscal_note_draft_changed",
                "A nota mudou desde a prévia. Confira as parcelas e confirme de novo.",
            ));
        }
        let category = prepared
            .category
            .ok_or(UseCaseError::NotFound("category"))?;
        draft.kind.check_category(category.kind())?;
        if !prepared.partner_exists {
            return Err(UseCaseError::NotFound("partner"));
        }
        let inputs = draft.inputs();
        let description = request
            .description
            .unwrap_or_else(|| draft.description(prepared.partner_name.as_deref()));
        let mut title = Title::new(TitleDraft {
            company_id,
            kind: draft.kind,
            partner_id: Some(partner_id),
            description: &description,
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: drafts(&inputs),
        })?;
        title.name_fiscal_invoice(request.invoice_id)?;
        if let Some(refusal) = prepared.unconfirmed {
            return Err(refusal);
        }

        let mut after = title_json(&title);
        after["fiscal_invoice_id"] = serde_json::json!(request.invoice_id);
        // ADR 0018 Decision 13 and Note 2 CR-L1: the existing registration action.
        let action = ActionPerformed::new(actor, "finance.title.register", "title", title.id())
            .after(after)
            .personal_fields(["/description"])
            .subject_ids([partner_id]);
        let mut periods = due_months(&title);
        periods.push(PeriodTouch::month(company_id, note.month()));
        match lock.create(&title, &periods, &action).await? {
            TitleFromNote::Created => {}
            TitleFromNote::Existing(existing) => return self.existing(actor, existing).await,
        }

        let labels = load_labels(
            &self.deps.repositories,
            &self.deps.ports,
            company_id,
            label_ids(std::iter::once(&title), &[]),
        )
        .await?;
        Ok(CreateTitleFromFiscalNoteResponse {
            created: true,
            data: Some(TitleView {
                title,
                settlements: Vec::new(),
            }),
            labels,
        })
    }

    /// The category, the note with what its file says and the partner it names now, and what the
    /// person has to confirm, read before the lock.
    async fn prepare(
        &self,
        actor: &Actor,
        request: &CreateTitleFromFiscalNoteRequest,
    ) -> Result<Prepared, UseCaseError> {
        let company_id = actor.company_id();
        let category = self
            .deps
            .repositories
            .categories
            .find(company_id, request.category_id)
            .await?
            .filter(|category| !category.is_payroll() || !hides_pay(actor));
        let mut note = self
            .deps
            .notes
            .note_for_title(company_id, request.invoice_id)
            .await?;
        if let Some(read) = note {
            let purchase = self
                .deps
                .titles
                .purchase_using(company_id, request.invoice_id, read.linked_purchase())
                .await?;
            note = Some(read.used_by(purchase));
        }
        let mut reading = Ok(None);
        let mut unconfirmed = None;
        if let Some(note) = &note
            && let Ok(draft) = NoteTitleDraft::of(note)
        {
            reading = self
                .deps
                .notes
                .reading(company_id, request.invoice_id)
                .await;
            if !request.confirm_duplicate {
                let unread = matches!(reading, Ok(None));
                unconfirmed = self.unconfirmed(actor, note, &draft, unread).await?;
            }
        }
        let (partner_exists, partner_name) = match note.as_ref().and_then(|note| note.partner_id) {
            None => (false, None),
            Some(partner_id) => {
                let exists = self
                    .deps
                    .ports
                    .partners
                    .exists(company_id, partner_id)
                    .await?;
                let name = match (&request.description, exists) {
                    (None, true) => partner_name(&self.deps, company_id, Some(partner_id)).await?,
                    _ => None,
                };
                (exists, name)
            }
        };
        Ok(Prepared {
            category,
            note,
            reading,
            partner_exists,
            partner_name,
            unconfirmed,
        })
    }

    /// The 409 that `confirm_duplicate` answers, or `None` when nothing needs the person's word.
    async fn unconfirmed(
        &self,
        actor: &Actor,
        note: &NoteForTitle,
        draft: &NoteTitleDraft,
        unread: bool,
    ) -> Result<Option<UseCaseError>, UseCaseError> {
        let new = NewTitle {
            kind: draft.kind,
            partner_id: draft.partner_id,
            amount: draft.total,
            first_due_on: draft.installments.first().map(|first| first.due_on),
        };
        if let Some(refusal) = repeated(&self.deps.repositories, actor, &new).await? {
            return Ok(Some(refusal));
        }
        if !registered(&self.deps, actor, note, draft).await?.is_empty() {
            return Ok(Some(conflict(
                "possible_duplicate_title",
                ALREADY_REGISTERED,
            )));
        }
        Ok(unread.then(|| {
            conflict(
                "fiscal_note_unread",
                "O arquivo guardado desta nota não pode mais ser lido. Confira se ela não é uma nota de entrada antes de salvar.",
            )
        }))
    }

    /// The second confirm: 200 with the title already made, never a second one.
    async fn existing(
        &self,
        actor: &Actor,
        title_id: Uuid,
    ) -> Result<CreateTitleFromFiscalNoteResponse, UseCaseError> {
        let company_id = actor.company_id();
        let title = self
            .deps
            .repositories
            .titles
            .find(company_id, title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if !visible(&self.deps, actor, &title).await? {
            return Ok(CreateTitleFromFiscalNoteResponse {
                created: false,
                data: None,
                labels: Labels::default(),
            });
        }
        let settlements = self
            .deps
            .repositories
            .settlements
            .of_title(company_id, title_id)
            .await?;
        let labels = load_labels(
            &self.deps.repositories,
            &self.deps.ports,
            company_id,
            label_ids(std::iter::once(&title), &settlements),
        )
        .await?;
        Ok(CreateTitleFromFiscalNoteResponse {
            created: false,
            data: Some(TitleView { title, settlements }),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use shared_kernel::DomainError;
    use shared_kernel::nfe::Duplicata;
    use shared_kernel::value_objects::MONEY_CAP_CENTS;

    use super::*;
    use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
    use crate::application::ports::partner_directory::{
        PartnerDirectory, PartnerPaymentAccount, PartnerSummary,
    };
    use crate::application::queries::fiscal_note::OperationMatch;
    use crate::application::repositories::fakes::fiscal_note_title_repository::{
        FakeFiscalNoteTitles, FakeRegistered,
    };
    use crate::application::usecases::fixtures::{Kit, WITHOUT_PAY, date, personal_values, sacks};
    use crate::enterprise::entities::category::Category;
    use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft, PurchaseNote};
    use crate::enterprise::value_objects::category_kind::CategoryKind;

    const CREATOR: [&str; 2] = ["title:create", "invoice:read"];

    struct Case {
        kit: Kit,
        notes: Arc<FakeFiscalNoteReader>,
        deps: FromNoteDeps,
        held: Arc<AtomicBool>,
        registered: Arc<Mutex<Vec<FakeRegistered>>>,
    }

    /// The note reader, changing the note once its file was read, as another request would before
    /// the lock, and counting the files read while the lock is held.
    struct WatchedNotes {
        inner: Arc<FakeFiscalNoteReader>,
        change: fn(&mut NoteForTitle),
        held: Arc<AtomicBool>,
        reads_while_held: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl FiscalNoteReader for WatchedNotes {
        async fn note_for_title(
            &self,
            company_id: Uuid,
            invoice_id: Uuid,
        ) -> Result<Option<NoteForTitle>, UseCaseError> {
            self.inner.note_for_title(company_id, invoice_id).await
        }

        async fn reading(
            &self,
            company_id: Uuid,
            invoice_id: Uuid,
        ) -> Result<Option<NoteReading>, UseCaseError> {
            if self.held.load(Ordering::SeqCst) {
                self.reads_while_held.fetch_add(1, Ordering::SeqCst);
            }
            let reading = self.inner.reading(company_id, invoice_id).await;
            self.inner.change(company_id, invoice_id, self.change);
            reading
        }
    }

    /// The partner directory, counting the calls made while the note's lock is held (CR-L2).
    struct WatchedPartners {
        inner: Arc<dyn PartnerDirectory>,
        held: Arc<AtomicBool>,
        calls_while_held: AtomicUsize,
    }

    impl WatchedPartners {
        fn watch(&self) {
            if self.held.load(Ordering::SeqCst) {
                self.calls_while_held.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    #[async_trait::async_trait]
    impl PartnerDirectory for WatchedPartners {
        async fn exists(&self, company_id: Uuid, partner_id: Uuid) -> Result<bool, UseCaseError> {
            self.watch();
            self.inner.exists(company_id, partner_id).await
        }

        async fn names(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<HashMap<Uuid, String>, UseCaseError> {
            self.watch();
            self.inner.names(company_id, ids).await
        }

        async fn types(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<HashMap<Uuid, Vec<PartnerType>>, UseCaseError> {
            self.watch();
            self.inner.types(company_id, ids).await
        }

        async fn employee_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, UseCaseError> {
            self.watch();
            self.inner.employee_ids(company_id).await
        }

        async fn summaries(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<HashMap<Uuid, PartnerSummary>, UseCaseError> {
            self.watch();
            self.inner.summaries(company_id, ids).await
        }

        async fn primary_payment_accounts(
            &self,
            company_id: Uuid,
            ids: &[Uuid],
        ) -> Result<HashMap<Uuid, PartnerPaymentAccount>, UseCaseError> {
            self.watch();
            self.inner.primary_payment_accounts(company_id, ids).await
        }
    }

    fn duplicata(position: u16, due_on: &str, amount: i64) -> Duplicata {
        Duplicata {
            position,
            number: Some(format!("{position:03}")),
            due_on: date(due_on),
            amount,
        }
    }

    impl Case {
        fn new() -> Self {
            let kit = Kit::new();
            let notes = Arc::new(FakeFiscalNoteReader::default());
            let titles = FakeFiscalNoteTitles::new(kit.store.clone());
            let held = titles.held.clone();
            let registered = titles.registered.clone();
            let deps = FromNoteDeps {
                repositories: kit.repositories.clone(),
                ports: kit.ports.clone(),
                notes: notes.clone(),
                titles: Arc::new(titles),
            };
            Self {
                kit,
                notes,
                deps,
                held,
                registered,
            }
        }

        /// The reader that applies `change` to a note right after reading its file.
        fn watch_notes(&mut self, change: fn(&mut NoteForTitle)) -> Arc<WatchedNotes> {
            let notes = Arc::new(WatchedNotes {
                inner: self.notes.clone(),
                change,
                held: self.held.clone(),
                reads_while_held: AtomicUsize::new(0),
            });
            self.deps.notes = notes.clone();
            notes
        }

        /// Something already registered with the supplier of `note`.
        fn register(&self, kind: OperationKind, on: &str, total: i64, payroll: bool) -> Uuid {
            let id = Uuid::now_v7();
            self.registered.lock().unwrap().push(FakeRegistered {
                partner_id: self.kit.supplier,
                total,
                payroll,
                found: OperationMatch {
                    query: 0,
                    kind,
                    id,
                    date: date(on),
                    label: format!("Registro de {on}"),
                },
            });
            id
        }

        /// A received note of the supplier: R$ 3.000,00 in two duplicatas, out of order.
        fn note(&self) -> NoteForTitle {
            let note = NoteForTitle {
                invoice_id: Uuid::now_v7(),
                number: "1234".to_string(),
                issued_on: date("2026-11-01"),
                recorded_month: None,
                total: 300_000,
                company_role: CompanyRole::Recipient,
                cte: false,
                partner_id: Some(self.kit.supplier),
                duplicatas: vec![
                    duplicata(1, "2026-12-30", 150_000),
                    duplicata(2, "2026-11-30", 150_000),
                ],
                operation: None,
                mark: NoteMark::Verified,
                xml_sha256: Some("a".repeat(64)),
                active: true,
            };
            self.notes.insert(self.kit.company_id, note.clone());
            note
        }

        async fn draft(
            &self,
            actor: &Actor,
            invoice_id: Uuid,
        ) -> Result<TitleDraftResponse, UseCaseError> {
            TitleDraftFromFiscalNoteUseCase::new(self.deps.clone())
                .handle(
                    actor,
                    TitleDraftRequest {
                        invoice_id,
                        today: date("2026-12-01"),
                    },
                )
                .await
        }

        async fn create(
            &self,
            actor: &Actor,
            invoice_id: Uuid,
            category_id: Uuid,
            draft_sha256: String,
        ) -> Result<CreateTitleFromFiscalNoteResponse, UseCaseError> {
            CreateTitleFromFiscalNoteUseCase::new(self.deps.clone())
                .handle(
                    actor,
                    CreateTitleFromFiscalNoteRequest {
                        invoice_id,
                        category_id,
                        description: None,
                        draft_sha256,
                        confirm_duplicate: false,
                    },
                )
                .await
        }

        /// `create` with `confirm_duplicate`.
        async fn insist(
            &self,
            invoice_id: Uuid,
            draft_sha256: String,
        ) -> Result<CreateTitleFromFiscalNoteResponse, UseCaseError> {
            CreateTitleFromFiscalNoteUseCase::new(self.deps.clone())
                .handle(
                    &self.kit.owner(),
                    CreateTitleFromFiscalNoteRequest {
                        invoice_id,
                        category_id: self.kit.expense().id(),
                        description: None,
                        draft_sha256,
                        confirm_duplicate: true,
                    },
                )
                .await
        }

        async fn confirm(
            &self,
            actor: &Actor,
            invoice_id: Uuid,
        ) -> CreateTitleFromFiscalNoteResponse {
            let hash = self
                .draft(&self.kit.owner(), invoice_id)
                .await
                .unwrap()
                .draft_sha256;
            self.create(actor, invoice_id, self.kit.expense().id(), hash)
                .await
                .unwrap()
        }
    }

    fn rule_code(error: UseCaseError) -> &'static str {
        match error {
            UseCaseError::Domain(DomainError::Rule { code, .. }) => code,
            UseCaseError::Conflict { code, .. } => code,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[tokio::test]
    async fn the_draft_of_a_received_note_is_a_payable_of_its_duplicatas_by_due_date() {
        let case = Case::new();
        let note = case.note();

        let response = case
            .draft(&case.kit.member(&CREATOR), note.invoice_id)
            .await
            .unwrap();

        let draft = &response.draft;
        assert_eq!(draft.kind, TitleKind::Payable);
        assert_eq!(draft.partner_id, Some(case.kit.supplier));
        assert_eq!(response.partner_name.as_deref(), Some("Posto Estrada"));
        assert_eq!(
            draft.installments,
            [
                DraftInstallment {
                    number: 1,
                    due_on: date("2026-11-30"),
                    amount: 150_000
                },
                DraftInstallment {
                    number: 2,
                    due_on: date("2026-12-30"),
                    amount: 150_000
                },
            ]
        );
        assert_eq!((draft.total, draft.note_total), (300_000, 300_000));
        assert!(!draft.total_differs());
        assert_eq!(response.past_due, 1);
        assert_eq!(response.description, "NF-e 1234 – Posto Estrada");
        assert_eq!(response.existing_title, None);
        assert_eq!(response.draft_sha256, draft.sha256());
        assert_eq!(response.draft_sha256.len(), 64);
        assert!(case.kit.store.live_titles().is_empty());
        assert!(case.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_note_the_company_issued_elsewhere_drafts_a_receivable() {
        let case = Case::new();
        let mut note = case.note();
        note.company_role = CompanyRole::Issuer;
        note.partner_id = Some(case.kit.buyer);
        case.notes.insert(case.kit.company_id, note.clone());

        let response = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap();
        assert_eq!(response.draft.kind, TitleKind::Receivable);

        let created = CreateTitleFromFiscalNoteUseCase::new(case.deps.clone())
            .handle(
                &case.kit.owner(),
                CreateTitleFromFiscalNoteRequest {
                    invoice_id: note.invoice_id,
                    category_id: case.kit.income().id(),
                    description: Some("Venda de soja".to_string()),
                    draft_sha256: response.draft_sha256,
                    confirm_duplicate: false,
                },
            )
            .await
            .unwrap();
        let title = created.data.unwrap().title;
        assert_eq!(title.kind(), TitleKind::Receivable);
        assert_eq!(title.partner_id(), Some(case.kit.buyer));
        assert_eq!(title.description(), "Venda de soja");
    }

    #[tokio::test]
    async fn the_draft_warns_when_the_installments_differ_from_the_note_total() {
        let case = Case::new();
        let mut note = case.note();
        note.total = 310_000;
        case.notes.insert(case.kit.company_id, note.clone());

        let response = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap();
        assert!(response.draft.total_differs());
        assert_eq!(response.draft.total, 300_000);
    }

    #[tokio::test]
    async fn the_confirm_creates_one_manual_title_naming_the_note() {
        let case = Case::new();
        let note = case.note();

        let response = case
            .confirm(&case.kit.member(&CREATOR), note.invoice_id)
            .await;

        assert!(response.created);
        let title = response.data.unwrap().title;
        assert_eq!(title.origin(), TitleOrigin::Manual);
        assert_eq!(title.fiscal_invoice_id(), Some(note.invoice_id));
        assert_eq!(title.kind(), TitleKind::Payable);
        assert_eq!(title.amount(), 300_000);
        assert_eq!(title.description(), "NF-e 1234 – Posto Estrada");
        assert_eq!(title.installments()[0].due_on(), date("2026-11-30"));
        assert_eq!(case.kit.store.live_titles(), std::slice::from_ref(&title));
        assert_eq!(case.kit.store.action_names(), ["finance.title.register"]);
        let action = &case.kit.store.actions()[0];
        assert_eq!(action.personal_fields, ["/description"]);
        assert_eq!(personal_values(action), ["NF-e 1234 – Posto Estrada"]);
        assert_eq!(action.subject_ids, [case.kit.supplier]);
        assert_eq!(
            action.after.as_ref().unwrap()["fiscal_invoice_id"],
            serde_json::json!(note.invoice_id)
        );
    }

    #[tokio::test]
    async fn neither_the_note_s_month_nor_an_installment_s_is_a_closed_one() {
        let case = Case::new();
        let owner = case.kit.owner();
        let mut note = case.note();
        note.issued_on = date("2026-10-20");
        case.notes.insert(case.kit.company_id, note.clone());
        let hash = case
            .draft(&owner, note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;

        for closed in ["2026-10-01", "2026-12-01"] {
            case.kit.store.seed(|state| state.month_closes.clear());
            case.kit
                .store
                .close_month(case.kit.company_id, date(closed));
            let refused = case
                .create(
                    &owner,
                    note.invoice_id,
                    case.kit.expense().id(),
                    hash.clone(),
                )
                .await;
            assert!(matches!(
                refused,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
        }
        assert!(case.kit.store.live_titles().is_empty());

        case.kit.store.seed(|state| state.month_closes.clear());
        case.kit
            .store
            .close_month(case.kit.company_id, date("2026-10-01"));
        note.recorded_month = Some(date("2026-11-01"));
        case.notes.insert(case.kit.company_id, note.clone());
        assert!(case.confirm(&owner, note.invoice_id).await.created);
    }

    #[tokio::test]
    async fn another_note_of_the_same_bill_warns_until_confirmed() {
        let case = Case::new();
        let (first, second) = (case.note(), case.note());
        let owner = case.kit.owner();
        case.confirm(&owner, first.invoice_id).await;
        let hash = case
            .draft(&owner, second.invoice_id)
            .await
            .unwrap()
            .draft_sha256;

        let refused = case
            .create(
                &owner,
                second.invoice_id,
                case.kit.expense().id(),
                hash.clone(),
            )
            .await
            .unwrap_err();

        let UseCaseError::Detailed(refusal) = refused else {
            panic!("unexpected {refused:?}");
        };
        assert_eq!(refusal.code, "possible_duplicate_title");
        assert_eq!(refusal.duplicates.len(), 1);
        assert_eq!(refusal.duplicates[0].amount, 300_000);
        assert_eq!(refusal.duplicates[0].due_on, date("2026-11-30"));
        assert_eq!(case.kit.store.live_titles().len(), 1);

        let saved = CreateTitleFromFiscalNoteUseCase::new(case.deps.clone())
            .handle(
                &owner,
                CreateTitleFromFiscalNoteRequest {
                    invoice_id: second.invoice_id,
                    category_id: case.kit.expense().id(),
                    description: None,
                    draft_sha256: hash,
                    confirm_duplicate: true,
                },
            )
            .await
            .unwrap();
        assert!(saved.created);
        assert_eq!(case.kit.store.live_titles().len(), 2);
    }

    #[tokio::test]
    async fn a_second_confirm_answers_the_existing_title_and_creates_none() {
        let case = Case::new();
        let note = case.note();
        let first = case.confirm(&case.kit.owner(), note.invoice_id).await;
        let first = first.data.unwrap().title;

        let second = case
            .confirm(
                &case
                    .kit
                    .member(&["title:create", "invoice:read", "title:read"]),
                note.invoice_id,
            )
            .await;

        assert!(!second.created);
        assert_eq!(second.data.unwrap().title.id(), first.id());
        assert_eq!(case.kit.store.live_titles().len(), 1);
        assert_eq!(case.kit.store.actions().len(), 1);

        let draft = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap();
        assert_eq!(
            draft.existing_title,
            Some(ExistingTitle::Visible {
                id: first.id(),
                kind: TitleKind::Payable,
                description: "NF-e 1234 – Posto Estrada".to_string(),
            })
        );
    }

    #[tokio::test]
    async fn the_existing_title_is_hidden_without_title_read_or_payroll_read() {
        let case = Case::new();
        let note = case.note();
        let mut payroll =
            Category::new(case.kit.company_id, "Folha", CategoryKind::Expense).unwrap();
        payroll.mark_payroll(true).unwrap();
        case.kit
            .store
            .seed(|state| state.categories.push(payroll.clone()));
        let hash = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;
        case.create(&case.kit.owner(), note.invoice_id, payroll.id(), hash)
            .await
            .unwrap();

        for actor in [
            case.kit.member(&CREATOR),
            case.kit
                .member(&["title:create", "invoice:read", "title:read"]),
        ] {
            let draft = case.draft(&actor, note.invoice_id).await.unwrap();
            assert_eq!(draft.existing_title, Some(ExistingTitle::Hidden));
            let again = case
                .create(&actor, note.invoice_id, payroll.id(), draft.draft_sha256)
                .await
                .unwrap();
            assert!(!again.created);
            assert!(again.data.is_none());
        }
        let folha = case
            .kit
            .member(&["title:create", "invoice:read", "title:read", PAYROLL_READ]);
        assert!(matches!(
            case.draft(&folha, note.invoice_id)
                .await
                .unwrap()
                .existing_title,
            Some(ExistingTitle::Visible { .. })
        ));
        assert_eq!(case.kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_payroll_category_is_unknown_to_who_may_not_see_the_pay() {
        let case = Case::new();
        let note = case.note();
        let mut payroll =
            Category::new(case.kit.company_id, "Folha", CategoryKind::Expense).unwrap();
        payroll.mark_payroll(true).unwrap();
        case.kit
            .store
            .seed(|state| state.categories.push(payroll.clone()));
        let carla = case
            .kit
            .member(&["title:create", "invoice:read", "title:read", WITHOUT_PAY]);
        let hash = case
            .draft(&carla, note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;

        assert!(matches!(
            case.create(&carla, note.invoice_id, payroll.id(), hash)
                .await,
            Err(UseCaseError::NotFound("category"))
        ));
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn the_note_of_a_payroll_bill_is_not_found_by_who_cant_see_the_payroll() {
        let case = Case::new();
        let note = case.note();
        let bill = case
            .kit
            .manual_title(TitleKind::Payable, "2026-12-20", 10_000);
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.operation = Some((NoteOperationKind::Title, bill.id()));
            });
        let answers = async |actor: &Actor| {
            let category = case.kit.expense().id();
            [
                case.draft(actor, note.invoice_id).await.unwrap_err(),
                case.create(actor, note.invoice_id, category, String::new())
                    .await
                    .unwrap_err(),
            ]
        };
        let plain = case.kit.member(&CREATOR);
        for refused in answers(&plain).await {
            assert_eq!(rule_code(refused), "invoice_linked_to_title");
        }

        case.kit.store.seed(|state| {
            for category in &mut state.categories {
                if category.id() == bill.category_id() {
                    category.mark_payroll(true).unwrap();
                }
            }
        });

        for refused in answers(&plain).await {
            assert!(matches!(refused, UseCaseError::NotFound("fiscal_note")));
        }
        let payroll = case
            .kit
            .member(&["title:create", "invoice:read", PAYROLL_READ]);
        for actor in [case.kit.owner(), payroll] {
            for refused in answers(&actor).await {
                assert_eq!(rule_code(refused), "invoice_linked_to_title");
            }
        }
    }

    #[tokio::test]
    async fn a_changed_draft_is_refused() {
        let case = Case::new();
        let note = case.note();
        let hash = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.duplicatas[0].amount = 160_000;
            });

        let error = case
            .create(
                &case.kit.owner(),
                note.invoice_id,
                case.kit.expense().id(),
                hash,
            )
            .await
            .unwrap_err();
        assert_eq!(rule_code(error), "fiscal_note_draft_changed");
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_note_without_partner_is_previewed_but_not_created() {
        let case = Case::new();
        let mut note = case.note();
        note.partner_id = None;
        case.notes.insert(case.kit.company_id, note.clone());

        let draft = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap();
        assert_eq!(draft.draft.partner_id, None);
        assert_eq!(draft.description, "NF-e 1234");

        let error = case
            .create(
                &case.kit.owner(),
                note.invoice_id,
                case.kit.expense().id(),
                draft.draft_sha256,
            )
            .await
            .unwrap_err();
        assert_eq!(rule_code(error), "partner_missing");
    }

    #[tokio::test]
    async fn a_note_without_duplicatas_or_with_an_operation_makes_no_title() {
        let case = Case::new();
        type NoteChange = fn(&mut NoteForTitle);
        let cases: [(NoteChange, &str); 3] = [
            (
                |note| note.duplicatas.clear(),
                "fiscal_note_without_duplicatas",
            ),
            (
                |note| note.operation = Some((NoteOperationKind::Purchase, Uuid::now_v7())),
                "invoice_operation_has_title",
            ),
            (
                |note| note.operation = Some((NoteOperationKind::Title, Uuid::now_v7())),
                "invoice_linked_to_title",
            ),
        ];
        for (change, code) in cases {
            let mut note = case.note();
            change(&mut note);
            case.notes.insert(case.kit.company_id, note.clone());

            let error = case
                .draft(&case.kit.owner(), note.invoice_id)
                .await
                .unwrap_err();
            assert_eq!(rule_code(error), code);
            let error = case
                .create(
                    &case.kit.owner(),
                    note.invoice_id,
                    case.kit.expense().id(),
                    String::new(),
                )
                .await
                .unwrap_err();
            assert_eq!(rule_code(error), code);
        }
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_purchase_opened_from_the_note_refuses_the_bill_before_its_link_until_canceled() {
        let case = Case::new();
        let note = case.note();
        let mut purchase = Purchase::new(PurchaseDraft {
            company_id: case.kit.company_id,
            producer_id: case.kit.producer,
            product_id: case.kit.soybean.id,
            quantity: sacks(10),
            purchased_on: date("2026-11-01"),
            purchased_at: None,
            harvest_id: Some(case.kit.harvest.id),
        })
        .unwrap()
        .with_fiscal_note(Some(PurchaseNote {
            invoice_id: note.invoice_id,
            number: note.number.clone(),
        }));
        let store = |purchase: &Purchase| {
            let stored = vec![purchase.clone()];
            case.kit.store.seed(|state| state.purchases = stored);
        };
        let owner = case.kit.owner();
        let hash = NoteTitleDraft::of(&note).unwrap().sha256();

        store(&purchase);
        let error = case.draft(&owner, note.invoice_id).await.unwrap_err();
        assert_eq!(rule_code(error), "invoice_operation_has_title");
        let error = case.insist(note.invoice_id, hash).await.unwrap_err();
        assert_eq!(rule_code(error), "invoice_operation_has_title");

        purchase.undo(false, None);
        store(&purchase);
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.operation = Some((NoteOperationKind::Purchase, purchase.id()));
            });
        assert!(case.confirm(&owner, note.invoice_id).await.created);
    }

    #[tokio::test]
    async fn a_removed_unknown_or_foreign_note_is_not_found() {
        let case = Case::new();
        let mut removed = case.note();
        removed.active = false;
        case.notes.insert(case.kit.company_id, removed.clone());
        let other = Case::new();
        let foreign = other.note();

        for invoice_id in [removed.invoice_id, Uuid::now_v7(), foreign.invoice_id] {
            assert!(matches!(
                case.draft(&case.kit.owner(), invoice_id).await,
                Err(UseCaseError::NotFound("fiscal_note"))
            ));
            assert!(matches!(
                case.create(
                    &case.kit.owner(),
                    invoice_id,
                    case.kit.expense().id(),
                    String::new()
                )
                .await,
                Err(UseCaseError::NotFound("fiscal_note"))
            ));
        }
        assert!(other.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn needs_the_owner_or_title_create_and_invoice_read() {
        let case = Case::new();
        let note = case.note();

        for (granted, missing) in [
            (&["title:create"][..], "invoice:read"),
            (&["invoice:read"][..], "title:create"),
            (&["title:read", "invoice:create"][..], "title:create"),
        ] {
            let actor = case.kit.member(granted);
            assert!(matches!(
                case.draft(&actor, note.invoice_id).await,
                Err(UseCaseError::Forbidden(permission)) if permission == missing
            ));
            assert!(matches!(
                case.create(&actor, note.invoice_id, case.kit.expense().id(), String::new()).await,
                Err(UseCaseError::Forbidden(permission)) if permission == missing
            ));
        }
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn the_category_kind_and_the_partner_are_checked_as_for_any_title() {
        let case = Case::new();
        let note = case.note();
        let hash = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;

        let error = case
            .create(
                &case.kit.owner(),
                note.invoice_id,
                case.kit.income().id(),
                hash.clone(),
            )
            .await
            .unwrap_err();
        assert_eq!(rule_code(error), "category_kind_mismatch");
        assert!(matches!(
            case.create(
                &case.kit.owner(),
                note.invoice_id,
                Kit::new().expense().id(),
                hash.clone()
            )
            .await,
            Err(UseCaseError::NotFound("category"))
        ));

        let stranger = Uuid::now_v7();
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.partner_id = Some(stranger);
            });
        let hash = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap()
            .draft_sha256;
        assert!(matches!(
            case.create(
                &case.kit.owner(),
                note.invoice_id,
                case.kit.expense().id(),
                hash
            )
            .await,
            Err(UseCaseError::NotFound("partner"))
        ));
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[test]
    fn the_hash_follows_what_the_title_is_made_of() {
        let case = Case::new();
        let note = case.note();
        let draft = NoteTitleDraft::of(&note).unwrap();
        let mut reordered = note.clone();
        reordered.duplicatas.reverse();
        assert_eq!(
            NoteTitleDraft::of(&reordered).unwrap().sha256(),
            draft.sha256()
        );

        let changes: [fn(&mut NoteForTitle); 5] = [
            |note| note.duplicatas[0].due_on = date("2026-12-31"),
            |note| note.total += 1,
            |note| note.partner_id = None,
            |note| note.company_role = CompanyRole::Issuer,
            |note| note.mark = NoteMark::SignatureNotVerified,
        ];
        for change in changes {
            let mut changed = note.clone();
            change(&mut changed);
            assert_ne!(
                NoteTitleDraft::of(&changed).unwrap().sha256(),
                draft.sha256()
            );
        }
    }

    fn invalid_message(error: UseCaseError) -> (&'static str, String) {
        match error {
            UseCaseError::Domain(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn duplicatas_summing_past_i64_are_refused_by_the_draft_and_the_confirm() {
        let case = Case::new();
        let note = case.note();
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.duplicatas = vec![
                    duplicata(1, "2026-11-30", i64::MAX),
                    duplicata(2, "2026-12-30", 1),
                ];
            });
        let refused = (
            "installments",
            "A soma das duplicatas da nota passa do valor máximo aceito.".to_string(),
        );

        let error = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap_err();
        assert_eq!(invalid_message(error), refused);
        let error = case
            .create(
                &case.kit.owner(),
                note.invoice_id,
                case.kit.expense().id(),
                "x".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(invalid_message(error), refused);
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn a_duplicata_above_the_money_cap_is_refused_by_the_draft_too() {
        let case = Case::new();
        let note = case.note();
        case.notes
            .change(case.kit.company_id, note.invoice_id, |note| {
                note.duplicatas[0].amount = MONEY_CAP_CENTS + 1;
            });

        let error = case
            .draft(&case.kit.owner(), note.invoice_id)
            .await
            .unwrap_err();
        assert_eq!(
            invalid_message(error),
            (
                "installments",
                "Informe um valor de até R$ 100.000.000.000,00.".to_string()
            )
        );
    }

    #[tokio::test]
    async fn an_entry_note_makes_no_title_whoever_issued_it() {
        let case = Case::new();
        for (role, message) in [
            (
                CompanyRole::Issuer,
                "Esta é uma nota de entrada da própria empresa e não vira conta. Se for compra de grão, registre a compra.",
            ),
            (
                CompanyRole::Recipient,
                "Esta é uma nota de entrada de outra empresa e não vira conta. Se ela comprou de você, registre a venda.",
            ),
        ] {
            let mut note = case.note();
            note.company_role = role;
            case.notes.insert(case.kit.company_id, note.clone());
            case.notes
                .set_direction(note.invoice_id, Some(NoteDirection::Inbound));
            let hash = NoteTitleDraft::of(&note).unwrap().sha256();

            for error in [
                case.draft(&case.kit.owner(), note.invoice_id)
                    .await
                    .unwrap_err(),
                case.insist(note.invoice_id, hash).await.unwrap_err(),
            ] {
                let UseCaseError::Domain(DomainError::Rule {
                    code,
                    message: said,
                }) = error
                else {
                    panic!("unexpected {error:?}");
                };
                assert_eq!((code, said.as_str()), ("fiscal_note_is_entry", message));
            }
        }
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn neither_note_of_a_future_delivery_makes_a_title_and_it_says_what_does() {
        let case = Case::new();
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            case.kit.company_id,
            CREATOR.map(str::to_string).into(),
        );
        for (role, kind, message) in [
            (
                CompanyRole::Recipient,
                FutureDelivery::Invoice,
                "Esta é uma nota de venda para entrega futura: a mercadoria vem depois, em outras notas. Para a dívida não entrar duas vezes, ela não vira conta aqui. Registre a compra de insumos (a conta nasce dela) ou, se for grão, o contrato. O que não é do estoque, lance em Contas a pagar.",
            ),
            (
                CompanyRole::Recipient,
                FutureDelivery::Trip,
                "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para a dívida não entrar duas vezes, ela não vira conta. Se a compra ainda não está no sistema, registre a compra.",
            ),
            (
                CompanyRole::Issuer,
                FutureDelivery::Invoice,
                "Esta é uma nota de venda para entrega futura: a mercadoria sai depois, em outras notas. Para o valor não entrar duas vezes, ela não vira conta aqui. Registre a venda (a conta nasce dela) ou, se for grão, o contrato.",
            ),
            (
                CompanyRole::Issuer,
                FutureDelivery::Trip,
                "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para o valor não entrar duas vezes, ela não vira conta. Se a venda ainda não está no sistema, registre a venda.",
            ),
        ] {
            let mut note = case.note();
            note.company_role = role;
            case.notes.insert(case.kit.company_id, note.clone());
            case.notes.set_future_delivery(note.invoice_id, kind);
            let hash = NoteTitleDraft::of(&note).unwrap().sha256();
            let expense = case.kit.expense().id();

            for error in [
                case.draft(&case.kit.owner(), note.invoice_id)
                    .await
                    .unwrap_err(),
                case.insist(note.invoice_id, hash.clone())
                    .await
                    .unwrap_err(),
                case.create(&key, note.invoice_id, expense, hash)
                    .await
                    .unwrap_err(),
            ] {
                let UseCaseError::Domain(DomainError::Rule {
                    code,
                    message: said,
                }) = error
                else {
                    panic!("unexpected {error:?}");
                };
                assert_eq!(
                    (code, said.as_str()),
                    ("fiscal_note_future_delivery", message)
                );
            }
        }
        assert!(case.kit.store.live_titles().is_empty());
    }

    #[tokio::test]
    async fn an_entry_or_future_delivery_note_that_already_has_a_title_shows_it() {
        let case = Case::new();
        let note = case.note();
        let owner = case.kit.owner();
        let made = case.confirm(&owner, note.invoice_id).await.data.unwrap();
        let shows_it = async || {
            let draft = case.draft(&owner, note.invoice_id).await.unwrap();
            matches!(
                draft.existing_title,
                Some(ExistingTitle::Visible { id, .. }) if id == made.title.id()
            )
        };

        case.notes
            .set_direction(note.invoice_id, Some(NoteDirection::Inbound));
        assert!(shows_it().await);
        case.notes
            .set_future_delivery(note.invoice_id, FutureDelivery::Invoice);
        assert!(shows_it().await);
        assert_eq!(case.kit.store.live_titles().len(), 1);
    }

    #[tokio::test]
    async fn a_note_whose_file_can_t_be_read_warns_until_confirmed() {
        let case = Case::new();
        let note = case.note();
        let owner = case.kit.owner();
        let read = case.draft(&owner, note.invoice_id).await.unwrap();
        assert!(!read.file_unread);
        case.notes.set_direction(note.invoice_id, None);

        let draft = case.draft(&owner, note.invoice_id).await.unwrap();
        assert!(draft.file_unread);
        let error = case
            .create(
                &owner,
                note.invoice_id,
                case.kit.expense().id(),
                draft.draft_sha256.clone(),
            )
            .await
            .unwrap_err();
        assert_eq!(rule_code(error), "fiscal_note_unread");
        assert!(case.kit.store.live_titles().is_empty());

        let saved = case.insist(note.invoice_id, draft.draft_sha256).await;
        assert!(saved.unwrap().created);
    }

    #[tokio::test]
    async fn a_note_changed_or_removed_after_its_file_was_read_is_refused_under_the_lock() {
        type NoteChange = fn(&mut NoteForTitle);
        let another_file: NoteChange = |note| note.xml_sha256 = Some("b".repeat(64));
        let removed: NoteChange = |note| note.active = false;
        for (change, refusal) in [
            (another_file, "fiscal_note_draft_changed"),
            (removed, "fiscal_note"),
        ] {
            let mut case = Case::new();
            let note = case.note();
            let hash = NoteTitleDraft::of(&note).unwrap().sha256();
            case.watch_notes(change);

            let refused = match case.insist(note.invoice_id, hash).await.unwrap_err() {
                UseCaseError::NotFound(missing) => missing,
                error => rule_code(error),
            };
            assert_eq!(refused, refusal);
            assert!(case.kit.store.live_titles().is_empty());
        }
    }

    #[tokio::test]
    async fn the_confirm_reads_the_kept_file_before_taking_the_lock() {
        let mut case = Case::new();
        let notes = case.watch_notes(|_| {});
        let note = case.note();

        let response = case.confirm(&case.kit.owner(), note.invoice_id).await;
        assert!(response.created);
        assert_eq!(notes.reads_while_held.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn what_is_registered_near_the_note_with_its_amount_warns_until_confirmed() {
        let case = Case::new();
        let mut note = case.note();
        note.total = 310_000;
        case.notes.insert(case.kit.company_id, note.clone());
        let owner = case.kit.owner();
        let gross = case.register(OperationKind::Purchase, "2026-12-01", 310_000, false);
        let net = case.register(OperationKind::Freight, "2026-10-02", 300_000, false);
        case.register(OperationKind::Purchase, "2026-12-02", 310_000, false);
        case.register(OperationKind::Purchase, "2026-11-01", 305_000, false);

        let draft = case.draft(&owner, note.invoice_id).await.unwrap();
        let found: Vec<_> = draft
            .registered
            .iter()
            .map(|found| (found.kind, found.id, found.amount))
            .collect();
        assert_eq!(
            found,
            [
                (OperationKind::Purchase, Some(gross), 310_000),
                (OperationKind::Freight, Some(net), 300_000),
            ]
        );

        let error = case
            .create(
                &owner,
                note.invoice_id,
                case.kit.expense().id(),
                draft.draft_sha256.clone(),
            )
            .await
            .unwrap_err();
        assert_eq!(rule_code(error), "possible_duplicate_title");
        assert!(case.kit.store.live_titles().is_empty());

        let saved = case.insist(note.invoice_id, draft.draft_sha256).await;
        assert!(saved.unwrap().created);
    }

    #[tokio::test]
    async fn a_registered_title_shows_only_what_the_caller_may_read() {
        let case = Case::new();
        let note = case.note();
        let title = case.register(OperationKind::Title, "2026-11-03", 300_000, false);
        let salary = case.register(OperationKind::Title, "2026-11-04", 300_000, true);
        let title = (Some(title), Some("Registro de 2026-11-03".to_string()));
        let salary = (Some(salary), Some("Registro de 2026-11-04".to_string()));

        for (actor, expected) in [
            (case.kit.member(&CREATOR), vec![(None, None)]),
            (
                case.kit
                    .member(&["title:create", "invoice:read", "title:read"]),
                vec![title.clone()],
            ),
            (case.kit.owner(), vec![title, salary]),
        ] {
            let draft = case.draft(&actor, note.invoice_id).await.unwrap();
            let seen: Vec<_> = draft
                .registered
                .into_iter()
                .map(|found| (found.id, found.label))
                .collect();
            assert_eq!(seen, expected);
        }
    }

    #[tokio::test]
    async fn each_kind_registered_is_named_only_to_who_may_read_it() {
        let kinds = [
            (OperationKind::Purchase, "purchase:read"),
            (OperationKind::Sale, "sale:read"),
            (OperationKind::InputPurchase, "input_purchase:read"),
            (OperationKind::Freight, "freight:read"),
            (OperationKind::Title, "title:read"),
        ];
        for (kind, permission) in kinds {
            let case = Case::new();
            let note = case.note();
            let id = case.register(kind, "2026-11-03", 300_000, false);
            let (own, others): (Vec<&str>, Vec<&str>) = kinds
                .iter()
                .map(|(_, read)| *read)
                .partition(|read| *read == permission);

            for (reads, shown) in [(own, Some(id)), (others, None)] {
                let actor = case.kit.member(&[&CREATOR[..], &reads[..]].concat());
                let draft = case.draft(&actor, note.invoice_id).await.unwrap();
                assert_eq!(
                    draft.registered,
                    [Registered {
                        kind,
                        operation_id: id,
                        id: shown,
                        label: shown.map(|_| "Registro de 2026-11-03".to_string()),
                        date: date("2026-11-03"),
                        amount: 300_000,
                    }],
                    "{permission}: {reads:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn only_a_producer_s_bill_to_pay_warns_about_the_funrural() {
        let case = Case::new();
        let (producer, supplier) = (case.kit.producer, case.kit.supplier);
        for (partner_id, types) in [
            (producer, [PartnerType::Customer, PartnerType::Producer]),
            (supplier, [PartnerType::Customer, PartnerType::Supplier]),
        ] {
            case.kit
                .partners
                .set_types(case.kit.company_id, partner_id, &types);
        }
        for (partner_id, role, warned) in [
            (producer, CompanyRole::Recipient, true),
            (producer, CompanyRole::Issuer, false),
            (supplier, CompanyRole::Recipient, false),
        ] {
            let mut note = case.note();
            note.partner_id = Some(partner_id);
            note.company_role = role;
            case.notes.insert(case.kit.company_id, note.clone());

            let draft = case.draft(&case.kit.owner(), note.invoice_id).await;
            assert_eq!(draft.unwrap().from_producer, warned);
        }
    }

    #[tokio::test]
    async fn the_confirm_reads_category_and_partner_before_taking_the_lock() {
        let mut case = Case::new();
        let partners = Arc::new(WatchedPartners {
            inner: case.deps.ports.partners.clone(),
            held: case.held.clone(),
            calls_while_held: AtomicUsize::new(0),
        });
        case.deps.ports.partners = partners.clone();
        let note = case.note();

        let response = case.confirm(&case.kit.owner(), note.invoice_id).await;
        assert!(response.created);
        assert_eq!(
            response.data.unwrap().title.description(),
            "NF-e 1234 – Posto Estrada"
        );
        assert_eq!(partners.calls_while_held.load(Ordering::SeqCst), 0);
        assert!(!case.held.load(Ordering::SeqCst));
    }
}
