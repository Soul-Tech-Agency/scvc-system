mod attachments;
mod routines;
mod task_files;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::task_situation::TaskSituation;
use crate::enterprise::value_objects::task_status::TaskStatus;

const AREAS: &str = "tarefas/areas.csv";
const SECTORS: &str = "tarefas/setores.csv";
const RESPONSIBLES: &str = "tarefas/responsaveis.csv";
const TASKS: &str = "tarefas/tarefas.csv";
const STEPS: &str = "tarefas/passos.csv";
const COMMENTS: &str = "tarefas/comentarios.csv";
const STATUS_CHANGES: &str = "tarefas/mudancas_de_situacao.csv";
const OBSERVATIONS: &str = "tarefas/observacoes.csv";
const ONLY_PAGE: u32 = 1;

/// Everything goes in the first page, the files not removed included, from one reading: a removal
/// during the build leaves no other file out and moves no path the CSVs name.
pub async fn export_company_page(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match page {
        ONLY_PAGE => Ok((everything(pool, company_id).await?, false)),
        0 => Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        })),
        _ => Ok((Vec::new(), false)),
    }
}

/// One for each task, step, comment, observation, and run (with the text of its items and its
/// responsibles), and one more for each KB it holds.
pub async fn count_export_rows(pool: &PgPool, company_id: Uuid) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(sum(1 + bytes / 1024), 0)::bigint
         FROM (
           SELECT octet_length(t::text) AS bytes FROM tasks.tasks t WHERE t.company_id = $1
           UNION ALL
           SELECT octet_length(s::text) FROM tasks.task_steps s WHERE s.company_id = $1
           UNION ALL
           SELECT octet_length(c::text) FROM tasks.task_comments c WHERE c.company_id = $1
           UNION ALL
           SELECT octet_length(o::text) FROM tasks.observations o WHERE o.company_id = $1
           UNION ALL
           SELECT octet_length(run::text)
                  + COALESCE((SELECT sum(octet_length(i.text)) FROM tasks.routine_run_items i
                              WHERE i.run_id = run.id), 0)
                  + COALESCE((SELECT sum(octet_length(p::text))
                              FROM tasks.routine_run_responsibles p WHERE p.run_id = run.id), 0)
           FROM tasks.routine_runs run WHERE run.company_id = $1
         ) stored",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?)
}

async fn everything(pool: &PgPool, company_id: Uuid) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let has_data: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tasks.areas WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM tasks.tasks WHERE company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(&mut *tx)
    .await?;
    if !has_data {
        tx.commit().await?;
        return Ok(Vec::new());
    }
    let files = vec![
        areas(&mut tx, company_id).await?,
        sectors(&mut tx, company_id).await?,
        responsibles(&mut tx, company_id).await?,
        tasks(&mut tx, company_id).await?,
        steps(&mut tx, company_id).await?,
        comments(&mut tx, company_id).await?,
        status_changes(&mut tx, company_id).await?,
        observations(&mut tx, company_id).await?,
        routines::routines(&mut tx, company_id).await?,
        routines::runs(&mut tx, company_id).await?,
    ];
    let rows = attachments::rows(&mut tx, company_id).await?;
    let paths = attachments::paths(&rows);
    let mut files = files;
    files.push(attachments::csv(&rows, &paths)?);
    let of_tasks = task_files::rows(&mut tx, company_id).await?;
    files.push(task_files::csv(&of_tasks)?);
    tx.commit().await?;
    let mut stored = attachments::stored(&rows);
    stored.extend(task_files::stored(&of_tasks));
    files.extend(attachments::entries(stored)?);
    Ok(files)
}

fn status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::ToDo => "A fazer",
        TaskStatus::InProgress => "Em andamento",
        TaskStatus::Done => "Concluída",
        TaskStatus::Canceled => "Cancelada",
    }
}

fn priority_label(priority: Priority) -> &'static str {
    match priority {
        Priority::High => "Alta",
        Priority::Medium => "Média",
        Priority::Low => "Baixa",
    }
}

fn situation_label(situation: TaskSituation) -> &'static str {
    match situation {
        TaskSituation::OnSchedule => "Em dia",
        TaskSituation::DueToday => "Vence hoje",
        TaskSituation::Overdue => "Atrasada",
        TaskSituation::OnTime => "No prazo",
        TaskSituation::Late => "Com atraso",
    }
}

fn observation_situation_label(situation: ObservationSituation) -> &'static str {
    match situation {
        ObservationSituation::Ok => "OK",
        ObservationSituation::Done => "Feito",
        ObservationSituation::Minor => "Leve",
        ObservationSituation::Moderate => "Média",
        ObservationSituation::Severe => "Grave",
    }
}

fn record_of_label(record_of: &str) -> &'static str {
    match record_of {
        "task" => "Tarefa",
        "sector" => "Setor",
        "routine" => "Rotina",
        "routine_run" => "Execução da rotina",
        _ => "Vistoria",
    }
}

#[derive(sqlx::FromRow)]
struct AreaRow {
    id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn areas(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<AreaRow> = sqlx::query_as(
        "SELECT id, name, created_at, deleted_at FROM tasks.areas
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id", "Nome", "Criada em", "Removida em"]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(AREAS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct SectorRow {
    id: Uuid,
    area_id: Uuid,
    area_name: String,
    name: String,
    what_to_look_at: Option<String>,
    frequency_days: i32,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn sectors(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<SectorRow> = sqlx::query_as(
        "SELECT s.id, s.area_id, a.name AS area_name, s.name, s.what_to_look_at,
                s.frequency_days, s.created_at, s.deleted_at
         FROM tasks.sectors s
         JOIN tasks.areas a ON a.id = s.area_id
         WHERE s.company_id = $1
         ORDER BY s.created_at, s.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da área",
        "Área",
        "Nome",
        "O que olhar",
        "De quantos em quantos dias",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.area_id),
            CsvField::text(row.area_name),
            CsvField::text(row.name),
            row.what_to_look_at.map(CsvField::text).unwrap_or_default(),
            CsvField::integer(i64::from(row.frequency_days)),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(SECTORS).map_err(corrupt)
}

async fn responsibles(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(String, Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT record, record_id, user_id, partner_id FROM (
           SELECT 'sector' AS record, 0 AS kind, c.sector_id AS record_id, c.user_id,
                  c.partner_id, s.created_at, c.position
           FROM tasks.sector_caretakers c
           JOIN tasks.sectors s ON s.id = c.sector_id
           WHERE s.company_id = $1
           UNION ALL
           SELECT 'task', 1, r.task_id, r.user_id, r.partner_id, t.created_at, r.position
           FROM tasks.task_responsibles r
           JOIN tasks.tasks t ON t.id = r.task_id
           WHERE t.company_id = $1
           UNION ALL
           SELECT 'routine', 2, r.routine_id, r.user_id, r.partner_id, routine.created_at,
                  r.position
           FROM tasks.routine_responsibles r
           JOIN tasks.routines routine ON routine.id = r.routine_id
           WHERE routine.company_id = $1
           UNION ALL
           SELECT 'routine_run', 3, r.run_id, r.user_id, r.partner_id, run.created_at, r.position
           FROM tasks.routine_run_responsibles r
           JOIN tasks.routine_runs run ON run.id = r.run_id
           WHERE run.company_id = $1
         ) people
         ORDER BY kind, created_at, record_id, position",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Registro",
        "Id do registro",
        "Id do usuário",
        "Tipo",
        "Id do funcionário",
    ]);
    for (record, record_id, user_id, partner_id) in rows {
        csv.row([
            CsvField::text(record_of_label(&record)),
            CsvField::uuid(record_id),
            user_id.map_or_else(CsvField::empty, CsvField::uuid),
            CsvField::text(if partner_id.is_some() {
                "funcionário"
            } else {
                "membro"
            }),
            partner_id.map_or_else(CsvField::empty, CsvField::uuid),
        ]);
    }
    csv.finish(RESPONSIBLES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct TaskRow {
    id: Uuid,
    number: i64,
    title: String,
    description: Option<String>,
    notes: Option<String>,
    area_id: Option<Uuid>,
    area_name: Option<String>,
    sector_id: Option<Uuid>,
    sector_name: Option<String>,
    requester_id: Uuid,
    priority: String,
    deadline: Option<NaiveDate>,
    status: String,
    concluded_on: Option<NaiveDate>,
    cancel_reason: Option<String>,
    origin: String,
    origin_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

async fn tasks(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<TaskRow> = sqlx::query_as(
        "SELECT t.id, t.number, t.title, t.description, t.notes, t.area_id,
                a.name AS area_name, t.sector_id, s.name AS sector_name, t.requester_id,
                t.priority, t.deadline, t.status, t.concluded_on, t.cancel_reason, t.origin,
                t.origin_id, t.created_at
         FROM tasks.tasks t
         LEFT JOIN tasks.areas a ON a.id = t.area_id
         LEFT JOIN tasks.sectors s ON s.id = t.sector_id
         WHERE t.company_id = $1
         ORDER BY t.number",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let today = today();
    let mut csv = CsvWriter::new([
        "Id",
        "Número",
        "Tarefa",
        "Descrição",
        "Observações",
        "Id da área",
        "Área",
        "Id do setor",
        "Setor",
        "Id de quem pediu",
        "Prioridade",
        "Prazo",
        "Status",
        "Concluída em",
        "Motivo do cancelamento",
        "Situação",
        "Dias de atraso",
        "Origem",
        "Id da observação de origem",
        "Criada em",
    ]);
    for row in rows {
        let status: TaskStatus = row.status.parse().map_err(corrupt)?;
        let priority: Priority = row.priority.parse().map_err(corrupt)?;
        let reading = TaskSituation::read(status, row.deadline, row.concluded_on, today);
        csv.row([
            CsvField::uuid(row.id),
            CsvField::integer(row.number),
            CsvField::text(row.title),
            row.description.map(CsvField::text).unwrap_or_default(),
            row.notes.map(CsvField::text).unwrap_or_default(),
            row.area_id.map(CsvField::uuid).unwrap_or_default(),
            row.area_name.map(CsvField::text).unwrap_or_default(),
            row.sector_id.map(CsvField::uuid).unwrap_or_default(),
            row.sector_name.map(CsvField::text).unwrap_or_default(),
            CsvField::uuid(row.requester_id),
            CsvField::text(priority_label(priority)),
            row.deadline.map(CsvField::date).unwrap_or_default(),
            CsvField::text(status_label(status)),
            row.concluded_on.map(CsvField::date).unwrap_or_default(),
            row.cancel_reason.map(CsvField::text).unwrap_or_default(),
            reading
                .map(|reading| CsvField::text(situation_label(reading.situation)))
                .unwrap_or_default(),
            reading
                .and_then(|reading| reading.days_late)
                .map(CsvField::integer)
                .unwrap_or_default(),
            CsvField::text(if row.origin == "observation" {
                "Observação"
            } else {
                "Manual"
            }),
            row.origin_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(TASKS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ObservationRow {
    id: Uuid,
    date: NaiveDate,
    record_of: String,
    record_of_id: Option<Uuid>,
    sector_id: Option<Uuid>,
    area_name: Option<String>,
    sector_name: Option<String>,
    point: Option<String>,
    situation: String,
    text: String,
    author_id: Uuid,
    created_at: DateTime<Utc>,
}

async fn observations(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ObservationRow> = sqlx::query_as(
        "SELECT o.id, o.date,
                CASE WHEN ro.run_id IS NULL THEN o.record_of ELSE 'routine' END AS record_of,
                COALESCE(ro.run_id, o.record_of_id) AS record_of_id, o.sector_id,
                COALESCE(sector_area.name, task_area.name) AS area_name,
                s.name AS sector_name, o.point, o.situation, o.text, o.author_id, o.created_at
         FROM tasks.observations o
         LEFT JOIN tasks.routine_run_observations ro ON ro.observation_id = o.id
         LEFT JOIN tasks.sectors s ON s.id = o.sector_id
         LEFT JOIN tasks.areas sector_area ON sector_area.id = s.area_id
         LEFT JOIN tasks.tasks t ON o.record_of = 'task' AND t.id = o.record_of_id
         LEFT JOIN tasks.areas task_area ON task_area.id = t.area_id
         WHERE o.company_id = $1
         ORDER BY o.date, o.created_at, o.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Data",
        "Registro de",
        "Id do registro",
        "Id do setor",
        "Área",
        "Setor",
        "Ponto",
        "Situação",
        "O que foi visto",
        "Id do autor",
        "Criada em",
    ]);
    for row in rows {
        let situation: ObservationSituation = row.situation.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::date(row.date),
            CsvField::text(record_of_label(&row.record_of)),
            row.record_of_id.map(CsvField::uuid).unwrap_or_default(),
            row.sector_id.map(CsvField::uuid).unwrap_or_default(),
            row.area_name.map(CsvField::text).unwrap_or_default(),
            row.sector_name.map(CsvField::text).unwrap_or_default(),
            row.point.map(CsvField::text).unwrap_or_default(),
            CsvField::text(observation_situation_label(situation)),
            CsvField::text(row.text),
            CsvField::uuid(row.author_id),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(OBSERVATIONS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct StepRow {
    id: Uuid,
    task_id: Uuid,
    number: i64,
    place: i64,
    text: String,
    done_by: Option<Uuid>,
    done_at: Option<DateTime<Utc>>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn steps(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<StepRow> = sqlx::query_as(
        "SELECT s.id, s.task_id, t.number,
                row_number() OVER (PARTITION BY s.task_id ORDER BY s.position, s.id) AS place,
                s.text, s.done_by, s.done_at, s.created_by, s.created_at
         FROM tasks.task_steps s
         JOIN tasks.tasks t ON t.id = s.task_id
         WHERE s.company_id = $1
         ORDER BY t.number, place",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da tarefa",
        "Número da tarefa",
        "Posição",
        "Passo",
        "Id de quem fez",
        "Feito em",
        "Id de quem criou",
        "Criado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.task_id),
            CsvField::integer(row.number),
            CsvField::integer(row.place),
            CsvField::text(row.text),
            row.done_by.map(CsvField::uuid).unwrap_or_default(),
            row.done_at.map(CsvField::date_time).unwrap_or_default(),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(STEPS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct CommentRow {
    id: Uuid,
    task_id: Uuid,
    number: i64,
    text: String,
    author_id: Uuid,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
}

async fn comments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CommentRow> = sqlx::query_as(
        "SELECT c.id, c.task_id, t.number, c.text, c.author_id, c.created_at, c.edited_at
         FROM tasks.task_comments c
         JOIN tasks.tasks t ON t.id = c.task_id
         WHERE c.company_id = $1
         ORDER BY t.number, c.created_at, c.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da tarefa",
        "Número da tarefa",
        "Comentário",
        "Id de quem escreveu",
        "Escrito em",
        "Editado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.task_id),
            CsvField::integer(row.number),
            CsvField::text(row.text),
            CsvField::uuid(row.author_id),
            CsvField::date_time(row.created_at),
            row.edited_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(COMMENTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct StatusChangeRow {
    id: Uuid,
    task_id: Uuid,
    number: i64,
    from_status: Option<String>,
    to_status: String,
    changed_by: Option<Uuid>,
    changed_at: DateTime<Utc>,
}

async fn status_changes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<StatusChangeRow> = sqlx::query_as(
        "SELECT e.id, e.task_id, t.number, e.from_status, e.to_status, e.changed_by, e.changed_at
         FROM tasks.task_events e
         JOIN tasks.tasks t ON t.id = e.task_id
         WHERE e.company_id = $1
         ORDER BY t.number, e.changed_at, e.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da tarefa",
        "Número da tarefa",
        "Status anterior",
        "Status novo",
        "Id de quem mudou",
        "Mudado em",
        "Horário aproximado",
    ]);
    let label = |status: String| status.parse().map(status_label).map_err(corrupt);
    for row in rows {
        let former_conclusion = row.from_status.as_ref() == Some(&row.to_status);
        let from = row.from_status.filter(|_| !former_conclusion);
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.task_id),
            CsvField::integer(row.number),
            CsvField::text(from.map(label).transpose()?.unwrap_or_default()),
            CsvField::text(label(row.to_status)?),
            row.changed_by.map(CsvField::uuid).unwrap_or_default(),
            CsvField::date_time(row.changed_at),
            CsvField::boolean(former_conclusion),
        ]);
    }
    csv.finish(STATUS_CHANGES).map_err(corrupt)
}
