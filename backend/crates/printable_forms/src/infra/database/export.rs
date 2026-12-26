use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::text::normalize_for_search;
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::ports::member_names::MemberNames;
use crate::application::ports::pdf_store::pdf_key;
use crate::application::usecases::image::image_keys;

const ISSUED_CSV: &str = "formularios/emitidos.csv";
const IMAGES_CSV: &str = "formularios/imagens.csv";
const IMAGES_FOLDER: &str = "formularios/imagens";
const TEMPLATES_FOLDER: &str = "formularios/modelos";
const ISSUED_FOLDER: &str = "formularios/emitidos";
const TABLES_PAGE: u32 = 1;
const FILES_PER_PAGE: i64 = 500;

#[derive(Debug)]
struct Snapshot {
    forms: Vec<Uuid>,
    images: Vec<Uuid>,
    folders: HashMap<Uuid, String>,
}

type Snapshots = HashMap<Uuid, Arc<Snapshot>>;

static SNAPSHOTS: LazyLock<Mutex<Snapshots>> = LazyLock::new(Mutex::default);

fn snapshots() -> MutexGuard<'static, Snapshots> {
    SNAPSHOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn take_snapshot(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Arc<Snapshot>, RepositoryError> {
    let folders = folders(&mut *conn, company_id).await?;
    let forms: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM printable_forms.issued_forms WHERE company_id = $1 ORDER BY issued_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let images: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM printable_forms.logos WHERE company_id = $1 ORDER BY uploaded_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let snapshot = Arc::new(Snapshot {
        forms,
        images,
        folders,
    });
    snapshots().insert(company_id, snapshot.clone());
    Ok(snapshot)
}

fn corrupt(error: DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

fn slug(text: &str, fallback: &str) -> String {
    let slug = normalize_for_search(text).replace(' ', "-");
    if slug.is_empty() {
        fallback.to_string()
    } else {
        slug
    }
}

fn template_folder(name: &str, id: Uuid) -> String {
    let simple = id.simple().to_string();
    format!("{}-{}", slug(name, "modelo"), &simple[simple.len() - 12..])
}

fn pdf_path(folder: &str, template_name: &str, number: i64) -> String {
    format!(
        "{ISSUED_FOLDER}/{folder}/{}-{number:04}.pdf",
        slug(template_name, "documento")
    )
}

fn image_path(name: &str, id: Uuid, media_type: &str) -> String {
    let simple = id.simple().to_string();
    let extension = if media_type == "image/png" {
        "png"
    } else {
        "jpg"
    };
    format!(
        "{IMAGES_FOLDER}/{}-{}.{extension}",
        slug(name, "imagem"),
        &simple[simple.len() - 12..]
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn kind_word(kind: &str) -> &'static str {
    match kind {
        "document" => "documento",
        _ => "ficha",
    }
}

fn source_word(source: Option<&str>) -> &'static str {
    match source {
        Some("none") => "nenhum",
        Some("partner") => "parceiro",
        Some("purchase_contract") => "contrato_compra",
        Some("sale_contract") => "contrato_venda",
        Some("purchase") => "compra",
        _ => "",
    }
}

pub async fn export_company_page(
    pool: &PgPool,
    members: &dyn MemberNames,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match page.checked_sub(TABLES_PAGE + 1) {
        Some(index) => stored_files(pool, company_id, i64::from(index)).await,
        None if page == TABLES_PAGE => tables(pool, members, company_id).await,
        None => Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        })),
    }
}

async fn snapshot(pool: &PgPool) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn folders(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<HashMap<Uuid, String>, RepositoryError> {
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, name FROM printable_forms.templates WHERE company_id = $1")
            .bind(company_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name)| (id, template_folder(&name, id)))
        .collect())
}

async fn tables(
    pool: &PgPool,
    members: &dyn MemberNames,
    company_id: Uuid,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let taken = take_snapshot(&mut tx, company_id).await?;
    let mut files = vec![issued_csv(&mut tx, members, company_id, &taken.folders).await?];
    files.extend(versions(&mut tx, company_id, &taken.folders).await?);
    files.push(images_csv(&mut tx, members, company_id).await?);
    tx.commit().await?;
    let has_files = !(taken.forms.is_empty() && taken.images.is_empty());
    if !has_files {
        snapshots().remove(&company_id);
    }
    Ok((files, has_files))
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    template_id: Uuid,
    number: i32,
    status: String,
    definition: Value,
}

async fn versions(
    conn: &mut PgConnection,
    company_id: Uuid,
    folders: &HashMap<Uuid, String>,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let rows: Vec<VersionRow> = sqlx::query_as(
        "SELECT template_id, number, status, definition FROM printable_forms.template_versions
         WHERE company_id = $1 ORDER BY template_id, number",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .filter_map(|row| {
            folders.get(&row.template_id).map(|folder| {
                let file = if row.status == "draft" {
                    "rascunho.json".to_string()
                } else {
                    format!("v{}.json", row.number)
                };
                let bytes = serde_json::to_vec_pretty(&row.definition)
                    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
                ExportEntry::new(format!("{TEMPLATES_FOLDER}/{folder}/{file}"), bytes)
                    .map_err(corrupt)
            })
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct IssuedRow {
    id: Uuid,
    template_id: Uuid,
    template_name: String,
    template_version: i32,
    number: i64,
    issued_at: DateTime<Utc>,
    issued_by: Uuid,
    duplicated_from_id: Option<Uuid>,
    duplicated_from_number: Option<i64>,
    field_values: Value,
    kind: String,
    data_source: Option<String>,
    record_id: Option<Uuid>,
}

async fn issued_csv(
    conn: &mut PgConnection,
    members: &dyn MemberNames,
    company_id: Uuid,
    folders: &HashMap<Uuid, String>,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "id",
        "modelo_id",
        "modelo",
        "versao",
        "numero",
        "emitido_em",
        "emitido_por_id",
        "emitido_por",
        "duplicado_de_id",
        "duplicado_de_numero",
        "arquivo",
        "valores",
        "tipo",
        "dados",
        "registro_id",
    ]);
    let mut offset = 0_i64;
    loop {
        let rows: Vec<IssuedRow> = sqlx::query_as(
            "SELECT f.id, f.template_id, f.template_name, f.template_version, f.number,
                    f.issued_at, f.issued_by, f.duplicated_from_id,
                    d.number AS duplicated_from_number, f.field_values, f.kind, f.data_source,
                    f.record_id
             FROM printable_forms.issued_forms f
             LEFT JOIN printable_forms.issued_forms d
               ON d.company_id = f.company_id AND d.id = f.duplicated_from_id
             WHERE f.company_id = $1
             ORDER BY f.issued_at, f.id
             LIMIT 1000 OFFSET $2",
        )
        .bind(company_id)
        .bind(offset)
        .fetch_all(&mut *conn)
        .await?;
        let fetched = rows.len() as i64;
        let mut issuers: Vec<Uuid> = rows.iter().map(|row| row.issued_by).collect();
        issuers.sort_unstable();
        issuers.dedup();
        let names = members
            .names(company_id, &issuers)
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        for row in rows {
            let issuer = names.get(&row.issued_by).cloned().unwrap_or_default();
            let file = folders
                .get(&row.template_id)
                .map(|folder| pdf_path(folder, &row.template_name, row.number))
                .unwrap_or_default();
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.template_id),
                CsvField::text(row.template_name),
                CsvField::integer(row.template_version.into()),
                CsvField::integer(row.number),
                CsvField::date_time_seconds(row.issued_at),
                CsvField::uuid(row.issued_by),
                CsvField::text(issuer),
                row.duplicated_from_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.duplicated_from_number
                    .map(CsvField::integer)
                    .unwrap_or_default(),
                CsvField::text(file),
                CsvField::text(row.field_values.to_string()),
                CsvField::text(kind_word(&row.kind)),
                CsvField::text(source_word(row.data_source.as_deref())),
                row.record_id.map(CsvField::uuid).unwrap_or_default(),
            ]);
        }
        if fetched < 1000 {
            break;
        }
        offset += fetched;
    }
    csv.finish(ISSUED_CSV).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct FileRow {
    template_id: Uuid,
    template_name: String,
    number: i64,
    file_id: Uuid,
    file_sha256: Vec<u8>,
    file_size: i32,
}

async fn stored_files(
    pool: &PgPool,
    company_id: Uuid,
    index: i64,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let cached = snapshots().get(&company_id).cloned();
    let taken = match cached {
        Some(taken) => taken,
        None => take_snapshot(&mut tx, company_id).await?,
    };
    let per_page = FILES_PER_PAGE as usize;
    let start = usize::try_from(index)
        .unwrap_or(usize::MAX)
        .saturating_mul(per_page);
    let end = start.saturating_add(per_page);
    let forms = taken.forms.len();
    let ids = part(&taken.forms, start, end);
    let image_ids = part(
        &taken.images,
        start.saturating_sub(forms),
        end.saturating_sub(forms),
    );
    let has_more = end < forms + taken.images.len();
    if !has_more {
        snapshots().remove(&company_id);
    }
    let rows: Vec<FileRow> = if ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT template_id, template_name, number, file_id, file_sha256, file_size
             FROM printable_forms.issued_forms
             WHERE company_id = $1 AND id = ANY($2)
             ORDER BY issued_at, id",
        )
        .bind(company_id)
        .bind(ids)
        .fetch_all(&mut *tx)
        .await?
    };
    let images = image_files(&mut tx, company_id, image_ids).await?;
    tx.commit().await?;
    let mut entries = rows
        .into_iter()
        .filter_map(|row| {
            taken.folders.get(&row.template_id).map(|folder| {
                ExportEntry::stored_checked(
                    pdf_path(folder, &row.template_name, row.number),
                    pdf_key(company_id, row.file_id),
                    u64::try_from(row.file_size).unwrap_or_default(),
                    hex(&row.file_sha256),
                )
                .map_err(corrupt)
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    entries.extend(images);
    Ok((entries, has_more))
}

fn part(ids: &[Uuid], start: usize, end: usize) -> &[Uuid] {
    ids.get(start..end.min(ids.len())).unwrap_or_default()
}

#[derive(sqlx::FromRow)]
struct ImageRow {
    id: Uuid,
    file_id: Uuid,
    name: String,
    purpose: String,
    media_type: String,
    size_bytes: i32,
    sha256: Vec<u8>,
    uploaded_at: DateTime<Utc>,
    uploaded_by: Uuid,
}

async fn images(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: Option<&[Uuid]>,
) -> Result<Vec<ImageRow>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT id, file_id, coalesce(name, '') AS name, coalesce(purpose, '') AS purpose,
                media_type, size_bytes, sha256, uploaded_at, uploaded_by
         FROM printable_forms.logos
         WHERE company_id = $1 AND ($2::uuid[] IS NULL OR id = ANY($2))
         ORDER BY uploaded_at, id",
    )
    .bind(company_id)
    .bind(ids)
    .fetch_all(conn)
    .await?)
}

async fn images_csv(
    conn: &mut PgConnection,
    members: &dyn MemberNames,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows = images(conn, company_id, None).await?;
    let mut senders: Vec<Uuid> = rows.iter().map(|row| row.uploaded_by).collect();
    senders.sort_unstable();
    senders.dedup();
    let names = members
        .names(company_id, &senders)
        .await
        .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
    let mut csv = CsvWriter::new([
        "id",
        "arquivo",
        "nome",
        "finalidade",
        "tipo",
        "tamanho_bytes",
        "enviado_em",
        "enviado_por_id",
        "enviado_por",
    ]);
    for row in rows {
        let purpose = match row.purpose.as_str() {
            "logo" => "logotipo",
            "image" => "imagem",
            _ => "",
        };
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(image_path(&row.name, row.id, &row.media_type)),
            CsvField::text(row.name),
            CsvField::text(purpose),
            CsvField::text(row.media_type),
            CsvField::integer(row.size_bytes.into()),
            CsvField::date_time_seconds(row.uploaded_at),
            CsvField::uuid(row.uploaded_by),
            CsvField::text(names.get(&row.uploaded_by).cloned().unwrap_or_default()),
        ]);
    }
    csv.finish(IMAGES_CSV).map_err(corrupt)
}

async fn image_files(
    conn: &mut PgConnection,
    company_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<ExportEntry>, RepositoryError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    images(conn, company_id, Some(ids))
        .await?
        .into_iter()
        .map(|row| {
            let [file, _] = image_keys(company_id, row.file_id);
            ExportEntry::stored_checked(
                image_path(&row.name, row.id, &row.media_type),
                file,
                u64::try_from(row.size_bytes).unwrap_or_default(),
                hex(&row.sha256),
            )
            .map_err(corrupt)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_end_with_the_random_tail_of_the_id_and_paths_keep_four_digits() {
        let id = Uuid::parse_str("0193a000-0000-7000-8000-0123456789ab").unwrap();
        assert_eq!(
            template_folder("Contrato de Compra", id),
            "contrato-de-compra-0123456789ab"
        );
        assert_eq!(template_folder("!!!", id), "modelo-0123456789ab");
        assert_eq!(
            pdf_path("contrato-0123456789ab", "Contrato de Compra", 7),
            "formularios/emitidos/contrato-0123456789ab/contrato-de-compra-0007.pdf"
        );
        assert_eq!(
            pdf_path("x", "Ficha", 12_345),
            "formularios/emitidos/x/ficha-12345.pdf"
        );
    }

    #[test]
    fn writes_the_digest_in_lowercase_hex() {
        assert_eq!(hex(&[0, 171, 255]), "00abff");
    }

    #[test]
    fn names_the_kind_and_the_source_in_portuguese() {
        assert_eq!(kind_word("document"), "documento");
        assert_eq!(kind_word("form"), "ficha");
        for (source, word) in [
            (Some("none"), "nenhum"),
            (Some("partner"), "parceiro"),
            (Some("purchase_contract"), "contrato_compra"),
            (Some("sale_contract"), "contrato_venda"),
            (None, ""),
        ] {
            assert_eq!(source_word(source), word);
        }
    }
}
