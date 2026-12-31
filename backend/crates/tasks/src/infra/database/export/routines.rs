use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::enterprise::value_objects::brasilia::today;
use crate::infra::database::corrupt;

const ROUTINES: &str = "tarefas/rotinas.csv";
const RUNS: &str = "tarefas/execucoes_das_rotinas.csv";

#[derive(sqlx::FromRow)]
struct RoutineRow {
    id: Uuid,
    title: String,
    area_id: Uuid,
    area_name: String,
    sector_id: Option<Uuid>,
    sector_name: Option<String>,
    every_days: Option<i32>,
    weekdays: Option<String>,
    start_date: NaiveDate,
    items: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl RoutineRow {
    fn recurrence(&self) -> String {
        match (self.every_days, &self.weekdays) {
            (Some(days), _) => format!("A cada {days} dias"),
            (None, Some(weekdays)) => format!("Semanal: {weekdays}"),
            (None, None) => "Todo dia".to_string(),
        }
    }
}

pub async fn routines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RoutineRow> = sqlx::query_as(
        "SELECT r.id, r.title, r.area_id, a.name AS area_name, r.sector_id,
                s.name AS sector_name, r.every_days,
                (SELECT string_agg(
                          (ARRAY['seg', 'ter', 'qua', 'qui', 'sex', 'sáb', 'dom'])[day], ', '
                          ORDER BY day)
                 FROM unnest(r.weekdays) AS day) AS weekdays,
                r.start_date,
                (SELECT string_agg(i.text, ' | ' ORDER BY i.position)
                 FROM tasks.routine_items i WHERE i.routine_id = r.id) AS items,
                r.created_at, r.deleted_at
         FROM tasks.routines r
         JOIN tasks.areas a ON a.id = r.area_id
         LEFT JOIN tasks.sectors s ON s.id = r.sector_id
         WHERE r.company_id = $1
         ORDER BY r.created_at, r.id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Rotina",
        "Id da área",
        "Área",
        "Id do setor",
        "Setor",
        "Repetição",
        "Começa em",
        "Itens",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        let recurrence = row.recurrence();
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.title),
            CsvField::uuid(row.area_id),
            CsvField::text(row.area_name),
            row.sector_id.map(CsvField::uuid).unwrap_or_default(),
            row.sector_name.map(CsvField::text).unwrap_or_default(),
            CsvField::text(recurrence),
            CsvField::date(row.start_date),
            row.items.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(ROUTINES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct RunRow {
    id: Uuid,
    routine_id: Uuid,
    day: NaiveDate,
    title: String,
    area_id: Uuid,
    area_name: String,
    sector_id: Option<Uuid>,
    sector_name: Option<String>,
    concluded_by: Option<Uuid>,
    concluded_at: Option<DateTime<Utc>>,
    checked: Option<String>,
    unchecked: Option<String>,
}

impl RunRow {
    fn status(&self, today: NaiveDate) -> &'static str {
        match self.concluded_at {
            Some(_) => "Feita",
            None if self.day < today => "Não feita",
            None => "Pendente",
        }
    }
}

pub async fn runs(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunRow> = sqlx::query_as(
        "SELECT run.id, run.routine_id, run.day, run.title, run.area_id, a.name AS area_name,
                run.sector_id, s.name AS sector_name, run.concluded_by, run.concluded_at,
                items.checked, items.unchecked
         FROM tasks.routine_runs run
         JOIN tasks.areas a ON a.id = run.area_id
         LEFT JOIN tasks.sectors s ON s.id = run.sector_id
         CROSS JOIN LATERAL (
           SELECT string_agg(i.text, ' | ' ORDER BY i.position) FILTER (WHERE i.checked)
                    AS checked,
                  string_agg(i.text, ' | ' ORDER BY i.position) FILTER (WHERE NOT i.checked)
                    AS unchecked
           FROM tasks.routine_run_items i WHERE i.run_id = run.id) items
         WHERE run.company_id = $1
         ORDER BY run.day, run.created_at, run.id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;

    let today = today();
    let mut csv = CsvWriter::new([
        "Id",
        "Id da rotina",
        "Dia",
        "Rotina",
        "Id da área",
        "Área",
        "Id do setor",
        "Setor",
        "Status",
        "Id de quem concluiu",
        "Concluída em",
        "Itens marcados",
        "Itens não marcados",
    ]);
    for row in rows {
        let status = row.status(today);
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.routine_id),
            CsvField::date(row.day),
            CsvField::text(row.title),
            CsvField::uuid(row.area_id),
            CsvField::text(row.area_name),
            row.sector_id.map(CsvField::uuid).unwrap_or_default(),
            row.sector_name.map(CsvField::text).unwrap_or_default(),
            CsvField::text(status),
            row.concluded_by.map(CsvField::uuid).unwrap_or_default(),
            row.concluded_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.checked.map(CsvField::text).unwrap_or_default(),
            row.unchecked.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(RUNS).map_err(corrupt)
}
