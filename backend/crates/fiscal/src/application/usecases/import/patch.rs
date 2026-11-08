use std::sync::Arc;

use chrono::{NaiveDate, Utc};
use serde_json::Value;
use shared_kernel::nfe::AccessKey;
use shared_kernel::value_objects::capped_money;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::analysis::{existing_of, target};
use super::view::{enrich, row_json};
use super::{ENTITY, FILE_ENTITY, ImportDeps, closed, company_documents, in_progress, own_batch};
use crate::application::repositories::traits::import_repository::BatchChanges;
use crate::application::usecases::invalid;
use crate::application::usecases::invoice::attach::{TypedFields, typed_data};
use crate::enterprise::entities::invoice_import::{PdfFields, place_pdf};
use crate::enterprise::value_objects::import::{ImportMedia, ImportStatus};

pub const NOT_MODEL_55: &str = "Importe aqui só NF-e (modelo 55).";

#[derive(Default)]
pub struct PdfFieldsInput {
    pub access_key: Option<String>,
    pub number: Option<String>,
    pub series: Option<String>,
    pub issuer_document: Option<String>,
    pub issuer_name: Option<String>,
    pub recipient_document: Option<String>,
    pub issued_on: Option<NaiveDate>,
    pub total: Option<i64>,
}

impl PdfFieldsInput {
    fn key_only(&self) -> bool {
        self.number.is_none()
            && self.series.is_none()
            && self.issuer_document.is_none()
            && self.issuer_name.is_none()
            && self.recipient_document.is_none()
            && self.issued_on.is_none()
            && self.total.is_none()
    }
}

pub struct PatchImportFileRequest {
    pub id: Uuid,
    pub file_id: Uuid,
    pub fields: PdfFieldsInput,
}

pub struct PatchImportFileUseCase {
    deps: Arc<ImportDeps>,
}

fn key_error(error: DomainError) -> UseCaseError {
    match error {
        DomainError::Invalid { message, .. } => invalid("fields.access_key", &message),
        other => UseCaseError::Domain(other),
    }
}

pub fn parse_key(text: &str) -> Result<AccessKey, UseCaseError> {
    let key = AccessKey::new(text).map_err(key_error)?;
    if key.model() != 55 {
        return Err(invalid("fields.access_key", NOT_MODEL_55));
    }
    Ok(key)
}

fn renamed(error: DomainError) -> UseCaseError {
    match error {
        DomainError::Invalid { field, message } => UseCaseError::Domain(DomainError::Invalid {
            field: match field {
                "number" => "fields.number",
                "issuer_name" => "fields.issuer_name",
                "issuer_document" => "fields.issuer_document",
                "recipient_document" => "fields.recipient_document",
                "issued_on" => "fields.issued_on",
                "total" => "fields.total",
                other => other,
            },
            message,
        }),
        other => UseCaseError::Domain(other),
    }
}

pub fn checked_fields(
    input: PdfFieldsInput,
    key: Option<&AccessKey>,
) -> Result<PdfFields, UseCaseError> {
    input
        .total
        .map(|total| capped_money("fields.total", total))
        .transpose()?;
    let data = typed_data(TypedFields {
        kind: Some(if key.is_some() { "nfe" } else { "other" }.to_string()),
        access_key: key.map(|key| key.as_str().to_string()),
        number: input.number,
        series: input.series.filter(|series| !series.trim().is_empty()),
        issuer_name: input.issuer_name,
        issuer_document: input.issuer_document,
        recipient_document: input.recipient_document,
        issued_on: input.issued_on,
        total: input.total,
    })
    .map_err(renamed)?;
    Ok(PdfFields {
        access_key: key.map(|key| key.as_str().to_string()),
        number: data.number,
        series: data.series,
        issuer_document: data.issuer_document.as_str().to_string(),
        issuer_name: data.issuer_name,
        recipient_document: data
            .recipient_document
            .map(|document| document.as_str().to_string()),
        issued_on: data.issued_on,
        total: data.total,
    })
}

impl PatchImportFileUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PatchImportFileRequest,
    ) -> Result<Value, UseCaseError> {
        let batch = own_batch(&self.deps, actor, request.id).await?;
        if !batch.accepts_changes(Utc::now()) {
            return Err(match batch.status {
                ImportStatus::Confirming => in_progress(),
                _ => closed(),
            });
        }
        let key = request
            .fields
            .access_key
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(parse_key)
            .transpose()?;
        let fields = if request.fields.key_only() {
            if key.is_none() {
                return Err(invalid(
                    "fields.access_key",
                    "Informe a chave de acesso ou os dados da nota.",
                ));
            }
            None
        } else {
            Some(checked_fields(request.fields, key.as_ref())?)
        };
        let existing = match &key {
            Some(key) => {
                let notes = self
                    .deps
                    .imports
                    .notes_by_keys(actor.company_id(), std::slice::from_ref(key))
                    .await?;
                target(&notes).map(existing_of)
            }
            None => None,
        };
        let file_id = request.file_id;
        let changes = self
            .deps
            .imports
            .change(
                actor.company_id(),
                batch.id,
                Box::new(move |locked, rows| {
                    if !locked.accepts_changes(Utc::now()) {
                        return Err(match locked.status {
                            ImportStatus::Confirming => in_progress(),
                            _ => closed(),
                        });
                    }
                    let index = rows
                        .iter()
                        .position(|row| row.id == file_id && row.is_listed())
                        .ok_or(UseCaseError::NotFound(FILE_ENTITY))?;
                    if rows[index].media != ImportMedia::Pdf {
                        return Err(invalid(
                            "fields",
                            "Só os dados de um PDF podem ser informados.",
                        ));
                    }
                    let mut row = rows[index].clone();
                    row.access_key = key.or(row.access_key);
                    if fields.is_some() {
                        row.analysis.fields = fields;
                    }
                    place_pdf(rows, &mut row, existing);
                    Ok(BatchChanges {
                        updates: vec![row.clone()],
                        found: Some(row),
                        ..BatchChanges::default()
                    })
                }),
            )
            .await?;
        let row = changes.found.ok_or(UseCaseError::NotFound(ENTITY))?;
        let documents = company_documents(&self.deps, actor.company_id()).await?;
        let enrichment = enrich(&self.deps, actor, std::slice::from_ref(&row), &documents).await?;
        Ok(row_json(&row, &enrichment, &documents))
    }
}
