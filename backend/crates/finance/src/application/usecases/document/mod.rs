//! Document attachments on titles and settlements (ADR 0016, slices S1 and S2).
pub mod create;
pub mod fields;
pub mod fiscal_note;
pub mod link;
pub mod preview;
pub mod purge;
pub mod read;
pub mod replace;
pub mod summary;
pub mod upload;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fiscal_note_directory::FiscalNoteDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::document_repository::{
    DocumentView, DuplicateMatch, DuplicateQuery, IdempotencyCaller, StoredIdempotency, TargetInfo,
    Visibility,
};
use crate::application::usecases::{Ports, Repositories};
use shared_kernel::value_objects::PAYROLL_READ;

use crate::documents::nfe::NfeReader;
use crate::enterprise::entities::document::{
    DocumentLink, DocumentVersion, Fields, LinkTarget, Satellite, file_name,
};
use crate::enterprise::value_objects::doc_type::TargetKind;

/// What only the documents topic needs beyond finance's ports.
#[derive(Clone)]
pub struct DocumentPorts {
    pub fiscal_notes: Arc<dyn FiscalNoteDirectory>,
    /// The S0a stand-in for `shared_kernel::nfe::read_verified` with app's trust anchors.
    pub nfe: Arc<dyn NfeReader>,
}

/// Everything a document use case works with.
#[derive(Clone)]
pub struct Documents {
    pub repositories: Repositories,
    pub ports: Ports,
    pub file_storage: Arc<dyn FileStorage>,
    pub document_ports: DocumentPorts,
}

/// Decisions 8 and 9: what the caller may see where documents are listed or read.
pub fn visibility(actor: &Actor) -> Visibility {
    Visibility {
        titles: actor.has("title:read"),
        settlements: actor.has("settlement:read"),
        payroll: sees_payroll(actor),
    }
}

/// What who has no Folha reads instead of a payroll title's description.
pub const PAYROLL_LINE: &str = "Pagamento de pessoal";

/// Decision 9, and #111 AC-8c: the assistant never sees the payroll, whatever the member may.
pub fn sees_payroll(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_none()
        && (actor.is_owner() || actor.has(PAYROLL_READ))
}

/// #111 AC-8c: the partners whose titles' documents the assistant is not shown, employees; none
/// for a person.
pub async fn hidden_partners(
    partners: &dyn PartnerDirectory,
    actor: &Actor,
) -> Result<Vec<Uuid>, UseCaseError> {
    if actor.caller().assistant_connection_id().is_none() {
        return Ok(Vec::new());
    }
    partners.employee_ids(actor.company_id()).await
}

impl Documents {
    pub async fn hidden_partners(&self, actor: &Actor) -> Result<Vec<Uuid>, UseCaseError> {
        hidden_partners(self.ports.partners.as_ref(), actor).await
    }

    pub async fn views(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<DocumentView>, UseCaseError> {
        let hidden_partners = self.hidden_partners(actor).await?;
        Ok(self
            .repositories
            .documents
            .views(actor.company_id(), ids, &hidden_partners)
            .await?)
    }
}

/// Decision 8: attaching to a title takes `settlement:create` or `title:update`; to a
/// settlement or to a bill's payment, `settlement:create` (AC-39). The owner always may.
pub fn may_attach(actor: &Actor, kind: TargetKind) -> bool {
    match kind {
        TargetKind::Title => actor.has("settlement:create") || actor.has("title:update"),
        TargetKind::Settlement | TargetKind::CardBillPayment => actor.has("settlement:create"),
    }
}

pub fn require_attach(actor: &Actor, kind: TargetKind) -> Result<(), UseCaseError> {
    if may_attach(actor, kind) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("settlement:create"))
    }
}

/// Link, unlink, edit fields, replace: the owner or `settlement:create` (Decision 8).
pub fn require_manage(actor: &Actor) -> Result<(), UseCaseError> {
    actor.require("settlement:create")
}

pub fn require_payroll(actor: &Actor) -> Result<(), UseCaseError> {
    if visibility(actor).payroll {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden(PAYROLL_READ))
    }
}

/// A link the caller may see: title links with `title:read`, the links of settlements and of
/// bills' payments with `settlement:read` (Decision 8; ADR 0053 D4).
pub fn link_seen(visibility: Visibility, target: LinkTarget) -> bool {
    match target {
        LinkTarget::Title(_) => visibility.titles,
        LinkTarget::Settlement(_) | LinkTarget::CardBillPayment(_) => visibility.settlements,
    }
}

/// A document the caller may read: not purged, with a visible link it may see, and not
/// Folha-restricted unless it holds Folha (Decision 9).
pub fn document_seen(visibility: Visibility, view: &DocumentView) -> bool {
    view.is_visible()
        && (!view.restricted || visibility.payroll)
        && view
            .visible_links()
            .any(|link| link_seen(visibility, link.link.target))
}

/// What could repeat a document already stored.
async fn matches_of(
    documents: &Documents,
    company_id: Uuid,
    view: &DocumentView,
) -> Result<Vec<DuplicateMatch>, UseCaseError> {
    Ok(documents
        .repositories
        .documents
        .duplicates(
            company_id,
            &DuplicateQuery {
                sha256: Some(view.current.sha256.clone()),
                access_key: None,
                transaction_id: view
                    .satellite
                    .as_ref()
                    .and_then(Satellite::transaction_id)
                    .map(|id| id.as_str().to_string()),
                except: Some(view.document.id()),
            },
        )
        .await?)
}

/// A document as answered, with what the caller may see of it.
#[derive(Debug, Clone)]
pub struct DocumentAnswer {
    pub view: DocumentView,
    pub file_name: String,
    pub duplicates: Vec<DuplicateAnswer>,
    pub visibility: Visibility,
    pub owner: bool,
    pub names: HashMap<Uuid, String>,
}

impl DocumentAnswer {
    /// Divergence (Decision 3): the receipt's amount against the effective total of its
    /// active payments; `None` when equal, when either is absent, or for a caller who may
    /// not see the receipt's settlements.
    pub fn divergence(
        &self,
    ) -> Option<(
        i64,
        &crate::application::repositories::traits::document_repository::LinkedNet,
    )> {
        let amount = self.view.satellite.as_ref()?.proof_amount()?;
        let linked = self.view.linked_net.as_ref()?;
        (self.visibility.settlements && linked.total != amount).then_some((amount, linked))
    }

    pub fn seen_links(
        &self,
    ) -> impl Iterator<Item = &crate::application::repositories::traits::document_repository::LinkView>
    {
        let visibility = self.visibility;
        self.view
            .visible_links()
            .filter(move |link| link_seen(visibility, link.link.target))
    }
}

pub async fn answers(
    documents: &Documents,
    actor: &Actor,
    views: Vec<DocumentView>,
    with_duplicates: bool,
) -> Result<Vec<DocumentAnswer>, UseCaseError> {
    let visibility = visibility(actor);
    let mut users: Vec<Uuid> = Vec::new();
    for view in &views {
        users.push(view.current.uploaded_by);
        users.extend(view.links.iter().map(|link| link.link.linked_by));
    }
    users.sort();
    users.dedup();
    let names = if users.is_empty() {
        HashMap::new()
    } else {
        documents
            .ports
            .members
            .names(actor.company_id(), &users)
            .await?
    };
    let mut matches = Vec::with_capacity(views.len());
    for view in &views {
        matches.push(if with_duplicates {
            matches_of(documents, actor.company_id(), view).await?
        } else {
            Vec::new()
        });
    }
    let matched = matched_views(
        documents,
        actor.company_id(),
        &documents.hidden_partners(actor).await?,
        matches.iter().flatten(),
    )
    .await?;
    let mut answers = Vec::with_capacity(views.len());
    for (view, matches) in views.into_iter().zip(matches) {
        let (duplicates, _) = report_of(visibility, &matched, &matches);
        answers.push(DocumentAnswer {
            file_name: file_name(&view.document, view.satellite.as_ref(), &view.current),
            view,
            duplicates,
            visibility,
            owner: actor.is_owner(),
            names: names.clone(),
        });
    }
    Ok(answers)
}

/// The one document the caller may read, else 404 (another company's, purged, unseen).
pub async fn seen_view(
    documents: &Documents,
    actor: &Actor,
    document_id: Uuid,
) -> Result<DocumentView, UseCaseError> {
    let visibility = visibility(actor);
    documents
        .views(actor, &[document_id])
        .await?
        .into_iter()
        .find(|view| document_seen(visibility, view))
        .ok_or(UseCaseError::NotFound("document"))
}

fn fields_json(satellite: Option<&Satellite>) -> Value {
    let Some(satellite) = satellite else {
        return Value::Null;
    };
    let mut object = serde_json::Map::new();
    for (key, value) in satellite.values() {
        object.insert(key.to_string(), value.map_or(Value::Null, Value::String));
    }
    if let Fields::Invoice(fields) = &satellite.fields {
        object.insert(
            "signature".to_string(),
            fields
                .signature
                .map_or(Value::Null, |signature| json!(signature.as_str())),
        );
    }
    object.insert("source".to_string(), json!(satellite.source.as_str()));
    Value::Object(object)
}

pub fn version_json(version: &DocumentVersion) -> Value {
    json!({
        "id": version.id,
        "number": version.number,
        "media": version.media.as_str(),
        "content_type": version.media.mime(),
        "size_bytes": version.size_bytes,
        "sha256": version.sha256,
        "original_name": version.original_name.as_ref().map(|name| name.as_str()),
        "captured_at": version.captured_at,
        "uploaded_by": version.uploaded_by,
        "uploaded_at": version.uploaded_at,
    })
}

pub fn link_json(link: &DocumentLink) -> Value {
    json!({
        "id": link.id,
        "document_id": link.document_id,
        "target": link.target.kind().as_str(),
        "title_id": link.target.title_id(),
        "settlement_id": link.target.settlement_id(),
        "card_bill_payment_id": link.target.card_bill_payment_id(),
        "linked_by": link.linked_by,
        "linked_at": link.linked_at,
        "unlinked_by": link.unlinked_by,
        "unlinked_at": link.unlinked_at,
    })
}

/// The audit state of a document (Decision 7): metadata only, never the content or the key.
pub fn document_json(
    document: &crate::enterprise::entities::document::Document,
    satellite: Option<&Satellite>,
    version: &DocumentVersion,
) -> Value {
    let mut state = json!({
        "id": document.id(),
        "type": document.doc_type().as_str(),
        "description": document.description(),
        "version": document.version(),
        "file_name": file_name(document, satellite, version),
        "file": version_json(version),
        "fields": fields_json(satellite),
    });
    if document.is_refund() {
        state["refund"] = json!(true);
    }
    state
}

/// Decision 7 `personal_fields`: the free texts and the CPF/CNPJ paths, marked uniformly.
pub const PERSONAL_PATHS: &[&str] = &[
    "/description",
    "/file/original_name",
    "/fields/issuer_name",
    "/fields/issuer_document",
    "/fields/recipient_document",
    "/fields/beneficiary_name",
    "/fields/beneficiary_document",
    "/fields/establishment_name",
    "/fields/establishment_document",
    "/fields/bank",
];

/// `finance.document.create`/`.update`/`.replace`/`.purge` with the personal paths under both
/// `before` and `after`, the targets' partners and the read permission.
pub fn audited(
    action: ActionPerformed,
    extra_personal: &[&str],
    partners: &[Uuid],
    payroll: bool,
) -> ActionPerformed {
    let mut paths: Vec<String> = PERSONAL_PATHS.iter().map(|path| path.to_string()).collect();
    paths.extend(extra_personal.iter().map(|path| path.to_string()));
    action
        .personal_fields(paths)
        .subject_ids(partners.iter().copied())
        .read_permission(if payroll { PAYROLL_READ } else { "title:read" })
}

pub fn partners_of(targets: &[TargetInfo]) -> Vec<Uuid> {
    let mut partners: Vec<Uuid> = targets
        .iter()
        .filter_map(|target| target.partner_id)
        .collect();
    partners.sort();
    partners.dedup();
    partners
}

/// The caller's user id for `created_by`, `linked_by`, `unlinked_by` (sessions and keys).
pub fn acting_user(actor: &Actor) -> Result<Uuid, UseCaseError> {
    crate::application::usecases::contract_attachment::remover(actor)
}

/// The owner of an `Idempotency-Key`, kind included: a key and a member may share an id
/// (ADR 0018 G-7).
pub fn idempotency_caller(actor: &Actor) -> Result<IdempotencyCaller, UseCaseError> {
    match actor.caller().kind() {
        shared_kernel::CallerKind::User(id) => Ok(IdempotencyCaller::User(*id)),
        shared_kernel::CallerKind::Integration(id) => Ok(IdempotencyCaller::Integration(*id)),
        shared_kernel::CallerKind::Anonymous => Err(UseCaseError::Unauthenticated),
        shared_kernel::CallerKind::System => Err(UseCaseError::Forbidden("user")),
    }
}

pub fn link_action(
    actor: &Actor,
    link: &DocumentLink,
    partners: &[Uuid],
    payroll: bool,
    unlink: bool,
) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        if unlink {
            "finance.document.unlink"
        } else {
            "finance.document.link"
        },
        "document_link",
        link.id,
    )
    .after(link_json(link))
    .subject_ids(partners.iter().copied())
    .read_permission(if payroll { PAYROLL_READ } else { "title:read" })
}

/// Deletes a version's objects (file and preview); a missing object counts as deleted. Returns
/// whether every delete succeeded.
pub async fn delete_version_objects(
    file_storage: &dyn FileStorage,
    version: &DocumentVersion,
) -> bool {
    let mut deleted = true;
    for key in version.keys() {
        if file_storage.delete(&key).await.is_err() {
            tracing::warn!(version_id = %version.id, "could not delete a purged document version's object");
            deleted = false;
        }
    }
    deleted
}

/// One match of the duplicate warning, as the caller may see it.
#[derive(Debug, Clone)]
pub struct DuplicateAnswer {
    pub document_id: Uuid,
    pub file_name: String,
    pub reason: crate::application::repositories::traits::document_repository::DuplicateReason,
    pub doc_type: crate::enterprise::value_objects::doc_type::DocType,
    /// The links to titles the caller may see: the target, its title, the title's description and kind.
    pub targets: Vec<(LinkTarget, Uuid, String, String)>,
}

async fn matched_views(
    documents: &Documents,
    company_id: Uuid,
    hidden_partners: &[Uuid],
    matches: impl Iterator<Item = &DuplicateMatch>,
) -> Result<HashMap<Uuid, DocumentView>, UseCaseError> {
    let mut ids: Vec<Uuid> = matches.map(|found| found.document_id).collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(documents
        .repositories
        .documents
        .views(company_id, &ids, hidden_partners)
        .await?
        .into_iter()
        .map(|view| (view.document.id(), view))
        .collect())
}

/// Splits matches into the ones shown in detail and a count of the ones the caller may not see
/// in detail (`restricted_count`). Folha-restricted matches are left out entirely for a caller
/// without Folha (Decision 9).
pub async fn duplicate_report(
    documents: &Documents,
    company_id: Uuid,
    visibility: Visibility,
    hidden_partners: &[Uuid],
    matches: &[DuplicateMatch],
) -> Result<(Vec<DuplicateAnswer>, usize), UseCaseError> {
    let views = matched_views(documents, company_id, hidden_partners, matches.iter()).await?;
    Ok(report_of(visibility, &views, matches))
}

fn report_of(
    visibility: Visibility,
    views: &HashMap<Uuid, DocumentView>,
    matches: &[DuplicateMatch],
) -> (Vec<DuplicateAnswer>, usize) {
    let mut shown = Vec::new();
    let mut hidden = HashSet::new();
    for found in matches {
        let Some(view) = views.get(&found.document_id) else {
            continue;
        };
        if view.restricted && !visibility.payroll {
            continue;
        }
        if !document_seen(visibility, view) {
            hidden.insert(found.document_id);
            continue;
        }
        shown.push(DuplicateAnswer {
            document_id: found.document_id,
            file_name: file_name(&view.document, view.satellite.as_ref(), &view.current),
            reason: found.reason,
            doc_type: view.document.doc_type(),
            targets: view
                .visible_links()
                .filter(|link| link_seen(visibility, link.link.target))
                .filter_map(|link| {
                    Some((
                        link.link.target,
                        link.title_id?,
                        link.title_description.clone(),
                        link.title_kind.clone(),
                    ))
                })
                .collect(),
        });
    }
    (shown, hidden.len())
}

/// An NF-e XML read through the one shared verifier (Amendment 5).
pub struct ReadInvoice {
    pub satellite: Satellite,
    /// The AC-35 text of a signature that is not verified; `None` when verified.
    pub signature_text: Option<&'static str>,
}

/// Reads an NF-e XML under the verdict policy: homologation and other models are refused;
/// anything but a checked chain needs `confirm_unverified_signature` (H1).
pub async fn read_invoice_xml(
    documents: &Documents,
    bytes: &bytes::Bytes,
    confirm_unverified: bool,
) -> Result<Satellite, UseCaseError> {
    let read = read_invoice(documents, bytes).await?;
    match read.signature_text {
        Some(text) if !confirm_unverified => Err(crate::application::usecases::rule(
            "signature_not_verified",
            text,
        )),
        _ => Ok(read.satellite),
    }
}

/// The verified read alone, for a caller that decides on the verdict itself.
pub async fn read_invoice(
    documents: &Documents,
    bytes: &bytes::Bytes,
) -> Result<ReadInvoice, UseCaseError> {
    use shared_kernel::nfe::{Environment, NfeKind};

    use crate::enterprise::entities::document::{SignatureStatus, satellite_from_xml};

    // Parsing and verifying up to 1 MB is CPU work: off the async workers (S-6).
    let reader = documents.document_ports.nfe.clone();
    let owned = bytes.clone();
    let verified = tokio::task::spawn_blocking(move || reader.read_verified(&owned))
        .await
        .map_err(|_| {
            UseCaseError::Repository(shared_kernel::RepositoryError::Unexpected(
                "the NF-e reader stopped".into(),
            ))
        })??;
    let not_nfe = || crate::application::usecases::invalid("file", "Este XML não é de uma NF-e.");
    if verified.data.kind != NfeKind::Nfe {
        return Err(not_nfe());
    }
    if verified.data.environment == Environment::Homologation {
        return Err(crate::application::usecases::invalid(
            "file",
            "Nota de homologação, sem valor fiscal.",
        ));
    }
    if verified.data.model != 55 || verified.data.access_key.model() != 55 {
        return Err(not_nfe());
    }
    let signature_text = verified.signature_text();
    let signature =
        SignatureStatus::from_text(verified.stored_signature()).unwrap_or(SignatureStatus::Invalid);
    let data = verified.data;
    let content_digest = data.content_digest;
    let satellite = satellite_from_xml(
        data.access_key,
        Some(data.number),
        data.series,
        Some(data.issuer.document),
        Some(data.issuer.name),
        data.recipient.map(|recipient| recipient.document),
        Some(data.issued_on),
        Some(data.total),
        signature,
        content_digest,
    );
    Ok(ReadInvoice {
        satellite,
        signature_text,
    })
}

/// The SHA-256 of what identifies one upload attempt (API sketch, Idempotency-Key).
pub fn request_hash(parts: &Value) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(parts.to_string().as_bytes()))
}

/// What an `Idempotency-Key` already saved, with the SHA-256 of the version it stored.
pub async fn replayed_file(
    documents: &Documents,
    actor: &Actor,
    caller: IdempotencyCaller,
    key: Uuid,
) -> Result<Option<(StoredIdempotency, String)>, UseCaseError> {
    let company_id = actor.company_id();
    let repository = &documents.repositories.documents;
    let Some(stored) = repository.idempotency(company_id, caller, key).await? else {
        return Ok(None);
    };
    Ok(repository
        .versions(company_id, stored.document_id)
        .await?
        .into_iter()
        .find(|version| version.id == stored.version_id)
        .map(|version| (stored, version.sha256)))
}

pub fn idempotency_key_reused() -> UseCaseError {
    crate::application::usecases::rule(
        "idempotency_key_reused",
        "Esta tentativa já foi usada para outro arquivo.",
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_assistant_never_sees_the_payroll_even_for_an_owner() {
        let company_id = Uuid::now_v7();
        let user_id = Uuid::now_v7();
        let payroll = BTreeSet::from([PAYROLL_READ.to_string()]);
        let owner = Actor::user(None, user_id, company_id, true, BTreeSet::new());
        let reader = Actor::user(None, user_id, company_id, false, payroll.clone());

        assert!(visibility(&owner).payroll);
        assert!(visibility(&reader).payroll);
        assert!(!visibility(&owner.with_assistant_connection(Uuid::now_v7())).payroll);
        assert!(!visibility(&reader.with_assistant_connection(Uuid::now_v7())).payroll);
        assert!(
            require_payroll(&Actor::assistant(
                None,
                user_id,
                company_id,
                true,
                payroll,
                shared_kernel::AssistantReach::Member,
                Uuid::now_v7()
            ))
            .is_err()
        );
    }
}
