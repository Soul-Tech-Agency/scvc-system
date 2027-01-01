use std::collections::HashMap;

use serde_json::{Value, json};
use shared_kernel::nfe::{AccessKey, CompanyRole};
use shared_kernel::value_objects::{Document, PAYROLL_READ};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ImportDeps;
use super::analysis::counterpart_from;
use crate::application::ports::document_directory::AttachedTitle;
use crate::application::ports::finance_directory::{MatchQuery, OperationRef, Visibility};
use crate::application::ports::partner_directory::PartnerRef;
use crate::application::usecases::invoice::detail::holding_purchase;
use crate::application::usecases::link_suggestion::{link_suggestions, or_nothing};
use crate::enterprise::entities::invoice_import::{
    CounterpartFacts, ImportBatch, ImportRow, analysis_sha256,
};
use crate::enterprise::value_objects::import::{
    ATTACHED_HIDDEN, IMPORTED_ATTACHED_HIDDEN, ISSUED_BY_SYSTEM, ImportMedia, ResultCode,
    RowStatus, SECOND_UPGRADE, ZIP_NOT_OPENED, is_verified, signature_message,
};

#[derive(Default)]
pub struct Enrichment {
    pub partners: HashMap<String, PartnerRef>,
    pub suggestions: HashMap<Uuid, OperationRef>,
    pub attached: HashMap<String, Vec<AttachedTitle>>,
    pub titles_visible: bool,
    pub payroll_visible: bool,
}

pub fn visibility(actor: &Actor) -> Visibility {
    Visibility {
        titles: actor.has("title:read"),
        payroll: actor.has(PAYROLL_READ),
    }
}

fn key_issuer(key: &AccessKey, company_documents: &[Document]) -> (Option<Document>, bool) {
    let parts = key.parts().issuer_document();
    let own = company_documents
        .iter()
        .any(|document| parts.names(document));
    let document = match parts {
        shared_kernel::nfe::KeyIssuer::Cnpj(document)
        | shared_kernel::nfe::KeyIssuer::Cpf(document) => Some(document),
        shared_kernel::nfe::KeyIssuer::Either { cnpj, .. } => Some(cnpj),
        shared_kernel::nfe::KeyIssuer::Unknown => None,
    };
    (document, own)
}

pub fn pdf_counterpart(
    row: &ImportRow,
    company_documents: &[Document],
) -> Option<(CounterpartFacts, CompanyRole)> {
    if row.media != ImportMedia::Pdf
        || !matches!(
            row.result_code,
            Some(ResultCode::PdfPending | ResultCode::PdfReady)
        )
    {
        return None;
    }
    let fields = row.analysis.fields.as_ref();
    let typed = |text: Option<&str>| text.and_then(|value| Document::new(value).ok());
    let (document, role, name) = match &row.access_key {
        Some(key) => {
            let (issuer, own) = key_issuer(key, company_documents);
            if own {
                (
                    typed(fields.and_then(|fields| fields.recipient_document.as_deref())),
                    CompanyRole::Issuer,
                    None,
                )
            } else {
                (
                    issuer,
                    CompanyRole::Recipient,
                    fields.map(|fields| fields.issuer_name.as_str()),
                )
            }
        }
        None => (
            typed(fields.map(|fields| fields.issuer_document.as_str())),
            CompanyRole::Recipient,
            fields.map(|fields| fields.issuer_name.as_str()),
        ),
    };
    document.map(|document| (counterpart_from(&document, name, role), role))
}

fn counterpart_of(
    row: &ImportRow,
    company_documents: &[Document],
) -> Option<(CounterpartFacts, CompanyRole)> {
    match row.media {
        ImportMedia::Xml
            if row.result_code.is_some_and(|code| {
                matches!(
                    code,
                    ResultCode::New
                        | ResultCode::SignatureNotVerified
                        | ResultCode::UpgradeAvailable
                )
            }) || row.status.is_final() =>
        {
            let role = match row.analysis.note.as_ref()?.company_role.as_str() {
                "issuer" => CompanyRole::Issuer,
                _ => CompanyRole::Recipient,
            };
            row.analysis.counterpart.clone().map(|facts| (facts, role))
        }
        ImportMedia::Pdf => pdf_counterpart(row, company_documents),
        _ => None,
    }
}

fn total_of(row: &ImportRow) -> Option<(i64, chrono::NaiveDate)> {
    if let Some(note) = &row.analysis.note {
        return Some((note.total, note.issued_on));
    }
    row.analysis
        .fields
        .as_ref()
        .map(|fields| (fields.total, fields.issued_on))
}

/// The note the row made, or the one it would change.
fn note_of(row: &ImportRow) -> Option<Uuid> {
    let existing = row.analysis.existing.map(|existing| existing.invoice_id);
    row.invoice_id.or(existing)
}

/// The suggestion of each row of `asked`, by the row's id. When the row already has a note, only
/// while that note can be linked: kept, linked to nothing, and without a bill or a purchase made
/// from it. Rows that would get the same operation get none: it can be of only one of them.
async fn suggestions(
    deps: &ImportDeps,
    actor: &Actor,
    asked: &[&ImportRow],
    queries: &[MatchQuery],
) -> Result<HashMap<Uuid, OperationRef>, UseCaseError> {
    let company_id = actor.company_id();
    let found = link_suggestions(
        deps.finance.as_ref(),
        deps.invoices.as_ref(),
        actor,
        queries,
    )
    .await?;
    let notes: Vec<Uuid> = found
        .keys()
        .filter_map(|index| note_of(asked.get(*index)?))
        .collect();
    let unlinked = deps.invoices.unlinked(company_id, &notes).await?;
    let mut suggestions: HashMap<Uuid, OperationRef> = HashMap::new();
    for (index, operation) in found {
        let Some(row) = asked.get(index) else {
            continue;
        };
        let linkable = match note_of(row) {
            Some(note) => {
                unlinked.contains(&note)
                    && deps
                        .finance
                        .title_by_fiscal_invoice(company_id, note)
                        .await?
                        .is_none()
                    && holding_purchase(deps.finance.as_ref(), company_id, note, None)
                        .await?
                        .is_none()
            }
            None => true,
        };
        if linkable {
            suggestions.insert(row.id, operation);
        }
    }
    let given: Vec<Uuid> = suggestions.values().map(|operation| operation.id).collect();
    suggestions.retain(|_, operation| given.iter().filter(|id| **id == operation.id).count() == 1);
    Ok(suggestions)
}

pub async fn enrich(
    deps: &ImportDeps,
    actor: &Actor,
    rows: &[ImportRow],
    company_documents: &[Document],
) -> Result<Enrichment, UseCaseError> {
    let company_id = actor.company_id();
    let visibility = visibility(actor);
    let counterparts: Vec<(Uuid, CounterpartFacts, CompanyRole)> = rows
        .iter()
        .filter(|row| row.is_listed())
        .filter_map(|row| {
            counterpart_of(row, company_documents).map(|(facts, role)| (row.id, facts, role))
        })
        .collect();
    let mut documents: Vec<Document> = counterparts
        .iter()
        .filter_map(|(_, facts, _)| Document::new(&facts.document).ok())
        .collect();
    documents.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    documents.dedup();
    let mut partners: HashMap<String, PartnerRef> = HashMap::new();
    if !documents.is_empty() {
        for partner in deps.partners.by_documents(company_id, &documents).await? {
            let key = partner.document.as_str().to_string();
            let keep = match partners.get(&key) {
                Some(current) => current.removed && !partner.removed,
                None => true,
            };
            if keep {
                partners.insert(key, partner);
            }
        }
    }

    let mut queries = Vec::new();
    let mut asked = Vec::new();
    for (row_id, facts, role) in &counterparts {
        let Some(row) = rows.iter().find(|row| row.id == *row_id) else {
            continue;
        };
        let Some(partner) = partners
            .get(&facts.document)
            .filter(|partner| !partner.removed)
        else {
            continue;
        };
        let Some((total, issued_on)) = total_of(row) else {
            continue;
        };
        if row.invoice_id.is_none() && row.status != RowStatus::Analysed {
            continue;
        }
        queries.push(MatchQuery {
            partner_id: partner.id,
            total,
            role: *role,
            issued_on,
        });
        asked.push(row);
    }
    let suggestions = or_nothing(company_id, suggestions(deps, actor, &asked, &queries)).await;

    let new_keys: Vec<AccessKey> = rows
        .iter()
        .filter(|row| row.is_listed() && row.media == ImportMedia::Xml)
        .filter(|row| {
            row.analysis.existing.is_none()
                && (matches!(
                    row.result_code,
                    Some(ResultCode::New | ResultCode::SignatureNotVerified)
                ) || row.status == RowStatus::Imported)
        })
        .filter_map(|row| row.access_key.clone())
        .collect();
    let mut attached = HashMap::new();
    if !new_keys.is_empty() {
        for document in deps.documents.by_access_key(company_id, &new_keys).await? {
            attached
                .entry(document.access_key.as_str().to_string())
                .or_insert_with(Vec::new)
                .extend(document.titles);
        }
    }
    Ok(Enrichment {
        partners,
        suggestions,
        attached,
        titles_visible: visibility.titles,
        payroll_visible: visibility.payroll,
    })
}

struct Attachment {
    visible: Vec<Value>,
    hidden: usize,
    description: Option<String>,
}

fn attachment(row: &ImportRow, enrichment: &Enrichment) -> Attachment {
    let titles = row
        .access_key
        .as_ref()
        .and_then(|key| enrichment.attached.get(key.as_str()))
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut visible = Vec::new();
    let mut hidden = 0;
    let mut descriptions = Vec::new();
    for title in titles {
        let allowed = enrichment.titles_visible && (!title.payroll || enrichment.payroll_visible);
        if allowed {
            visible.push(json!({ "title_id": title.id, "description": title.description }));
            descriptions.push(title.description.clone());
        } else {
            hidden += 1;
        }
    }
    let description = match descriptions.as_slice() {
        [] => None,
        [one] => Some(format!("da conta {one}")),
        many => Some(format!("de {} contas", many.len())),
    };
    Attachment {
        visible,
        hidden,
        description,
    }
}

pub fn shown_code(row: &ImportRow, enrichment: &Enrichment) -> Option<&'static str> {
    let code = row.result_code?;
    let attached = attachment(row, enrichment);
    let is_attached = !attached.visible.is_empty() || attached.hidden > 0;
    Some(match code {
        ResultCode::New if is_attached => "new_attached",
        other => other.as_str(),
    })
}

fn message(row: &ImportRow, enrichment: &Enrichment) -> Option<String> {
    let code = row.result_code?;
    let attached = attachment(row, enrichment);
    let is_attached = !attached.visible.is_empty() || attached.hidden > 0;
    if row.status == RowStatus::Imported && is_attached {
        return Some(match &attached.description {
            Some(description) => format!("Importada; já era anexo {description}."),
            None => IMPORTED_ATTACHED_HIDDEN.to_string(),
        });
    }
    Some(match code {
        ResultCode::SignatureNotVerified => signature_message(
            row.analysis
                .signature_problem
                .as_deref()
                .or(row.analysis.signature.as_deref())
                .unwrap_or_default(),
        )
        .to_string(),
        ResultCode::AlreadyImported
            if row
                .analysis
                .existing
                .is_some_and(|existing| existing.issued_by_system) =>
        {
            ISSUED_BY_SYSTEM.to_string()
        }
        ResultCode::AlreadyImported if row.analysis.second_upgrade => SECOND_UPGRADE.to_string(),
        ResultCode::ZipInvalid if row.analysis.failed_here => ZIP_NOT_OPENED.to_string(),
        ResultCode::New if is_attached => match &attached.description {
            Some(description) => format!("Já é anexo {description}."),
            None => ATTACHED_HIDDEN.to_string(),
        },
        other => other.message().to_string(),
    })
}

pub fn row_json(row: &ImportRow, enrichment: &Enrichment, company_documents: &[Document]) -> Value {
    let analysis = &row.analysis;
    let counterpart = counterpart_of(row, company_documents);
    let partner = counterpart
        .as_ref()
        .and_then(|(facts, _)| enrichment.partners.get(&facts.document));
    let draft = match (&counterpart, partner) {
        (Some((facts, _)), None) => Some(json!({
            "name": facts.name,
            "document": facts.document,
            "types": facts.types,
            "state_registration": facts.state_registration,
            "address": facts.address,
            "phone": facts.phone,
        })),
        _ => None,
    };
    let attached = attachment(row, enrichment);
    let suggestion = enrichment.suggestions.get(&row.id);
    json!({
        "id": row.id,
        "parent_file_id": row.parent_file_id,
        "media": row.media.as_str(),
        "original_name": row.original_name,
        "size_bytes": row.size_bytes,
        "status": row.status.as_str(),
        "result_code": shown_code(row, enrichment),
        "message": message(row, enrichment),
        "note": analysis.note.as_ref().map(|note| json!({
            "access_key": note.access_key,
            "number": note.number,
            "series": note.series,
            "issued_on": note.issued_on,
            "total": note.total,
            "issuer": note.issuer,
            "recipient": note.recipient,
            "company_role": note.company_role,
        })),
        "access_key": row.access_key.as_ref().map(AccessKey::as_str),
        "signature": analysis.signature,
        "signature_verified": analysis.signature.as_deref().map(is_verified),
        "signature_problem": analysis.signature_problem,
        "protocol": analysis.protocol,
        "duplicatas": analysis.duplicatas,
        "has_duplicatas": analysis.duplicatas.as_ref().map(|duplicatas| duplicatas.state == "read" && duplicatas.count > 0),
        "source": row.source(),
        "partner": partner.map(|partner| json!({ "id": partner.id, "name": partner.name, "removed": partner.removed })),
        "partner_draft": draft,
        "existing": analysis.existing,
        "attached_to": attached.visible,
        "attached_hidden": attached.hidden,
        "link_suggestion": suggestion.map(|operation| json!({
            "kind": operation.kind.as_str(),
            "id": operation.id,
            "label": operation.label,
            "date": operation.date,
        })),
        "paired_with": row.paired_with,
        "duplicate_of": row.duplicate_of,
        "fields": analysis.fields,
        "invoice_id": row.invoice_id,
    })
}

pub fn counts(rows: &[ImportRow], enrichment: &Enrichment) -> Value {
    let listed: Vec<&ImportRow> = rows.iter().filter(|row| row.is_listed()).collect();
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for key in [
        "total",
        "expanding",
        "new",
        "new_attached",
        "pdf_ready",
        "pdf_with_xml",
        "duplicate_in_batch",
        "already_imported",
        "removed",
        "upgrade_available",
        "pdf_pending",
        "signature_not_verified",
        "refused",
        "needs_decision",
        "imported",
        "restored",
        "upgraded",
        "skipped",
    ] {
        counts.insert(key, 0);
    }
    let mut bump = |key: &'static str| {
        if let Some(count) = counts.get_mut(key) {
            *count += 1;
        }
    };
    for row in &listed {
        if row.media == ImportMedia::Zip && row.status == RowStatus::Expanded {
            continue;
        }
        bump("total");
        match row.status {
            RowStatus::Expanding => bump("expanding"),
            RowStatus::Refused => bump("refused"),
            RowStatus::Imported => bump("imported"),
            RowStatus::Restored => bump("restored"),
            RowStatus::Upgraded => bump("upgraded"),
            RowStatus::Skipped => bump("skipped"),
            RowStatus::AlreadyImported => bump("already_imported"),
            RowStatus::Analysed => {
                if let Some(code) = shown_code(row, enrichment)
                    && let Some(key) = [
                        "new",
                        "new_attached",
                        "pdf_ready",
                        "pdf_with_xml",
                        "duplicate_in_batch",
                        "already_imported",
                        "removed",
                        "upgrade_available",
                        "pdf_pending",
                        "signature_not_verified",
                    ]
                    .into_iter()
                    .find(|key| *key == code)
                {
                    bump(key);
                }
                let unverified = row.media == ImportMedia::Xml
                    && row
                        .analysis
                        .signature
                        .as_deref()
                        .is_some_and(|signature| !is_verified(signature));
                if row.result_code.is_some_and(ResultCode::needs_decision) || unverified {
                    bump("needs_decision");
                }
            }
            _ => {}
        }
    }
    json!(counts)
}

pub fn batch_json(batch: &ImportBatch) -> Value {
    json!({
        "id": batch.id,
        "status": batch.status.as_str(),
        "source": batch.source(),
        "created_at": batch.created_at,
        "expires_at": batch.expires_at,
        "confirmed_at": batch.confirmed_at,
    })
}

pub fn full_json(
    batch: &ImportBatch,
    rows: &[ImportRow],
    page_rows: &[ImportRow],
    enrichment: &Enrichment,
    company_documents: &[Document],
) -> Value {
    let mut body = batch_json(batch);
    let listed = rows.iter().filter(|row| row.counts_as_file()).count();
    let analysed = rows
        .iter()
        .filter(|row| row.counts_as_file() && row.status != RowStatus::Expanding)
        .count();
    body["progress"] = json!({ "total": listed, "analysed": analysed });
    body["counts"] = counts(rows, enrichment);
    body["analysis_sha256"] = json!(analysis_sha256(rows));
    body["files"] = Value::Array(
        page_rows
            .iter()
            .map(|row| row_json(row, enrichment, company_documents))
            .collect(),
    );
    body
}
