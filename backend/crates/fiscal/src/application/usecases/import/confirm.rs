use std::collections::HashMap;
use std::sync::Arc;

use chrono::Utc;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::nfe::{Duplicatas, NfeData, NfeKind};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::analysis::{ReadNote, analyse_xml, duplicatas_state, existing_of, role_text, target};
use super::patch::NOT_MODEL_55;
use super::view::{enrich, row_json};
use super::{
    ENTITY, ImportDeps, changed, closed, company_documents, in_progress, own_batch, staged_bytes,
};
use crate::application::repositories::traits::import_repository::{
    ClaimOutcome, FilePlace, ItemCommit, ItemOutcome, KeyedNote, NoteDetails, NoteFile,
    NoteOutcome, NoteWrite, XmlChange,
};
use crate::application::usecases::invalid;
use crate::application::usecases::invoice::attach::{TypedFields, typed_data};
use crate::application::usecases::invoice::hand_restore::kept_purchase;
use crate::application::usecases::invoice::update::FinanceTitleGuard;
use crate::application::usecases::invoice::{PERSONAL_FIELDS, invoice_json};
use crate::enterprise::entities::invoice::{Invoice, ReceivedData};
use crate::enterprise::entities::invoice_import::{
    Decision, ImportBatch, ImportRow, analysis_sha256, place_pdf,
};
use crate::enterprise::value_objects::import::{
    Creator, ImportMedia, ImportStatus, ResultCode, RowStatus,
};
use crate::enterprise::value_objects::invoice::{FileKind, InvoiceKind};

pub struct ConfirmItem {
    pub file_id: Uuid,
    pub action: String,
    pub keep_unverified_signature: bool,
    pub restore: bool,
    pub upgrade: bool,
}

pub struct ConfirmRequest {
    pub id: Uuid,
    pub analysis_sha256: String,
    pub items: Vec<ConfirmItem>,
}

pub struct ConfirmResponse {
    pub summary: Vec<Value>,
}

pub struct ConfirmImportUseCase {
    deps: Arc<ImportDeps>,
}

pub fn received_from(data: &NfeData) -> ReceivedData {
    ReceivedData {
        kind: match data.kind {
            NfeKind::Nfe => InvoiceKind::Nfe,
            NfeKind::Cte => InvoiceKind::Cte,
        },
        access_key: Some(data.access_key.clone()),
        number: data.number.clone(),
        series: data.series.clone(),
        issuer_document: data.issuer.document.clone(),
        issuer_name: data.issuer.name.clone(),
        recipient_document: data.recipient.as_ref().map(|party| party.document.clone()),
        issued_on: data.issued_on,
        total: data.total,
    }
}

pub fn duplicatas_of(data: &NfeData) -> Vec<shared_kernel::nfe::Duplicata> {
    match &data.duplicatas {
        Duplicatas::Read(list) => list.clone(),
        _ => Vec::new(),
    }
}

fn staged_file(row: &ImportRow, kind: FileKind) -> Option<NoteFile> {
    Some(NoteFile {
        kind,
        place: FilePlace::Bucket(row.storage_key()?),
        size: row.size_bytes?,
        sha256: row.sha256.clone()?,
        original_name: row.original_name.clone(),
    })
}

pub fn xml_details(read: &ReadNote, import_id: Option<Uuid>, kept_by: Option<Uuid>) -> NoteDetails {
    let verified = read.verdict.is_valid();
    NoteDetails {
        company_role: role_text(read.role),
        source: "xml",
        signature: read.verdict.stored(),
        signature_problem: read.verdict.problem().map(|problem| problem.code()),
        signature_kept_by: if verified { None } else { kept_by },
        signature_kept_at: if verified { None } else { Some(Utc::now()) },
        protocol_status: read
            .data
            .protocol
            .as_ref()
            .filter(|protocol| protocol.is_shown())
            .and_then(|protocol| i16::try_from(protocol.status).ok()),
        protocol_number: read
            .data
            .protocol
            .as_ref()
            .filter(|protocol| protocol.is_shown())
            .and_then(|protocol| protocol.number.clone()),
        import_id,
        duplicatas: duplicatas_state(&read.data.duplicatas),
        signed_digest: read
            .data
            .content_digest
            .as_ref()
            .map(|digest| digest.as_str().to_string()),
    }
}

fn typed_details(batch: &ImportBatch, issuer_is_company: bool) -> NoteDetails {
    NoteDetails {
        company_role: if issuer_is_company {
            "issuer"
        } else {
            "recipient"
        },
        source: "pdf_typed",
        signature: "absent",
        signature_problem: None,
        signature_kept_by: None,
        signature_kept_at: None,
        protocol_status: None,
        protocol_number: None,
        import_id: Some(batch.id),
        duplicatas: "none",
        signed_digest: None,
    }
}

pub fn for_creator(decided: Decision, created_by: Creator) -> Decision {
    if created_by.is_integration() {
        Decision {
            keep_unverified_signature: false,
            restore: false,
            ..decided
        }
    } else {
        decided
    }
}

fn refuse(mut row: ImportRow, code: ResultCode) -> Plan {
    finish(&mut row, RowStatus::Refused, Some(code));
    Plan {
        row,
        write: None,
        action: None,
        on_taken: RowStatus::AlreadyImported,
    }
}

fn finish(row: &mut ImportRow, status: RowStatus, code: Option<ResultCode>) {
    row.status = status;
    if let Some(code) = code {
        row.result_code = Some(code);
    }
}

struct Plan {
    row: ImportRow,
    write: Option<NoteWrite>,
    action: Option<ActionPerformed>,
    on_taken: RowStatus,
}

impl ConfirmImportUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ConfirmRequest,
    ) -> Result<ConfirmResponse, UseCaseError> {
        let batch = own_batch(&self.deps, actor, request.id).await?;
        match batch.status {
            ImportStatus::Confirmed => return self.summary(actor, &batch).await,
            ImportStatus::Confirming => return Err(in_progress()),
            ImportStatus::Open if batch.accepts_changes(Utc::now()) => {}
            _ => return Err(closed()),
        }
        let rows = self.deps.imports.rows(actor.company_id(), batch.id).await?;
        if analysis_sha256(&rows) != request.analysis_sha256 {
            return Err(changed());
        }
        if rows
            .iter()
            .any(|row| row.is_listed() && row.status == RowStatus::Expanding)
        {
            return Err(changed());
        }
        let mut decisions: HashMap<Uuid, Decision> = HashMap::new();
        for item in &request.items {
            if !rows
                .iter()
                .any(|row| row.id == item.file_id && row.is_listed())
            {
                return Err(invalid("items", "Um dos arquivos não é deste lote."));
            }
            let import = match item.action.as_str() {
                "import" => true,
                "skip" => false,
                _ => return Err(invalid("items", "Use import ou skip em cada arquivo.")),
            };
            decisions.insert(
                item.file_id,
                for_creator(
                    Decision {
                        import,
                        keep_unverified_signature: item.keep_unverified_signature,
                        restore: item.restore,
                        upgrade: item.upgrade,
                    },
                    batch.created_by,
                ),
            );
        }
        let stored: Vec<(Uuid, Decision)> = rows
            .iter()
            .filter(|row| row.is_listed())
            .map(|row| (row.id, decisions.get(&row.id).copied().unwrap_or_default()))
            .collect();
        match self
            .deps
            .imports
            .claim_confirm(actor.company_id(), batch.id, &stored, false)
            .await?
        {
            ClaimOutcome::Claimed(claimed) => {
                let confirmed_by = Creator::of(actor).unwrap_or(claimed.created_by);
                run(&self.deps, actor, &claimed, confirmed_by).await?;
                self.summary(actor, &claimed).await
            }
            ClaimOutcome::InProgress => Err(in_progress()),
            ClaimOutcome::Confirmed => self.summary(actor, &batch).await,
            ClaimOutcome::Closed => Err(closed()),
        }
    }

    async fn summary(
        &self,
        actor: &Actor,
        batch: &ImportBatch,
    ) -> Result<ConfirmResponse, UseCaseError> {
        let rows: Vec<ImportRow> = self
            .deps
            .imports
            .rows(actor.company_id(), batch.id)
            .await?
            .into_iter()
            .filter(|row| row.counts_as_file())
            .collect();
        let documents = company_documents(&self.deps, actor.company_id()).await?;
        let enrichment = enrich(&self.deps, actor, &rows, &documents).await?;
        Ok(ConfirmResponse {
            summary: rows
                .iter()
                .map(|row| row_json(row, &enrichment, &documents))
                .collect(),
        })
    }
}

pub async fn resume(deps: &ImportDeps, batch: &ImportBatch) -> Result<(), UseCaseError> {
    let actor = Actor::system(None, batch.company_id);
    match deps
        .imports
        .claim_confirm(batch.company_id, batch.id, &[], true)
        .await?
    {
        ClaimOutcome::Claimed(claimed) => run(deps, &actor, &claimed, claimed.created_by).await,
        _ => Ok(()),
    }
}

async fn run(
    deps: &ImportDeps,
    actor: &Actor,
    batch: &ImportBatch,
    confirmed_by: Creator,
) -> Result<(), UseCaseError> {
    let company_id = batch.company_id;
    let documents = company_documents(deps, company_id).await?;
    let mut rows = deps.imports.rows(company_id, batch.id).await?;
    rows.retain(|row| row.is_listed());
    let order: Vec<Uuid> = rows
        .iter()
        .filter(|row| row.media != ImportMedia::Pdf)
        .chain(rows.iter().filter(|row| row.media == ImportMedia::Pdf))
        .map(|row| row.id)
        .collect();
    for id in order {
        let Some(index) = rows.iter().position(|row| row.id == id) else {
            continue;
        };
        let row = rows[index].clone();
        if row.status.is_final() || matches!(row.status, RowStatus::Expanded | RowStatus::Expanding)
        {
            continue;
        }
        let decided = for_creator(row.decision.unwrap_or_default(), batch.created_by);
        let plan = if row.is_refused() {
            Plan {
                row,
                write: None,
                action: None,
                on_taken: RowStatus::AlreadyImported,
            }
        } else if !decided.import {
            let mut row = row;
            finish(&mut row, RowStatus::Skipped, None);
            Plan {
                row,
                write: None,
                action: None,
                on_taken: RowStatus::AlreadyImported,
            }
        } else if row.media == ImportMedia::Xml {
            plan_xml(deps, actor, batch, &documents, row, decided, confirmed_by).await?
        } else {
            plan_pdf(deps, actor, batch, &documents, &rows, row, decided).await?
        };
        let finished = commit(deps, actor, batch, plan).await?;
        rows[index] = finished;
    }
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for row in &rows {
        *counts.entry(row.status.as_str()).or_default() += 1;
    }
    let decisions: Vec<Value> = rows
        .iter()
        .filter_map(|row| {
            row.decision.map(|decision| {
                json!({
                    "file_id": row.id,
                    "import": decision.import,
                    "keep_unverified_signature": decision.keep_unverified_signature,
                    "restore": decision.restore,
                    "upgrade": decision.upgrade,
                })
            })
        })
        .collect();
    let action = ActionPerformed::new(actor, "fiscal.invoice_import.confirm", ENTITY, batch.id)
        .after(json!({ "id": batch.id, "source": batch.source(), "counts": counts, "items": decisions }));
    deps.imports
        .finish_confirm(company_id, batch.id, confirmed_by, &action)
        .await?;
    Ok(())
}

async fn commit(
    deps: &ImportDeps,
    actor: &Actor,
    batch: &ImportBatch,
    plan: Plan,
) -> Result<ImportRow, UseCaseError> {
    let mut row = plan.row;
    let mut write = plan.write;
    let mut action = plan.action;
    let guard = FinanceTitleGuard {
        finance: deps.finance.clone(),
        actor,
        idle_ticket: None,
        removed_ticket: None,
    };
    for _ in 0..2 {
        let outcome = deps
            .imports
            .commit_item(ItemCommit {
                guard: Some(&guard),
                company_id: batch.company_id,
                import_id: batch.id,
                row: row.clone(),
                write: write.clone(),
                action: action.clone(),
            })
            .await?;
        match outcome {
            ItemOutcome::Committed(NoteOutcome::Written { invoice_id, .. }) => {
                row.invoice_id = Some(invoice_id);
                return Ok(row);
            }
            ItemOutcome::Committed(NoteOutcome::KeyTaken) => {
                finish(&mut row, plan.on_taken, Some(ResultCode::AlreadyImported));
                write = None;
                action = None;
            }
            ItemOutcome::Committed(NoteOutcome::Gone | NoteOutcome::Stale) => {
                if write.is_none() {
                    return Ok(row);
                }
                finish(&mut row, RowStatus::Skipped, None);
                write = None;
                action = None;
            }
            ItemOutcome::Committed(NoteOutcome::MonthClosed) => {
                finish(&mut row, RowStatus::Skipped, Some(ResultCode::MonthClosed));
                write = None;
                action = None;
            }
            ItemOutcome::Skipped | ItemOutcome::NotConfirming => return Ok(row),
        }
    }
    Ok(row)
}

fn import_action(
    actor: &Actor,
    name: &str,
    invoice: Value,
    invoice_id: Uuid,
    batch: &ImportBatch,
    row: &ImportRow,
    extra: Value,
) -> ActionPerformed {
    let mut after = json!({
        "invoice": invoice,
        "import_id": batch.id,
        "batch_source": batch.source(),
        "file_id": row.id,
        "sha256": row.sha256,
        "original_name": row.original_name,
    });
    if let (Some(target), Some(extra)) = (after.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
    let mut personal: Vec<String> = PERSONAL_FIELDS
        .iter()
        .map(|path| format!("/invoice{path}"))
        .collect();
    personal.push("/original_name".to_string());
    ActionPerformed::new(actor, name, "invoice", invoice_id)
        .after(after)
        .personal_fields(personal)
}

#[allow(clippy::too_many_arguments)]
async fn plan_xml(
    deps: &ImportDeps,
    actor: &Actor,
    batch: &ImportBatch,
    documents: &[shared_kernel::value_objects::Document],
    row: ImportRow,
    decided: Decision,
    confirmed_by: Creator,
) -> Result<Plan, UseCaseError> {
    let company_id = batch.company_id;
    let mut fresh = row.clone();
    if row.duplicate_of.is_some() {
        finish(
            &mut fresh,
            RowStatus::Skipped,
            Some(ResultCode::DuplicateInBatch),
        );
        return Ok(Plan {
            row: fresh,
            write: None,
            action: None,
            on_taken: RowStatus::AlreadyImported,
        });
    }
    let Some(bytes) = staged_bytes(deps.storage.as_ref(), &row).await? else {
        finish(
            &mut fresh,
            RowStatus::Refused,
            Some(ResultCode::InvalidFile),
        );
        return Ok(Plan {
            row: fresh,
            write: None,
            action: None,
            on_taken: RowStatus::AlreadyImported,
        });
    };
    fresh.analysis = Default::default();
    let read = analyse_xml(deps, company_id, documents, &mut fresh, bytes).await?;
    fresh.duplicate_of = None;
    let skip = |mut row: ImportRow, code: Option<ResultCode>| {
        finish(&mut row, RowStatus::Skipped, code);
        Ok(Plan {
            row,
            write: None,
            action: None,
            on_taken: RowStatus::AlreadyImported,
        })
    };
    let Some(read) = read else {
        return Ok(Plan {
            row: fresh,
            write: None,
            action: None,
            on_taken: RowStatus::AlreadyImported,
        });
    };
    let verified = read.verdict.is_valid();
    let kept = !verified && decided.keep_unverified_signature;
    let kept_by = if kept { confirmed_by.user_id() } else { None };
    let Some(file) = staged_file(&fresh, FileKind::ReceivedXml) else {
        return skip(fresh, None);
    };
    let data = received_from(&read.data);
    let details = xml_details(&read, Some(batch.id), kept_by);
    let extra = json!({
        "signature": details.signature,
        "signature_problem": details.signature_problem,
        "signature_kept_by": kept_by,
        "company_role": details.company_role,
        "protocol_status": details.protocol_status,
        "duplicatas": duplicatas_of(&read.data).len(),
    });
    match fresh.result_code {
        Some(ResultCode::New | ResultCode::SignatureNotVerified) => {
            if !verified && !kept {
                if batch.created_by.is_integration() {
                    return Ok(refuse(fresh, ResultCode::SignatureNotVerified));
                }
                return skip(fresh, Some(ResultCode::SignatureNotVerified));
            }
            let invoice = Invoice::received(company_id, data, None)?;
            let action = import_action(
                actor,
                "fiscal.invoice.import",
                invoice_json(&invoice),
                invoice.id(),
                batch,
                &fresh,
                extra,
            );
            finish(&mut fresh, RowStatus::Imported, Some(ResultCode::New));
            Ok(Plan {
                row: fresh,
                write: Some(NoteWrite::Create {
                    invoice: Box::new(invoice),
                    details,
                    duplicatas: duplicatas_of(&read.data),
                    files: vec![file],
                }),
                action: Some(action),
                on_taken: RowStatus::AlreadyImported,
            })
        }
        Some(ResultCode::Removed) => {
            if batch.created_by.is_integration() {
                return Ok(refuse(fresh, ResultCode::RemovedNoteNeedsMember));
            }
            if !decided.restore {
                return skip(fresh, None);
            }
            if !verified && !kept {
                return skip(fresh, None);
            }
            let Some(note) = keyed(deps, company_id, &fresh)
                .await?
                .filter(KeyedNote::is_removed)
            else {
                return skip(fresh, None);
            };
            let purchase = kept_purchase(deps.finance.as_ref(), company_id, &note).await?;
            let has_xml = note.xml_sha256.is_some();
            let xml = (!has_xml).then(|| {
                Box::new(XmlChange {
                    data,
                    details: details.clone(),
                    duplicatas: duplicatas_of(&read.data),
                    file,
                    supersede: false,
                    expected_xml_sha256: None,
                    keep_duplicatas: false,
                })
            });
            let action = ActionPerformed::new(actor, "fiscal.invoice.restore", "invoice", note.invoice_id)
                .before(json!({ "deleted": true, "operation": note.purchase_id.map(|_| "purchase"), "operation_id": note.purchase_id }))
                .after(json!({ "deleted": false, "operation": purchase.map(|link| link.kind().as_str()), "operation_id": purchase.map(|link| link.id()), "import_id": batch.id, "batch_source": batch.source(), "xml_added": !has_xml, "signature": details.signature }));
            finish(&mut fresh, RowStatus::Restored, None);
            Ok(Plan {
                row: fresh,
                write: Some(NoteWrite::Change {
                    invoice_id: note.invoice_id,
                    restore: true,
                    xml,
                    details: None,
                    pdf: None,
                    link: purchase,
                }),
                action: Some(action),
                on_taken: RowStatus::AlreadyImported,
            })
        }
        Some(ResultCode::UpgradeAvailable) => {
            if !decided.upgrade || (!verified && !kept) {
                return skip(fresh, None);
            }
            let Some(note) = keyed(deps, company_id, &fresh).await? else {
                return skip(fresh, None);
            };
            let keep_duplicatas = deps
                .finance
                .title_by_fiscal_invoice(company_id, note.invoice_id)
                .await?
                .is_some();
            let same_bytes = note.xml_sha256.as_deref() == fresh.sha256.as_deref();
            let write = if same_bytes {
                NoteWrite::Change {
                    invoice_id: note.invoice_id,
                    restore: false,
                    xml: None,
                    details: Some(details.clone()),
                    pdf: None,
                    link: None,
                }
            } else {
                NoteWrite::Change {
                    invoice_id: note.invoice_id,
                    restore: false,
                    xml: Some(Box::new(XmlChange {
                        data,
                        details: details.clone(),
                        duplicatas: duplicatas_of(&read.data),
                        file,
                        supersede: note.xml_sha256.is_some(),
                        expected_xml_sha256: note.xml_sha256.clone(),
                        keep_duplicatas,
                    })),
                    details: None,
                    pdf: None,
                    link: None,
                }
            };
            let action = ActionPerformed::new(actor, "fiscal.invoice.upgrade", "invoice", note.invoice_id)
                .before(json!({ "signature": note.signature, "source": note.source, "xml_sha256": note.xml_sha256 }))
                .after(json!({ "signature": details.signature, "source": "xml", "xml_sha256": fresh.sha256, "import_id": batch.id, "duplicatas_kept": keep_duplicatas }));
            finish(&mut fresh, RowStatus::Upgraded, None);
            Ok(Plan {
                row: fresh,
                write: Some(write),
                action: Some(action),
                on_taken: RowStatus::AlreadyImported,
            })
        }
        Some(ResultCode::AlreadyImported) => {
            finish(&mut fresh, RowStatus::AlreadyImported, None);
            Ok(Plan {
                row: fresh,
                write: None,
                action: None,
                on_taken: RowStatus::AlreadyImported,
            })
        }
        _ => {
            if fresh.is_refused() {
                Ok(Plan {
                    row: fresh,
                    write: None,
                    action: None,
                    on_taken: RowStatus::AlreadyImported,
                })
            } else {
                skip(fresh, None)
            }
        }
    }
}

async fn keyed(
    deps: &ImportDeps,
    company_id: Uuid,
    row: &ImportRow,
) -> Result<Option<KeyedNote>, UseCaseError> {
    let Some(key) = &row.access_key else {
        return Ok(None);
    };
    let notes = deps
        .imports
        .notes_by_keys(company_id, std::slice::from_ref(key))
        .await?;
    Ok(target(&notes).cloned())
}

async fn plan_pdf(
    deps: &ImportDeps,
    actor: &Actor,
    batch: &ImportBatch,
    documents: &[shared_kernel::value_objects::Document],
    rows: &[ImportRow],
    row: ImportRow,
    decided: Decision,
) -> Result<Plan, UseCaseError> {
    let company_id = batch.company_id;
    let mut fresh = row.clone();
    let note = keyed(deps, company_id, &fresh).await?;
    let others: Vec<ImportRow> = rows
        .iter()
        .filter(|other| other.id != row.id)
        .cloned()
        .collect();
    let paired = fresh.paired_with;
    place_pdf(&others, &mut fresh, note.as_ref().map(existing_of));
    if paired.is_some() && fresh.paired_with.is_none() {
        fresh.paired_with = paired;
        fresh.result_code = Some(ResultCode::PdfWithXml);
    }
    let none = |row: ImportRow| {
        Ok(Plan {
            row,
            write: None,
            action: None,
            on_taken: RowStatus::AlreadyImported,
        })
    };
    let Some(file) = staged_file(&fresh, FileKind::ReceivedPdf) else {
        finish(
            &mut fresh,
            RowStatus::Refused,
            Some(ResultCode::InvalidFile),
        );
        return none(fresh);
    };
    match fresh.result_code {
        Some(ResultCode::PdfWithXml) => {
            let xml = fresh
                .paired_with
                .and_then(|xml| rows.iter().find(|row| row.id == xml))
                .filter(|xml| {
                    matches!(
                        xml.status,
                        RowStatus::Imported | RowStatus::Restored | RowStatus::Upgraded
                    )
                })
                .and_then(|xml| xml.invoice_id);
            let Some(invoice_id) = xml else {
                finish(
                    &mut fresh,
                    RowStatus::Skipped,
                    Some(ResultCode::PdfNotAttached),
                );
                return none(fresh);
            };
            let action = ActionPerformed::new(actor, "fiscal.invoice.file_add", "invoice", invoice_id)
                .after(json!({ "kind": "received_pdf", "import_id": batch.id, "sha256": fresh.sha256, "original_name": fresh.original_name }))
                .personal_fields(["/original_name"]);
            finish(&mut fresh, RowStatus::Imported, None);
            Ok(Plan {
                row: fresh,
                write: Some(NoteWrite::Change {
                    invoice_id,
                    restore: false,
                    xml: None,
                    details: None,
                    pdf: Some(file),
                    link: None,
                }),
                action: Some(action),
                on_taken: RowStatus::Skipped,
            })
        }
        Some(ResultCode::AlreadyImported) => {
            finish(&mut fresh, RowStatus::AlreadyImported, None);
            none(fresh)
        }
        Some(ResultCode::Removed) if batch.created_by.is_integration() => {
            Ok(refuse(fresh, ResultCode::RemovedNoteNeedsMember))
        }
        Some(ResultCode::Removed) if decided.restore => {
            let Some(note) = note else {
                finish(&mut fresh, RowStatus::Skipped, None);
                return none(fresh);
            };
            let purchase = kept_purchase(deps.finance.as_ref(), company_id, &note).await?;
            let action = ActionPerformed::new(
                actor,
                "fiscal.invoice.restore",
                "invoice",
                note.invoice_id,
            )
            .before(json!({ "deleted": true, "operation": note.purchase_id.map(|_| "purchase"), "operation_id": note.purchase_id }))
            .after(json!({ "deleted": false, "operation": purchase.map(|link| link.kind().as_str()), "operation_id": purchase.map(|link| link.id()), "import_id": batch.id, "batch_source": batch.source(), "pdf_offered": true }));
            finish(&mut fresh, RowStatus::Restored, None);
            Ok(Plan {
                row: fresh,
                write: Some(NoteWrite::Change {
                    invoice_id: note.invoice_id,
                    restore: true,
                    xml: None,
                    details: None,
                    pdf: Some(file),
                    link: purchase,
                }),
                action: Some(action),
                on_taken: RowStatus::AlreadyImported,
            })
        }
        Some(ResultCode::PdfPending) => {
            finish(
                &mut fresh,
                RowStatus::Refused,
                Some(ResultCode::PdfFieldsMissing),
            );
            none(fresh)
        }
        Some(ResultCode::PdfReady) => {
            let Some(fields) = fresh.analysis.fields.clone() else {
                finish(
                    &mut fresh,
                    RowStatus::Refused,
                    Some(ResultCode::PdfFieldsMissing),
                );
                return none(fresh);
            };
            if fields
                .access_key
                .as_deref()
                .map(shared_kernel::nfe::AccessKey::new)
                .transpose()
                .ok()
                .flatten()
                .is_some_and(|key| key.model() != 55)
            {
                return Err(invalid("fields.access_key", NOT_MODEL_55));
            }
            let data = typed_data(TypedFields {
                kind: Some(
                    if fields.access_key.is_some() {
                        "nfe"
                    } else {
                        "other"
                    }
                    .to_string(),
                ),
                access_key: fields.access_key.clone(),
                number: Some(fields.number.clone()),
                series: fields.series.clone(),
                issuer_name: Some(fields.issuer_name.clone()),
                issuer_document: Some(fields.issuer_document.clone()),
                recipient_document: fields.recipient_document.clone(),
                issued_on: Some(fields.issued_on),
                total: Some(fields.total),
            })?;
            let issuer_is_company = documents.contains(&data.issuer_document);
            let invoice = Invoice::received(company_id, data, None)?;
            let action = import_action(
                actor,
                "fiscal.invoice.import",
                invoice_json(&invoice),
                invoice.id(),
                batch,
                &fresh,
                json!({ "source": "pdf_typed", "signature": "absent" }),
            );
            finish(&mut fresh, RowStatus::Imported, None);
            Ok(Plan {
                row: fresh,
                write: Some(NoteWrite::Create {
                    invoice: Box::new(invoice),
                    details: typed_details(batch, issuer_is_company),
                    duplicatas: Vec::new(),
                    files: vec![file],
                }),
                action: Some(action),
                on_taken: RowStatus::AlreadyImported,
            })
        }
        _ => {
            finish(&mut fresh, RowStatus::Skipped, None);
            none(fresh)
        }
    }
}
