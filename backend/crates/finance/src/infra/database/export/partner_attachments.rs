use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::contract_attachment::{
    ContractAttachment, ContractAttachmentRecord, Removal,
};
use crate::enterprise::entities::partner_contract_attachment::{
    PartnerContractAttachment, position_of,
};
use crate::enterprise::value_objects::contract_attachment_kind::ContractAttachmentKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::infra::database::corrupt;

const CSV: &str = "financeiro/anexos_dos_contratos_de_socios.csv";
const FOLDER: &str = "financeiro/contratos-de-socios";
const KIND_LABEL: &str = "Sócio";
const ID_PREFIX: usize = 8;

#[derive(sqlx::FromRow)]
struct AttachmentRow {
    id: Uuid,
    company_id: Uuid,
    partner_contract_id: Uuid,
    withdrawal_id: Option<Uuid>,
    kind: String,
    content_type: String,
    size_bytes: i64,
    sha256: String,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    contract_number: String,
    contract_removed: bool,
}

pub struct ExportedPartnerAttachment {
    attachment: PartnerContractAttachment,
    contract_number: String,
    path: Option<String>,
}

fn attachment_label(kind: ContractAttachmentKind) -> &'static str {
    match kind {
        ContractAttachmentKind::Document => "PDF",
        ContractAttachmentKind::Photo => "Foto",
    }
}

/// Every attachment of the company's partner contracts, removed ones included; only those not
/// removed, of a contract not removed, get a file in the .zip.
pub async fn attachments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ExportedPartnerAttachment>, RepositoryError> {
    let rows: Vec<AttachmentRow> = sqlx::query_as(
        "SELECT a.id, a.company_id, a.partner_contract_id, a.withdrawal_id, a.kind,
                a.content_type, a.size_bytes, a.sha256, a.uploaded_by, a.uploaded_at,
                a.removed_by, a.removed_at, c.number AS contract_number,
                c.removed_at IS NOT NULL AS contract_removed
         FROM finance.partner_contract_attachments a
         JOIN finance.partner_contracts c ON c.id = a.partner_contract_id
         WHERE a.company_id = $1 AND c.company_id = $1
         ORDER BY a.uploaded_at, a.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut exported = Vec::with_capacity(rows.len());
    let mut kept = Vec::new();
    for row in rows {
        let file = ContractAttachment::restore(ContractAttachmentRecord {
            id: row.id,
            company_id: row.company_id,
            contract_id: row.partner_contract_id,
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
            original_name: None,
        })
        .map_err(corrupt)?;
        let attachment = PartnerContractAttachment::new(file, row.withdrawal_id);
        if !attachment.is_removed() && !row.contract_removed {
            kept.push(exported.len());
        }
        exported.push(ExportedPartnerAttachment {
            attachment,
            contract_number: row.contract_number,
            path: None,
        });
    }
    let paths = paths(&exported, &kept)?;
    for (index, path) in kept.into_iter().zip(paths) {
        exported[index].path = Some(path);
    }
    Ok(exported)
}

fn paths(
    exported: &[ExportedPartnerAttachment],
    kept: &[usize],
) -> Result<Vec<String>, RepositoryError> {
    let mut of_contract: HashMap<Uuid, Vec<PartnerContractAttachment>> = HashMap::new();
    for item in exported {
        of_contract
            .entry(item.attachment.partner_contract_id())
            .or_default()
            .push(item.attachment.clone());
    }
    let mut named: Vec<(String, &ExportedPartnerAttachment)> = Vec::with_capacity(kept.len());
    for index in kept {
        let item = &exported[*index];
        let number = ContractNumber::new(&item.contract_number).map_err(corrupt)?;
        let siblings = of_contract
            .get(&item.attachment.partner_contract_id())
            .map(Vec::as_slice)
            .unwrap_or_default();
        let name = item
            .attachment
            .file_name(&number, position_of(siblings, item.attachment.id()));
        named.push((format!("{FOLDER}/{name}"), item));
    }
    let mut owners: HashMap<String, HashSet<Uuid>> = HashMap::new();
    for (path, item) in &named {
        owners
            .entry(path.to_lowercase())
            .or_default()
            .insert(item.attachment.partner_contract_id());
    }
    Ok(named
        .into_iter()
        .map(|(path, item)| {
            if owners
                .get(&path.to_lowercase())
                .is_some_and(|ids| ids.len() > 1)
            {
                let contract_id = item.attachment.partner_contract_id().to_string();
                let (stem, extension) = path.rsplit_once('.').unwrap_or((path.as_str(), ""));
                format!("{stem}-{}.{extension}", &contract_id[..ID_PREFIX])
            } else {
                path
            }
        })
        .collect())
}

pub fn csv(exported: &[ExportedPartnerAttachment]) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Tipo do contrato",
        "Número do contrato",
        "Id da carga",
        "Caminho no arquivo",
        "Tipo",
        "Formato",
        "Tamanho em bytes",
        "SHA-256",
        "Enviado por",
        "Enviado em",
        "Removido por",
        "Removido em",
    ]);
    for item in exported {
        let attachment = &item.attachment;
        let file = attachment.file();
        let removal = attachment.removal();
        csv.row([
            CsvField::uuid(attachment.id()),
            CsvField::uuid(attachment.partner_contract_id()),
            CsvField::text(KIND_LABEL),
            CsvField::text(&item.contract_number),
            attachment
                .withdrawal_id()
                .map(CsvField::uuid)
                .unwrap_or_default(),
            item.path.as_deref().map(CsvField::text).unwrap_or_default(),
            CsvField::text(attachment_label(file.kind())),
            CsvField::text(file.content_type()),
            CsvField::integer(file.size_bytes()),
            CsvField::text(file.sha256()),
            CsvField::uuid(file.uploaded_by()),
            CsvField::date_time(file.uploaded_at()),
            removal
                .map(|removal| CsvField::uuid(removal.removed_by))
                .unwrap_or_default(),
            removal
                .map(|removal| CsvField::date_time(removal.removed_at))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(CSV).map_err(corrupt)
}

/// `(path in the .zip, bucket key)` of the attachments that keep a file.
pub fn files(exported: &[ExportedPartnerAttachment]) -> Vec<(String, String)> {
    exported
        .iter()
        .filter_map(|item| {
            item.path
                .clone()
                .map(|path| (path, item.attachment.file().key()))
        })
        .collect()
}

pub fn has_files(exported: &[ExportedPartnerAttachment]) -> bool {
    exported.iter().any(|item| item.path.is_some())
}
