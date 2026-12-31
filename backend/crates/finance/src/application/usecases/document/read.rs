//! The documents' reads: one document, the list, a title's and a settlement's documents, the
//! duplicate check, prior versions and the bytes (Decisions 5, 8, 9; API sketch).
use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::NaiveDate;
use shared_kernel::storage::StoredFile;
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{
    DocumentAnswer, Documents, DuplicateAnswer, answers, document_seen, duplicate_report,
    may_attach, seen_view, visibility,
};
use crate::application::repositories::traits::document_repository::{
    DocumentFilter, DocumentView, DuplicateQuery, SettlementBrief,
};
use crate::application::usecases::{invalid, page, parse, refuse_hidden_pay};
use crate::enterprise::entities::document::{DocumentVersion, LinkTarget, file_name, is_sha256};
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};
use crate::enterprise::value_objects::transaction_id::TransactionId;
use shared_kernel::nfe::AccessKey;
use shared_kernel::text::normalize_for_search;

fn require_reader(actor: &Actor) -> Result<(), UseCaseError> {
    if actor.has("title:read") || actor.has("settlement:read") {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("title:read"))
    }
}

async fn views_in_order(
    documents: &Documents,
    company_id: Uuid,
    hidden_partners: &[Uuid],
    ids: &[Uuid],
) -> Result<Vec<DocumentView>, UseCaseError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut found: HashMap<Uuid, DocumentView> = documents
        .repositories
        .documents
        .views(company_id, ids, hidden_partners)
        .await?
        .into_iter()
        .map(|view| (view.document.id(), view))
        .collect();
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

pub struct GetDocumentUseCase {
    documents: Documents,
}

impl GetDocumentUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(&self, actor: &Actor, id: Uuid) -> Result<DocumentAnswer, UseCaseError> {
        require_reader(actor)?;
        let view = seen_view(&self.documents, actor, id).await?;
        answers(&self.documents, actor, vec![view], true)
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("document"))
    }
}

#[derive(Debug, Clone, Default)]
pub struct ListDocumentsRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub doc_type: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub title_id: Option<Uuid>,
    pub settlement_id: Option<Uuid>,
    pub card_bill_payment_id: Option<Uuid>,
    pub q: Option<String>,
    pub duplicate: Option<bool>,
}

pub struct ListDocumentsResponse {
    pub data: Vec<DocumentAnswer>,
    pub meta: PageMeta,
}

pub struct ListDocumentsUseCase {
    documents: Documents,
}

/// `q` normalized as the stored search form (L1): separators to spaces, then the kernel rule.
pub fn search_term(q: Option<&str>) -> Option<String> {
    q.map(|q| normalize_for_search(&q.replace(['.', '_', '-'], " ")))
        .filter(|q| !q.is_empty())
}

impl ListDocumentsUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDocumentsRequest,
    ) -> Result<ListDocumentsResponse, UseCaseError> {
        require_reader(actor)?;
        let page = page(request.page, request.per_page)?;
        if let (Some(from), Some(to)) = (request.from, request.to)
            && from > to
        {
            return Err(invalid("from", "A data inicial é depois da final."));
        }
        let filter = DocumentFilter {
            doc_type: parse::<DocType>(request.doc_type.as_deref())?,
            from: request.from,
            to: request.to,
            title_id: request.title_id,
            settlement_id: request.settlement_id,
            card_bill_payment_id: request.card_bill_payment_id,
            q: search_term(request.q.as_deref()),
            duplicate: request.duplicate,
        };
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        let (ids, total) = self
            .documents
            .repositories
            .documents
            .list(
                actor.company_id(),
                &filter,
                visibility(actor),
                &hidden_partners,
                &page,
            )
            .await?;
        let views =
            views_in_order(&self.documents, actor.company_id(), &hidden_partners, &ids).await?;
        let visibility = visibility(actor);
        let views = views
            .into_iter()
            .filter(|view| document_seen(visibility, view))
            .collect();
        Ok(ListDocumentsResponse {
            data: answers(&self.documents, actor, views, true).await?,
            meta: PageMeta::new(&page, total),
        })
    }
}

/// The barter link of an offset settlement (D-1), derived, never stored.
#[derive(Debug, Clone)]
pub struct OffsetLink {
    pub id: Uuid,
    pub contract_id: Uuid,
    pub contract_number: Option<String>,
    pub sale_id: Uuid,
    pub fiscal_notes: Vec<(Uuid, Option<String>)>,
}

#[derive(Debug, Clone)]
pub struct SettlementDocumentsAnswer {
    pub settlement: SettlementBrief,
    pub offset: Option<OffsetLink>,
    /// `None` for a caller without `settlement:read`, or on a title touched by documents the
    /// caller may not see (Decision 9).
    pub documents: Option<Vec<DocumentAnswer>>,
}

pub struct TitleDocumentsResponse {
    pub own: Vec<DocumentAnswer>,
    pub settlements: Vec<SettlementDocumentsAnswer>,
    pub by_type: BTreeMap<DocType, usize>,
    pub documents_restricted: bool,
    /// Fiscal's notes that count for this account ("Nota fiscal: registrada em Notas
    /// fiscais"): `(invoice_id, access_key)`.
    pub fiscal_notes: Vec<(Uuid, Option<String>)>,
}

pub struct TitleDocumentsUseCase {
    documents: Documents,
}

impl TitleDocumentsUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    async fn offsets(
        &self,
        company_id: Uuid,
        settlements: &[SettlementBrief],
    ) -> Result<HashMap<Uuid, OffsetLink>, UseCaseError> {
        let ids: Vec<Uuid> = settlements
            .iter()
            .filter_map(|settlement| settlement.offset_id)
            .collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let repositories = &self.documents.repositories;
        let barters: Vec<(Uuid, Uuid, Uuid)> = repositories
            .settlements
            .offsets(company_id, &ids)
            .await?
            .iter()
            .filter_map(|offset| Some((offset.id(), offset.contract_id()?, offset.sale_id()?)))
            .collect();
        let contract_ids: Vec<Uuid> = barters.iter().map(|barter| barter.1).collect();
        let numbers: HashMap<Uuid, Option<String>> = repositories
            .contracts
            .find_many(company_id, &contract_ids)
            .await?
            .into_iter()
            .map(|contract| {
                (
                    contract.id(),
                    contract.number().map(|number| number.as_str().to_string()),
                )
            })
            .collect();
        let sale_ids: Vec<Uuid> = barters.iter().map(|barter| barter.2).collect();
        let notes = repositories
            .documents
            .sale_notes(company_id, &sale_ids)
            .await?;
        Ok(barters
            .into_iter()
            .map(|(id, contract_id, sale_id)| {
                (
                    id,
                    OffsetLink {
                        id,
                        contract_id,
                        contract_number: numbers.get(&contract_id).cloned().flatten(),
                        sale_id,
                        fiscal_notes: notes.get(&sale_id).cloned().unwrap_or_default(),
                    },
                )
            })
            .collect())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        title_id: Uuid,
    ) -> Result<TitleDocumentsResponse, UseCaseError> {
        actor.require("title:read")?;
        refuse_hidden_pay(&self.documents.repositories, actor, title_id, "title").await?;
        let company_id = actor.company_id();
        let visibility = visibility(actor);
        self.documents
            .repositories
            .titles
            .find(company_id, title_id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        let summary = self
            .documents
            .repositories
            .documents
            .title_documents(
                company_id,
                &[title_id],
                &hidden_partners,
                visibility.payroll,
            )
            .await?
            .remove(&title_id)
            .unwrap_or_default();
        let documents_restricted = !visibility.payroll && (summary.payroll || summary.restricted);
        let ids = self
            .documents
            .repositories
            .documents
            .of_title(company_id, title_id)
            .await?;
        let views: Vec<DocumentView> =
            views_in_order(&self.documents, company_id, &hidden_partners, &ids)
                .await?
                .into_iter()
                .filter(|view| document_seen(visibility, view))
                .collect();
        let all = answers(&self.documents, actor, views, true).await?;
        let on = |target: LinkTarget| -> Vec<DocumentAnswer> {
            all.iter()
                .filter(|answer| answer.seen_links().any(|link| link.link.target == target))
                .cloned()
                .collect()
        };
        let own = on(LinkTarget::Title(title_id));
        let briefs = self
            .documents
            .repositories
            .documents
            .title_settlements(company_id, title_id)
            .await?;
        let offsets = self.offsets(company_id, &briefs).await?;
        let show_settlements = visibility.settlements && !documents_restricted;
        let settlements: Vec<SettlementDocumentsAnswer> = briefs
            .into_iter()
            .map(|settlement| SettlementDocumentsAnswer {
                offset: settlement
                    .offset_id
                    .and_then(|offset_id| offsets.get(&offset_id).cloned()),
                documents: show_settlements.then(|| on(LinkTarget::Settlement(settlement.id))),
                settlement,
            })
            .collect();
        let mut by_type = BTreeMap::new();
        let mut counted = HashSet::new();
        for answer in own.iter().chain(
            settlements
                .iter()
                .filter_map(|settlement| settlement.documents.as_ref())
                .flatten(),
        ) {
            if counted.insert(answer.view.document.id()) {
                *by_type.entry(answer.view.document.doc_type()).or_insert(0) += 1;
            }
        }
        let fiscal_notes = self
            .documents
            .repositories
            .documents
            .title_fiscal_notes(company_id, title_id)
            .await?
            .into_iter()
            .map(|(invoice_id, key)| (invoice_id, key.filter(|_| !documents_restricted)))
            .collect();
        Ok(TitleDocumentsResponse {
            fiscal_notes,
            own,
            settlements,
            by_type,
            documents_restricted,
        })
    }
}

pub struct SettlementDocumentsUseCase {
    documents: Documents,
}

impl SettlementDocumentsUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        settlement_id: Uuid,
    ) -> Result<(SettlementBrief, Vec<DocumentAnswer>), UseCaseError> {
        actor.require("settlement:read")?;
        refuse_hidden_pay(
            &self.documents.repositories,
            actor,
            settlement_id,
            "settlement",
        )
        .await?;
        let company_id = actor.company_id();
        let brief = self
            .documents
            .repositories
            .documents
            .settlement_brief(company_id, settlement_id)
            .await?
            .ok_or(UseCaseError::NotFound("settlement"))?;
        let ids = self
            .documents
            .repositories
            .documents
            .of_settlement(company_id, settlement_id)
            .await?;
        let visibility = visibility(actor);
        let hidden_partners = self.documents.hidden_partners(actor).await?;
        let views = views_in_order(&self.documents, company_id, &hidden_partners, &ids)
            .await?
            .into_iter()
            .filter(|view| document_seen(visibility, view))
            .collect();
        Ok((brief, answers(&self.documents, actor, views, true).await?))
    }
}

pub struct DuplicatesRequest {
    pub sha256: Option<String>,
    pub access_key: Option<String>,
    pub transaction_id: Option<String>,
}

pub struct DuplicatesUseCase {
    documents: Documents,
}

impl DuplicatesUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DuplicatesRequest,
    ) -> Result<(Vec<DuplicateAnswer>, usize), UseCaseError> {
        if !may_attach(actor, TargetKind::Title) {
            return Err(UseCaseError::Forbidden("settlement:create"));
        }
        let clean = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
        let sha256 = clean(request.sha256).map(|sha| sha.trim().to_ascii_lowercase());
        if let Some(sha) = &sha256
            && !is_sha256(sha)
        {
            return Err(invalid("sha256", "SHA-256 inválido."));
        }
        let access_key = clean(request.access_key)
            .map(|key| AccessKey::new(&key))
            .transpose()?
            .map(|key| key.as_str().to_string());
        let transaction_id = clean(request.transaction_id)
            .map(|id| TransactionId::new(&id))
            .transpose()?
            .map(|id| id.as_str().to_string());
        if sha256.is_none() && access_key.is_none() && transaction_id.is_none() {
            return Err(invalid(
                "sha256",
                "Informe o SHA-256, a chave de acesso ou o identificador da transação.",
            ));
        }
        let matches = self
            .documents
            .repositories
            .documents
            .duplicates(
                actor.company_id(),
                &DuplicateQuery {
                    sha256,
                    access_key,
                    transaction_id,
                    except: None,
                },
            )
            .await?;
        duplicate_report(
            &self.documents,
            actor.company_id(),
            visibility(actor),
            &self.documents.hidden_partners(actor).await?,
            &matches,
        )
        .await
    }
}

/// The prior versions, for the owner only (AC-28).
pub struct VersionsUseCase {
    documents: Documents,
}

impl VersionsUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        document_id: Uuid,
    ) -> Result<Vec<(DocumentVersion, String)>, UseCaseError> {
        actor.require_owner()?;
        let view = seen_view(&self.documents, actor, document_id).await?;
        let versions = self
            .documents
            .repositories
            .documents
            .versions(actor.company_id(), document_id)
            .await?;
        Ok(versions
            .into_iter()
            .filter(|version| !version.is_current())
            .map(|version| {
                let name = file_name(&view.document, view.satellite.as_ref(), &version);
                (version, name)
            })
            .collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bytes {
    Current,
    Preview,
    /// A prior version by its number (owner only).
    Version(i16),
}

pub struct FileResponse {
    pub version: DocumentVersion,
    pub file_name: String,
    pub file: StoredFile,
}

pub struct DocumentFileUseCase {
    documents: Documents,
}

impl DocumentFileUseCase {
    pub fn new(documents: Documents) -> Self {
        Self { documents }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        document_id: Uuid,
        which: Bytes,
    ) -> Result<FileResponse, UseCaseError> {
        require_reader(actor)?;
        if matches!(which, Bytes::Version(_)) {
            actor.require_owner()?;
        }
        let view = seen_view(&self.documents, actor, document_id).await?;
        let version = match which {
            Bytes::Current | Bytes::Preview => view.current.clone(),
            Bytes::Version(number) => self
                .documents
                .repositories
                .documents
                .versions(actor.company_id(), document_id)
                .await?
                .into_iter()
                .find(|version| version.number == number && version.purged_at.is_none())
                .ok_or(UseCaseError::NotFound("version"))?,
        };
        let key = match which {
            Bytes::Preview => version
                .preview_key()
                .ok_or(UseCaseError::NotFound("preview"))?,
            _ => version.key(),
        };
        let file = self
            .documents
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("file"))?;
        let name = file_name(&view.document, view.satellite.as_ref(), &version);
        Ok(FileResponse {
            version,
            file_name: name,
            file,
        })
    }
}
