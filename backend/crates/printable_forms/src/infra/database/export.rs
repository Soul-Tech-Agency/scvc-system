use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::text::normalize_for_search;
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::ports::pdf_store::pdf_key;

const ISSUED_CSV: &str = "formularios/emitidos.csv";
const TEMPLATES_FOLDER: &str = "formularios/modelos";
const ISSUED_FOLDER: &str = "formularios/emitidos";
const TABLES_PAGE: u32 = 1;
const FILES_PER_PAGE: i64 = 500;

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
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match page.checked_sub(TABLES_PAGE + 1) {
        Some(index) => pdf_files(pool, company_id, i64::from(index)).await,
        None if page == TABLES_PAGE => tables(pool, company_id).await,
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
    company_id: Uuid,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let folders = folders(&mut tx, company_id).await?;
    let mut files = vec![issued_csv(&mut tx, company_id, &folders).await?];
    files.extend(versions(&mut tx, company_id, &folders).await?);
    let has_files: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM printable_forms.issued_forms WHERE company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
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
        for row in rows {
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

async fn pdf_files(
    pool: &PgPool,
    company_id: Uuid,
    index: i64,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let folders = folders(&mut tx, company_id).await?;
    let rows: Vec<FileRow> = sqlx::query_as(
        "SELECT template_id, template_name, number, file_id, file_sha256, file_size
         FROM printable_forms.issued_forms
         WHERE company_id = $1
         ORDER BY issued_at, id
         LIMIT $2 OFFSET $3",
    )
    .bind(company_id)
    .bind(FILES_PER_PAGE + 1)
    .bind(index * FILES_PER_PAGE)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let has_more = rows.len() as i64 > FILES_PER_PAGE;
    let entries = rows
        .into_iter()
        .take(FILES_PER_PAGE as usize)
        .filter_map(|row| {
            folders.get(&row.template_id).map(|folder| {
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
    Ok((entries, has_more))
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
