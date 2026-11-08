use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentRecord, Removal, position_of,
};
use crate::enterprise::value_objects::contract_attachment_kind::ContractAttachmentKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::infra::database::corrupt;

const CSV: &str = "financeiro/anexos_dos_contratos.csv";
const FOLDER: &str = "financeiro/contratos-assinados";
const ID_PREFIX: usize = 8;
pub const FILES_PER_PAGE: usize = 100;

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    contract_id: Uuid,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    original_name: Option<String>,
    contract_kind: String,
    contract_number: Option<String>,
    contract_removed: bool,
}

pub struct ExportedAttachment {
    attachment: ContractAttachment,
    contract_kind: ContractKind,
    contract_number: Option<String>,
    path: Option<String>,
}

fn kind_folder(kind: ContractKind) -> &'static str {
    match kind {
        ContractKind::Purchase => "compra",
        ContractKind::Sale => "venda",
    }
}

fn kind_label(kind: ContractKind) -> &'static str {
    match kind {
        ContractKind::Purchase => "Compra",
        ContractKind::Sale => "Venda",
    }
}

fn attachment_label(kind: ContractAttachmentKind) -> &'static str {
    match kind {
        ContractAttachmentKind::Document => "PDF",
        ContractAttachmentKind::Photo => "Foto",
    }
}

pub async fn attachments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ExportedAttachment>, RepositoryError> {
    let rows: Vec<AttachmentRow> = sqlx::query_as(
        "SELECT a.id, a.company_id, a.contract_id, a.kind, a.content_type, a.size_bytes,
                a.sha256, a.uploaded_by, a.uploaded_at, a.removed_by, a.removed_at, a.original_name,
                c.kind AS contract_kind, c.number AS contract_number,
                c.deleted_at IS NOT NULL AS contract_removed
         FROM finance.contract_attachments a
         JOIN finance.contracts c ON c.id = a.contract_id
         WHERE a.company_id = $1 AND c.company_id = $1
         ORDER BY a.uploaded_at, a.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut exported = Vec::with_capacity(rows.len());
    let mut kept = Vec::new();
    for row in rows {
        let attachment = ContractAttachment::restore(ContractAttachmentRecord {
            id: row.id,
            company_id: row.company_id,
            contract_id: row.contract_id,
            kind: row.kind.parse().map_err(corrupt)?,
            content_type: row.content_type,
            size_bytes: row.size_bytes,
            sha256: row.sha256,
            uploaded_by: row.uploaded_by,
            uploaded_at: row.uploaded_at,
            removal: row
                .removed_by
                .zip(row.removed_at)
                .map(|(removed_by, removed_at)| Removal {
                    removed_by,
                    removed_at,
                }),
            original_name: row.original_name,
        })
        .map_err(corrupt)?;
        if !attachment.is_removed() && !row.contract_removed {
            kept.push(exported.len());
        }
        exported.push(ExportedAttachment {
            attachment,
            contract_kind: row.contract_kind.parse().map_err(corrupt)?,
            contract_number: row.contract_number,
            path: None,
        });
    }
    let paths = paths(&exported, &kept);
    for (index, path) in kept.into_iter().zip(paths) {
        exported[index].path = Some(path);
    }
    Ok(exported)
}

fn paths(exported: &[ExportedAttachment], kept: &[usize]) -> Vec<String> {
    let mut of_contract: HashMap<Uuid, Vec<ContractAttachment>> = HashMap::new();
    for item in exported {
        of_contract
            .entry(item.attachment.contract_id())
            .or_default()
            .push(item.attachment.clone());
    }
    let named: Vec<(String, &ExportedAttachment)> = kept
        .iter()
        .map(|index| {
            let item = &exported[*index];
            let number = item
                .contract_number
                .as_deref()
                .and_then(|number| ContractNumber::new(number).ok());
            let siblings = of_contract
                .get(&item.attachment.contract_id())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let name = item
                .attachment
                .file_name(number.as_ref(), position_of(siblings, item.attachment.id()));
            (
                format!("{FOLDER}/{}/{name}", kind_folder(item.contract_kind)),
                item,
            )
        })
        .collect();
    let mut owners: HashMap<String, HashSet<Uuid>> = HashMap::new();
    for (path, item) in &named {
        owners
            .entry(path.to_lowercase())
            .or_default()
            .insert(item.attachment.contract_id());
    }
    named
        .into_iter()
        .map(|(path, item)| {
            if owners
                .get(&path.to_lowercase())
                .is_some_and(|ids| ids.len() > 1)
            {
                let contract_id = item.attachment.contract_id().to_string();
                let (stem, extension) = path.rsplit_once('.').unwrap_or((path.as_str(), ""));
                format!("{stem}-{}.{extension}", &contract_id[..ID_PREFIX])
            } else {
                path
            }
        })
        .collect()
}

pub fn csv(exported: &[ExportedAttachment]) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Tipo do contrato",
        "Número do contrato",
        "Caminho no arquivo",
        "Tipo",
        "Formato",
        "Tamanho em bytes",
        "SHA-256",
        "Enviado por",
        "Enviado em",
        "Removido por",
        "Removido em",
        "Nome original",
    ]);
    for item in exported {
        let attachment = &item.attachment;
        let removal = attachment.removal();
        csv.row([
            CsvField::uuid(attachment.id()),
            CsvField::uuid(attachment.contract_id()),
            CsvField::text(kind_label(item.contract_kind)),
            item.contract_number
                .as_deref()
                .map(CsvField::text)
                .unwrap_or_default(),
            item.path.as_deref().map(CsvField::text).unwrap_or_default(),
            CsvField::text(attachment_label(attachment.kind())),
            CsvField::text(attachment.content_type()),
            CsvField::integer(attachment.size_bytes()),
            CsvField::text(attachment.sha256()),
            CsvField::uuid(attachment.uploaded_by()),
            CsvField::date_time(attachment.uploaded_at()),
            removal
                .map(|removal| CsvField::uuid(removal.removed_by))
                .unwrap_or_default(),
            removal
                .map(|removal| CsvField::date_time(removal.removed_at))
                .unwrap_or_default(),
            attachment
                .original_name()
                .map(|name| CsvField::text(name.as_str()))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(CSV).map_err(corrupt)
}

/// The stored files: `(path, key)` for every attachment kept.
pub fn files(exported: &[ExportedAttachment]) -> Vec<(String, String)> {
    exported
        .iter()
        .filter_map(|item| {
            item.path
                .as_deref()
                .map(|path| (path.to_string(), item.attachment.key()))
        })
        .collect()
}

/// One page of stored files, contract and partner contract attachments and documents together, in path order.
pub fn files_page(
    mut files: Vec<(String, String)>,
    page: usize,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    files.sort();
    let start = page.saturating_mul(FILES_PER_PAGE);
    let entries = files
        .iter()
        .skip(start)
        .take(FILES_PER_PAGE)
        .map(|(path, key)| ExportEntry::stored(path.as_str(), key.as_str()).map_err(corrupt))
        .collect::<Result<_, _>>()?;
    Ok((entries, files.len() > start.saturating_add(FILES_PER_PAGE)))
}

pub fn has_files(exported: &[ExportedAttachment]) -> bool {
    exported.iter().any(|item| item.path.is_some())
}
