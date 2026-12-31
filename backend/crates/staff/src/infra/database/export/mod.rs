use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;

const EMPLOYEES: &str = "funcionarios/funcionarios.csv";
const PUNCHES: &str = "funcionarios/marcacoes_de_ponto.csv";
const ADJUSTMENTS: &str = "funcionarios/ajustes_de_ponto.csv";
const CLOSINGS: &str = "funcionarios/meses_fechados.csv";
const SALARY_LAUNCHES: &str = "funcionarios/salarios_lancados.csv";
const SALARY_HISTORY: &str = "funcionarios/salarios_historico.csv";
const SALARY_STOPS: &str = "funcionarios/salarios_parados.csv";
const WORK_SCHEDULES: &str = "funcionarios/horarios_previstos.csv";
const ABSENCES: &str = "funcionarios/ausencias.csv";

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    if !has_employees(&mut tx, company_id).await? {
        tx.commit().await?;
        return Ok(Vec::new());
    }
    let files = vec![
        employees(&mut tx, company_id).await?,
        punches(&mut tx, company_id).await?,
        adjustments(&mut tx, company_id).await?,
        closings(&mut tx, company_id).await?,
        salary_launches(&mut tx, company_id).await?,
        salary_history(&mut tx, company_id).await?,
        salary_stops(&mut tx, company_id).await?,
        work_schedules(&mut tx, company_id).await?,
        absences(&mut tx, company_id).await?,
    ];
    tx.commit().await?;
    Ok(files)
}

async fn has_employees(conn: &mut PgConnection, company_id: Uuid) -> Result<bool, RepositoryError> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM staff.employees WHERE company_id = $1)")
            .bind(company_id)
            .fetch_one(&mut *conn)
            .await?,
    )
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "registered" => "Registrado",
        "day_laborer" => "Diarista",
        "contractor" => "PJ",
        other => other,
    }
}

fn origin_label(origin: &str) -> &str {
    match origin {
        "employee" => "Funcionário",
        "manager" => "Gestor",
        other => other,
    }
}

fn role_label(role: &str) -> &str {
    match role {
        "entrada" => "Entrada",
        "saida" => "Saída",
        other => other,
    }
}

fn adjustment_label(kind: &str) -> &str {
    match kind {
        "add" => "Inclusão",
        "change" => "Alteração",
        "disregard" => "Desconsiderada",
        other => other,
    }
}

fn optional_date(value: Option<NaiveDate>) -> CsvField<'static> {
    value.map(CsvField::date).unwrap_or_default()
}

fn optional_time(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map(CsvField::date_time).unwrap_or_default()
}

fn optional_seconds(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map(CsvField::date_time_seconds).unwrap_or_default()
}

fn optional_uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map(CsvField::uuid).unwrap_or_default()
}

#[derive(sqlx::FromRow)]
struct EmployeeRow {
    id: Uuid,
    partner_id: Uuid,
    kind: String,
    job_title: String,
    admitted_on: NaiveDate,
    terminated_on: Option<NaiveDate>,
    user_id: Option<Uuid>,
    notes: Option<String>,
    salary: Option<i64>,
    pay_day: Option<i16>,
    salary_category_id: Option<Uuid>,
    informed_paid_month: Option<NaiveDate>,
    expected_to_punch: Option<bool>,
    cost_center_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn employees(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<EmployeeRow> = sqlx::query_as(
        "SELECT e.id, e.partner_id, e.kind, e.job_title, e.admitted_on, e.terminated_on,
                e.user_id, e.notes, e.created_at, e.deleted_at, s.amount AS salary, s.pay_day,
                s.category_id AS salary_category_id, s.informed_paid_month, e.expected_to_punch,
                e.cost_center_id
         FROM staff.employees e
         LEFT JOIN staff.employee_salaries s
           ON s.employee_id = e.id AND s.company_id = e.company_id
         WHERE e.company_id = $1
         ORDER BY e.created_at, e.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do parceiro",
        "Tipo",
        "Função",
        "Admissão",
        "Desligamento",
        "Id do usuário",
        "Observações",
        "Criado em",
        "Removido em",
        "Salário",
        "Dia do pagamento",
        "Id da categoria do salário",
        "Mês informado como pago",
        "Aparece no ponto sem marcação",
        "Id do centro de custo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.partner_id),
            CsvField::text(kind_label(&row.kind).to_string()),
            CsvField::text(row.job_title),
            CsvField::date(row.admitted_on),
            optional_date(row.terminated_on),
            optional_uuid(row.user_id),
            row.notes.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
            row.salary.map(CsvField::money).unwrap_or_default(),
            row.pay_day
                .map(|day| CsvField::integer(i64::from(day)))
                .unwrap_or_default(),
            optional_uuid(row.salary_category_id),
            row.informed_paid_month
                .map(|month| CsvField::text(month_label(month)))
                .unwrap_or_default(),
            row.expected_to_punch
                .map(CsvField::boolean)
                .unwrap_or_default(),
            optional_uuid(row.cost_center_id),
        ]);
    }
    csv.finish(EMPLOYEES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct PunchRow {
    id: Uuid,
    employee_id: Uuid,
    punched_at: DateTime<Utc>,
    origin: String,
    disregarded: bool,
    created_at: DateTime<Utc>,
    chosen_role: Option<String>,
    role_accepted: Option<bool>,
    role_checked_by: Option<Uuid>,
    role_checked_at: Option<DateTime<Utc>>,
    role_reason: Option<String>,
}

async fn punches(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<PunchRow> = sqlx::query_as(
        "SELECT id, employee_id, punched_at, origin, disregarded, created_at, chosen_role,
                role_accepted, role_checked_by, role_checked_at, role_reason
         FROM staff.time_punches
         WHERE company_id = $1
         ORDER BY employee_id, punched_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Data e hora",
        "Origem",
        "Desconsiderada",
        "Criada em",
        "Escolha do funcionário",
        "Escolha aceita",
        "Conferida por",
        "Conferida em",
        "Motivo da conferência",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            CsvField::date_time_seconds(row.punched_at),
            CsvField::text(origin_label(&row.origin).to_string()),
            CsvField::boolean(row.disregarded),
            CsvField::date_time(row.created_at),
            row.chosen_role
                .as_deref()
                .map(|role| CsvField::text(role_label(role).to_string()))
                .unwrap_or_default(),
            row.role_accepted.map(CsvField::boolean).unwrap_or_default(),
            row.role_checked_by.map(CsvField::uuid).unwrap_or_default(),
            row.role_checked_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.role_reason.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(PUNCHES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct AdjustmentRow {
    id: Uuid,
    punch_id: Uuid,
    kind: String,
    before: Option<DateTime<Utc>>,
    after: Option<DateTime<Utc>>,
    reason: String,
    adjusted_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn adjustments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<AdjustmentRow> = sqlx::query_as(
        "SELECT id, punch_id, kind, before, after, reason, adjusted_by, created_at
         FROM staff.time_punch_adjustments
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da marcação",
        "Tipo",
        "Antes",
        "Depois",
        "Motivo",
        "Id do usuário",
        "Em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.punch_id),
            CsvField::text(adjustment_label(&row.kind).to_string()),
            optional_seconds(row.before),
            optional_seconds(row.after),
            CsvField::text(row.reason),
            CsvField::uuid(row.adjusted_by),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(ADJUSTMENTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ClosingRow {
    id: Uuid,
    employee_id: Uuid,
    month: NaiveDate,
    signed_on: NaiveDate,
    closed_by: Uuid,
    created_at: DateTime<Utc>,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
}

async fn closings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ClosingRow> = sqlx::query_as(
        "SELECT id, employee_id, month, signed_on, closed_by, created_at, reopened_at, reopened_by,
                reopen_reason
         FROM staff.time_sheet_closings
         WHERE company_id = $1
         ORDER BY employee_id, month, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Mês",
        "Assinada em",
        "Fechado por",
        "Fechado em",
        "Reaberto em",
        "Reaberto por",
        "Motivo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            CsvField::text(row.month.format("%m/%Y").to_string()),
            CsvField::date(row.signed_on),
            CsvField::uuid(row.closed_by),
            CsvField::date_time(row.created_at),
            optional_time(row.reopened_at),
            optional_uuid(row.reopened_by),
            row.reopen_reason.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(CLOSINGS).map_err(corrupt)
}

fn launch_status_label(status: &str) -> &str {
    match status {
        "requested" => "Pendente",
        "launched" => "Lançado",
        "rejected" => "Falhou",
        "withdrawing" => "Cancelando",
        "withdrawn" => "Cancelado",
        "kept" => "Mantido (pago)",
        other => other,
    }
}

fn month_label(month: NaiveDate) -> String {
    month.format("%m/%Y").to_string()
}

#[derive(sqlx::FromRow)]
struct LaunchRow {
    id: Uuid,
    employee_id: Uuid,
    due_month: NaiveDate,
    reference_month: NaiveDate,
    amount: i64,
    due_on: NaiveDate,
    category_id: Uuid,
    status: String,
    employee_payment_id: Option<Uuid>,
    title_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

async fn salary_launches(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<LaunchRow> = sqlx::query_as(
        "SELECT id, employee_id, due_month, reference_month, amount, due_on, category_id, status,
                employee_payment_id, title_id, created_at
         FROM staff.salary_launches
         WHERE company_id = $1
         ORDER BY employee_id, due_month, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Mês do vencimento",
        "Mês de referência",
        "Valor",
        "Vencimento",
        "Id da categoria",
        "Situação",
        "Id do pagamento",
        "Id do título",
        "Criado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            CsvField::text(month_label(row.due_month)),
            CsvField::text(month_label(row.reference_month)),
            CsvField::money(row.amount),
            CsvField::date(row.due_on),
            CsvField::uuid(row.category_id),
            CsvField::text(launch_status_label(&row.status).to_string()),
            optional_uuid(row.employee_payment_id),
            optional_uuid(row.title_id),
            CsvField::date_time(row.created_at),
        ]);
    }
    csv.finish(SALARY_LAUNCHES).map_err(corrupt)
}

/// The amounts that applied before each raise (#74 S3): valid for the reference months
/// before the one in the second column.
async fn salary_history(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
        "SELECT employee_id, until_reference_month, amount FROM staff.employee_salary_history
         WHERE company_id = $1
         ORDER BY employee_id, until_reference_month",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new([
        "Id do funcionário",
        "Válido até o mês de referência (exclusive)",
        "Valor",
    ]);
    for (employee_id, until, amount) in rows {
        csv.row([
            CsvField::uuid(employee_id),
            CsvField::text(month_label(until)),
            CsvField::money(amount),
        ]);
    }
    csv.finish(SALARY_HISTORY).map_err(corrupt)
}

/// The months a member stopped launching (FOL F7).
async fn salary_stops(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, NaiveDate, Option<NaiveDate>, String)> = sqlx::query_as(
        "SELECT employee_id, first_month, last_month, reason FROM staff.salary_stops
         WHERE company_id = $1
         ORDER BY employee_id, first_month",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new([
        "Id do funcionário",
        "Primeiro mês parado",
        "Último mês parado",
        "Motivo",
    ]);
    for (employee_id, first, last, reason) in rows {
        csv.row([
            CsvField::uuid(employee_id),
            CsvField::text(month_label(first)),
            CsvField::text(last.map(month_label).unwrap_or_default()),
            CsvField::text(reason),
        ]);
    }
    csv.finish(SALARY_STOPS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct WorkScheduleRow {
    employee_id: Uuid,
    starts_on: NaiveDate,
    minutes: Vec<i32>,
    saved_by: Uuid,
    saved_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

/// The removed ones too, as in `absences`: they tell who changed what (#170).
async fn work_schedules(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<WorkScheduleRow> = sqlx::query_as(
        "SELECT employee_id, starts_on, minutes, saved_by, saved_at, removed_by, removed_at
         FROM staff.work_schedules
         WHERE company_id = $1
         ORDER BY employee_id, starts_on",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new([
        "Id do funcionário",
        "A partir de",
        "Segunda",
        "Terça",
        "Quarta",
        "Quinta",
        "Sexta",
        "Sábado",
        "Domingo",
        "Salvo por",
        "Salvo em",
        "Removido por",
        "Removido em",
    ]);
    for row in rows {
        let hours = |weekday: usize| {
            let minutes = row.minutes.get(weekday).copied().unwrap_or_default();
            CsvField::text(format!("{}h{:02}", minutes / 60, minutes % 60))
        };
        csv.row([
            CsvField::uuid(row.employee_id),
            CsvField::date(row.starts_on),
            hours(0),
            hours(1),
            hours(2),
            hours(3),
            hours(4),
            hours(5),
            hours(6),
            CsvField::uuid(row.saved_by),
            CsvField::date_time(row.saved_at),
            optional_uuid(row.removed_by),
            optional_time(row.removed_at),
        ]);
    }
    csv.finish(WORK_SCHEDULES).map_err(corrupt)
}

fn absence_label(kind: &str) -> &str {
    match kind {
        "vacation" => "Férias",
        "day_off" => "Folga",
        "justified_absence" => "Falta justificada",
        "absence" => "Falta",
        other => other,
    }
}

#[derive(sqlx::FromRow)]
struct AbsenceRow {
    id: Uuid,
    employee_id: Uuid,
    kind: String,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

async fn absences(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<AbsenceRow> = sqlx::query_as(
        "SELECT id, employee_id, kind, starts_on, ends_on, created_by, created_at, removed_by,
                removed_at
         FROM staff.absences
         WHERE company_id = $1
         ORDER BY employee_id, starts_on, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Tipo",
        "Primeiro dia",
        "Último dia",
        "Registrada por",
        "Registrada em",
        "Removida por",
        "Removida em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            CsvField::text(absence_label(&row.kind)),
            CsvField::date(row.starts_on),
            CsvField::date(row.ends_on),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_uuid(row.removed_by),
            optional_time(row.removed_at),
        ]);
    }
    csv.finish(ABSENCES).map_err(corrupt)
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::absence_repository::AbsenceRepository;
    use crate::application::repositories::traits::employee_repository::EmployeeRepository;
    use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
    use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
    use crate::application::repositories::traits::work_schedule_repository::{
        ExpectedHoursRead, WorkScheduleRepository,
    };
    use crate::application::usecases::fixtures::{FULL_WEEK, World, at, date};
    use crate::enterprise::entities::time_punch::TimePunch;
    use crate::enterprise::entities::time_punch_adjustment::{Adjustment, TimePunchAdjustment};
    use crate::enterprise::entities::time_sheet_closing::{NewClosing, TimeSheetClosing};
    use crate::enterprise::value_objects::month::Month;
    use crate::enterprise::value_objects::pairing::PunchRole;
    use crate::enterprise::value_objects::punch_origin::PunchOrigin;
    use crate::infra::database::absence_repository::PgAbsenceRepository;
    use crate::infra::database::employee_repository::PgEmployeeRepository;
    use crate::infra::database::testing::{action, migrate};
    use crate::infra::database::time_punch_repository::PgTimePunchRepository;
    use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;
    use crate::infra::database::work_schedule_repository::PgWorkScheduleRepository;

    fn text(entry: &ExportEntry) -> String {
        String::from_utf8(entry.bytes().to_vec())
            .unwrap()
            .trim_start_matches('\u{feff}')
            .to_string()
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_employees_their_punches_adjustments_and_closed_months(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        let mut maria = world.maria.clone();
        for employee in [&world.jose, &world.maria] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        maria.remove();
        employees.save(&maria, &action(maria.id())).await.unwrap();
        let punches = PgTimePunchRepository::new(pool.clone());
        let punch = TimePunch::new(
            &world.jose,
            PunchOrigin::Manager,
            Some(at(date("2026-10-16"), "17:30")),
            at(date("2026-10-17"), "08:00"),
        )
        .unwrap();
        let adjustment = TimePunchAdjustment::new(
            &punch,
            Adjustment::Add,
            Some("Esqueceu de bater a saída"),
            world.manager_user,
        )
        .unwrap();
        punches
            .register(
                &punch,
                Some(&adjustment),
                Some(&[][..]),
                None,
                &action(punch.id()),
            )
            .await
            .unwrap();
        let closing = TimeSheetClosing::new(
            NewClosing {
                company_id: world.company_id,
                employee_id: world.jose.id(),
                month: Month::parse("2026-10").unwrap(),
                signed_on: Some(date("2026-11-03")),
                closed_by: world.manager_user,
            },
            date("2026-11-03"),
        )
        .unwrap();
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let read = closings
            .sheet_read(world.company_id, world.jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();

        let files = export_company(&pool, world.company_id).await.unwrap();
        let elsewhere = export_company(&pool, Uuid::now_v7()).await.unwrap();

        assert_eq!(
            files.iter().map(ExportEntry::path).collect::<Vec<_>>(),
            [
                EMPLOYEES,
                PUNCHES,
                ADJUSTMENTS,
                CLOSINGS,
                SALARY_LAUNCHES,
                SALARY_HISTORY,
                SALARY_STOPS,
                WORK_SCHEDULES,
                ABSENCES
            ]
        );
        let employees_csv = text(&files[0]);
        assert!(employees_csv.starts_with(
            "Id;Id do parceiro;Tipo;Função;Admissão;Desligamento;Id do usuário;Observações;Criado em;Removido em"
        ));
        assert!(employees_csv.contains(&format!(
            "{};{};Registrado;Operador de secador;01/03/2024;;{};",
            world.jose.id(),
            world.jose.partner_id(),
            world.jose_user
        )));
        assert_eq!(employees_csv.lines().count(), 3);
        assert!(text(&files[1]).contains(&format!(
            "{};{};16/10/2026 17:30:00;Gestor;Não;",
            punch.id(),
            world.jose.id()
        )));
        assert!(text(&files[2]).contains(&format!(
            "{};{};Inclusão;;16/10/2026 17:30:00;Esqueceu de bater a saída;{};",
            adjustment.id(),
            punch.id(),
            world.manager_user
        )));
        assert!(text(&files[3]).contains(&format!(
            "{};{};10/2026;03/11/2026;{};",
            closing.id(),
            world.jose.id(),
            world.manager_user
        )));
        assert!(elsewhere.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_companys_schedules_and_absences_with_the_removed_ones(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let other = World::new();
        let schedules = PgWorkScheduleRepository::new(pool.clone());
        let mut vacations = Vec::new();
        for world in [&world, &other] {
            let (jose, manager) = (&world.jose, world.manager_user);
            let act = action(jose.id());
            PgEmployeeRepository::new(pool.clone())
                .register(jose, &act)
                .await
                .unwrap();
            let nothing = ExpectedHoursRead {
                employee_version: jose.version(),
                ..ExpectedHoursRead::default()
            };
            let vacation = world.absence(jose, "vacation", "2026-10-19", "2026-10-30");
            PgAbsenceRepository::new(pool.clone())
                .register(&vacation, manager, &nothing, &act)
                .await
                .unwrap();
            let registered = ExpectedHoursRead {
                absences: vec![vacation],
                ..nothing
            };
            let schedule = world.schedule(jose, "2026-10-01", FULL_WEEK);
            schedules
                .save(&schedule, manager, &registered, &act)
                .await
                .unwrap();
            let saved = ExpectedHoursRead {
                schedules: vec![schedule.clone()],
                ..registered
            };
            schedules
                .remove(&schedule, manager, &saved, &act)
                .await
                .unwrap();
            vacations.push(vacation.id());
        }

        let files = export_company(&pool, world.company_id).await.unwrap();

        let (jose, manager) = (world.jose.id(), world.manager_user);
        let schedules_csv = text(&files[7]);
        let lines: Vec<&str> = schedules_csv.lines().collect();
        assert_eq!(lines.len(), 2, "{schedules_csv}");
        assert!(lines[1].starts_with(&format!(
            "{jose};01/10/2026;8h00;8h00;8h00;8h00;8h00;4h00;0h00;{manager};"
        )));
        assert_eq!(lines[1].matches(&manager.to_string()).count(), 2);
        let absences_csv = text(&files[8]);
        let lines: Vec<&str> = absences_csv.lines().collect();
        assert_eq!(lines.len(), 2, "{absences_csv}");
        assert!(lines[1].starts_with(&format!(
            "{};{jose};Férias;19/10/2026;30/10/2026;{manager};",
            vacations[0]
        )));
        assert!(lines[1].ends_with(";;"));
    }

    #[sqlx::test(migrations = false)]
    async fn exports_only_the_companys_rows_with_the_marks_the_user_reads(pool: PgPool) {
        migrate(&pool).await;
        let world = World::new();
        let other = World::new();
        let employees = PgEmployeeRepository::new(pool.clone());
        let punches = PgTimePunchRepository::new(pool.clone());
        let closings = PgTimeSheetClosingRepository::new(pool.clone());
        let mut jose = world.jose.clone();
        jose.terminate(Some(date("2026-09-30")), None).unwrap();
        for employee in [&jose, &world.antonio, &other.jose] {
            employees
                .register(employee, &action(employee.id()))
                .await
                .unwrap();
        }
        let manager_punch = |employee: &crate::enterprise::entities::employee::Employee,
                             time: &str| {
            TimePunch::new(
                employee,
                PunchOrigin::Manager,
                Some(at(date("2026-09-16"), time)),
                at(date("2026-10-17"), "08:00"),
            )
            .unwrap()
        };
        let mut formula = manager_punch(&jose, "07:58");
        formula.choose_role(PunchRole::Entrada);
        let mine = manager_punch(&world.antonio, "07:00");
        let foreign = manager_punch(&other.jose, "07:00");
        for (punch, reason) in [
            (&formula, "=SOMA(A1)"),
            (&mine, "Esqueceu a entrada"),
            (&foreign, "Segredo da outra companhia"),
        ] {
            let adjustment =
                TimePunchAdjustment::new(punch, Adjustment::Add, Some(reason), world.manager_user)
                    .unwrap();
            punches
                .register(
                    punch,
                    Some(&adjustment),
                    Some(&[][..]),
                    None,
                    &action(punch.id()),
                )
                .await
                .unwrap();
        }
        formula.disregard().unwrap();
        let disregard = TimePunchAdjustment::new(
            &formula,
            Adjustment::Disregard,
            Some("Duplicada"),
            world.manager_user,
        )
        .unwrap();
        punches
            .save(&formula, Some(&disregard), &[], &action(formula.id()))
            .await
            .unwrap();
        let mut closing = TimeSheetClosing::new(
            NewClosing {
                company_id: world.company_id,
                employee_id: jose.id(),
                month: Month::parse("2026-09").unwrap(),
                signed_on: Some(date("2026-10-03")),
                closed_by: world.manager_user,
            },
            date("2026-10-03"),
        )
        .unwrap();
        let read = closings
            .sheet_read(world.company_id, jose.id())
            .await
            .unwrap();
        closings
            .register(&closing, read, &action(closing.id()))
            .await
            .unwrap();
        closing
            .reopen(world.manager_user, Some("Faltou conferir"))
            .unwrap();
        closings
            .save(&closing, &action(closing.id()))
            .await
            .unwrap();

        let files = export_company(&pool, world.company_id).await.unwrap();

        let employees_csv = text(&files[0]);
        assert_eq!(employees_csv.lines().count(), 3);
        assert!(employees_csv.contains(&format!(
            "{};{};Registrado;Operador de secador;01/03/2024;30/09/2026;{};",
            jose.id(),
            jose.partner_id(),
            world.jose_user
        )));
        assert!(employees_csv.contains(";Diarista;Colheita;01/06/2024;;"));
        assert!(!employees_csv.contains(&other.jose.id().to_string()));
        let punches_csv = text(&files[1]);
        assert_eq!(punches_csv.lines().count(), 3);
        assert!(punches_csv.contains(&format!(
            "{};{};16/09/2026 07:58:00;Gestor;Sim;",
            formula.id(),
            jose.id()
        )));
        assert!(punches_csv.contains(";16/09/2026 07:00:00;Gestor;Não;"));
        assert!(
            punches_csv
                .lines()
                .any(|line| line.starts_with(&formula.id().to_string())
                    && line.ends_with(";Entrada;;;;"))
        );
        assert!(!punches_csv.contains(&foreign.id().to_string()));
        let adjustments_csv = text(&files[2]);
        assert_eq!(adjustments_csv.lines().count(), 4);
        assert!(adjustments_csv.contains(";Desconsiderada;;;Duplicada;"));
        assert!(adjustments_csv.contains(";Inclusão;;16/09/2026 07:58:00;'=SOMA(A1);"));
        assert!(!adjustments_csv.contains("Segredo da outra companhia"));
        let closings_csv = text(&files[3]);
        assert_eq!(closings_csv.lines().count(), 2);
        assert!(closings_csv.contains(&format!(
            "{};{};09/2026;03/10/2026;{};",
            closing.id(),
            jose.id(),
            world.manager_user
        )));
        assert!(
            closings_csv
                .trim_end()
                .ends_with(&format!(";{};Faltou conferir", world.manager_user))
        );
    }
}
