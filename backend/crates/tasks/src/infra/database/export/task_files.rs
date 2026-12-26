use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::entities::attachment::company_folder;
use crate::infra::database::corrupt;

const CSV: &str = "tarefas/arquivos.csv";
const FOLDER: &str = "tarefas/arquivos";

#[derive(sqlx::FromRow)]
pub struct TaskFileRow {
    id: Uuid,
    company_id: Uuid,
    task_id: Uuid,
    number: i64,
    kind: String,
    content_type: String,
    size_bytes: i64,
    original_name: Option<String>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

impl TaskFileRow {
    fn extension(&self) -> &'static str {
        match (self.kind.as_str(), self.content_type.as_str()) {
            ("pdf", _) => "pdf",
            ("word", _) => "docx",
            ("excel", _) => "xlsx",
            (_, "image/png") => "png",
            (_, "image/webp") => "webp",
            _ => "jpg",
        }
    }

    fn kind_label(&self) -> &'static str {
        match self.kind.as_str() {
            "pdf" => "PDF",
            "word" => "Word",
            "excel" => "Excel",
            _ => "Foto",
        }
    }
}

pub async fn rows(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<TaskFileRow>, RepositoryError> {
    Ok(sqlx::query_as(
        "SELECT f.id, f.company_id, f.task_id, t.number, f.kind, f.content_type, f.size_bytes,
                f.original_name, f.uploaded_by, f.uploaded_at, f.removed_by, f.removed_at
         FROM tasks.task_files f
         JOIN tasks.tasks t ON t.id = f.task_id
         WHERE f.company_id = $1
         ORDER BY t.number, f.uploaded_at, f.id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?)
}

/// `tarefas/arquivos/tarefa-<number>/<n>.<ext>`: the name the file had is only in the CSV.
pub fn paths(rows: &[TaskFileRow]) -> HashMap<Uuid, String> {
    let mut counts: HashMap<Uuid, usize> = HashMap::new();
    rows.iter()
        .filter(|row| row.removed_at.is_none())
        .map(|row| {
            let count = counts.entry(row.task_id).or_default();
            *count += 1;
            let path = format!("{FOLDER}/tarefa-{}/{count}.{}", row.number, row.extension());
            (row.id, path)
        })
        .collect()
}

pub fn stored(rows: &[TaskFileRow]) -> Vec<(String, String)> {
    let mut paths = paths(rows);
    rows.iter()
        .filter_map(|row| {
            let key = format!("{}{}", company_folder(row.company_id), row.id);
            paths.remove(&row.id).map(|path| (path, key))
        })
        .collect()
}

pub fn csv(rows: &[TaskFileRow]) -> Result<ExportEntry, RepositoryError> {
    let paths = paths(rows);
    let mut csv = CsvWriter::new([
        "Id",
        "Id da tarefa",
        "Número da tarefa",
        "Tipo",
        "Nome",
        "Formato",
        "Tamanho em bytes",
        "Enviado por",
        "Enviado em",
        "Removido por",
        "Removido em",
        "Caminho no arquivo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.task_id),
            CsvField::integer(row.number),
            CsvField::text(row.kind_label()),
            row.original_name
                .as_deref()
                .map(CsvField::text)
                .unwrap_or_default(),
            CsvField::text(row.extension().to_uppercase()),
            CsvField::integer(row.size_bytes),
            CsvField::uuid(row.uploaded_by),
            CsvField::date_time(row.uploaded_at),
            row.removed_by.map(CsvField::uuid).unwrap_or_default(),
            row.removed_at.map(CsvField::date_time).unwrap_or_default(),
            paths
                .get(&row.id)
                .map(|path| CsvField::text(path.as_str()))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(CSV).map_err(corrupt)
}
