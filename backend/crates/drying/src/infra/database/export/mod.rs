use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgPool;
use uuid::Uuid;

const COST_ITEMS: &str = "secagem/custo_da_secagem.csv";
const DRYERS: &str = "secagem/secadores.csv";
const SILOS: &str = "secagem/silos.csv";
const SHIFTS: &str = "secagem/turnos.csv";
const READINGS: &str = "secagem/leituras.csv";

fn corrupt(error: shared_kernel::DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut files = Vec::new();
    files.extend(cost_items(pool, company_id).await?);
    files.extend(dryers(pool, company_id).await?);
    files.extend(silos(pool, company_id).await?);
    files.extend(shifts(pool, company_id).await?);
    files.extend(readings(pool, company_id).await?);
    Ok(files)
}

fn optional_text(value: Option<&str>) -> CsvField<'_> {
    value.map_or_else(CsvField::empty, CsvField::text)
}

fn optional_uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map_or_else(CsvField::empty, CsvField::uuid)
}

fn optional_decimal(value: Option<Decimal>) -> CsvField<'static> {
    value.map_or_else(CsvField::empty, CsvField::decimal)
}

fn optional_date_time(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map_or_else(CsvField::empty, CsvField::date_time_seconds)
}

async fn cost_items(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Option<ExportEntry>, RepositoryError> {
    let rows: Vec<(i16, Uuid, i16)> = sqlx::query_as(
        "SELECT position, category_id, share FROM drying.cost_items
         WHERE company_id = $1
         ORDER BY position",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut csv = CsvWriter::new(["Posição", "Id da categoria", "Percentual"]);
    for (position, category_id, share) in rows {
        csv.row([
            CsvField::integer(i64::from(position) + 1),
            CsvField::uuid(category_id),
            CsvField::integer(i64::from(share)),
        ]);
    }
    Ok(Some(csv.finish(COST_ITEMS).map_err(corrupt)?))
}

type DryerRow = (
    Uuid,
    String,
    String,
    String,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
);

async fn dryers(pool: &PgPool, company_id: Uuid) -> Result<Option<ExportEntry>, RepositoryError> {
    let rows: Vec<DryerRow> = sqlx::query_as(
        "SELECT id, name, temperature_1_name, temperature_2_name, temperature_3_name,
                created_at, deleted_at
         FROM drying.dryers WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Temperatura 1",
        "Temperatura 2",
        "Temperatura 3",
        "Criado em",
        "Removido em",
    ]);
    for (id, name, first, second, third, created_at, deleted_at) in &rows {
        csv.row([
            CsvField::uuid(*id),
            CsvField::text(name.as_str()),
            CsvField::text(first.as_str()),
            CsvField::text(second.as_str()),
            CsvField::text(third.as_str()),
            CsvField::date_time_seconds(*created_at),
            optional_date_time(*deleted_at),
        ]);
    }
    Ok(Some(csv.finish(DRYERS).map_err(corrupt)?))
}

type SiloRow = (Uuid, String, DateTime<Utc>, Option<DateTime<Utc>>);

async fn silos(pool: &PgPool, company_id: Uuid) -> Result<Option<ExportEntry>, RepositoryError> {
    let rows: Vec<SiloRow> = sqlx::query_as(
        "SELECT id, name, created_at, deleted_at
         FROM drying.silos WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut csv = CsvWriter::new(["Id", "Nome", "Criado em", "Removido em"]);
    for (id, name, created_at, deleted_at) in &rows {
        csv.row([
            CsvField::uuid(*id),
            CsvField::text(name.as_str()),
            CsvField::date_time_seconds(*created_at),
            optional_date_time(*deleted_at),
        ]);
    }
    Ok(Some(csv.finish(SILOS).map_err(corrupt)?))
}

#[derive(sqlx::FromRow)]
struct ShiftRow {
    id: Uuid,
    dryer_id: Uuid,
    date: NaiveDate,
    period: String,
    operator_user_id: Uuid,
    helper_name: Option<String>,
    product_id: Option<Uuid>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn shifts(pool: &PgPool, company_id: Uuid) -> Result<Option<ExportEntry>, RepositoryError> {
    let rows: Vec<ShiftRow> = sqlx::query_as(
        "SELECT id, dryer_id, date, period, operator_user_id, helper_name, product_id, notes,
                created_at, deleted_at
         FROM drying.shifts WHERE company_id = $1
         ORDER BY date, period = 'night', created_at, id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut csv = CsvWriter::new([
        "Id",
        "Id do secador",
        "Data",
        "Turno",
        "Id do operador",
        "Ajudante",
        "Id do produto",
        "Observações",
        "Criado em",
        "Removido em",
    ]);
    for row in &rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.dryer_id),
            CsvField::date(row.date),
            CsvField::text(if row.period == "night" {
                "Noite"
            } else {
                "Dia"
            }),
            CsvField::uuid(row.operator_user_id),
            optional_text(row.helper_name.as_deref()),
            optional_uuid(row.product_id),
            optional_text(row.notes.as_deref()),
            CsvField::date_time_seconds(row.created_at),
            optional_date_time(row.deleted_at),
        ]);
    }
    Ok(Some(csv.finish(SHIFTS).map_err(corrupt)?))
}

#[derive(sqlx::FromRow)]
struct ReadingRow {
    id: Uuid,
    shift_id: Uuid,
    read_at: DateTime<Utc>,
    moisture_in: Option<Decimal>,
    moisture_out: Option<Decimal>,
    temperature_1: Option<Decimal>,
    temperature_2: Option<Decimal>,
    temperature_3: Option<Decimal>,
    silo_id: Option<Uuid>,
}

async fn readings(pool: &PgPool, company_id: Uuid) -> Result<Option<ExportEntry>, RepositoryError> {
    let rows: Vec<ReadingRow> = sqlx::query_as(
        "SELECT r.id, r.shift_id, r.read_at, r.moisture_in, r.moisture_out, r.temperature_1,
                r.temperature_2, r.temperature_3, r.silo_id
         FROM drying.readings r
         JOIN drying.shifts s ON s.id = r.shift_id
         WHERE s.company_id = $1
         ORDER BY r.read_at, r.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut csv = CsvWriter::new([
        "Id",
        "Id do turno",
        "Horário",
        "Umidade de entrada",
        "Umidade de saída",
        "Temperatura 1",
        "Temperatura 2",
        "Temperatura 3",
        "Id do silo",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.shift_id),
            CsvField::date_time_seconds(row.read_at),
            optional_decimal(row.moisture_in),
            optional_decimal(row.moisture_out),
            optional_decimal(row.temperature_1),
            optional_decimal(row.temperature_2),
            optional_decimal(row.temperature_3),
            optional_uuid(row.silo_id),
        ]);
    }
    Ok(Some(csv.finish(READINGS).map_err(corrupt)?))
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::DryingCostItemRepository;
    use crate::enterprise::entities::drying_cost_items::DryingCostItems;
    use crate::infra::database::cost_item_repository::PgDryingCostItemRepository;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn exports_the_cost_items_in_order_and_nothing_for_a_company_without_them(pool: PgPool) {
        migrate(&pool).await;
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (lenha, energia) = (Uuid::now_v7(), Uuid::now_v7());
        PgDryingCostItemRepository::new(pool.clone())
            .replace(
                &DryingCostItems::new(company, &[(lenha, 100), (energia, 80)]).unwrap(),
                &ActionPerformed::new(&Caller::system(None), "drying.test", "test", company),
            )
            .await
            .unwrap();

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path(), "secagem/custo_da_secagem.csv");
        assert_eq!(
            String::from_utf8(files[0].bytes().to_vec()).unwrap(),
            format!(
                "\u{feff}Posição;Id da categoria;Percentual\r\n1;{lenha};100\r\n2;{energia};80\r\n"
            )
        );
        assert!(export_company(&pool, other).await.unwrap().is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_log_with_removed_records_brasilia_times_and_decimals(pool: PgPool) {
        use crate::application::repositories::traits::{
            DryerRepository, ShiftRepository, SiloRepository,
        };
        use crate::enterprise::entities::dryer::Dryer;
        use crate::enterprise::entities::shift::{OpenShift, ReadingValues, Shift};
        use crate::enterprise::entities::silo::Silo;
        use crate::enterprise::value_objects::shift_period::ShiftPeriod;
        use crate::infra::database::dryer_repository::PgDryerRepository;
        use crate::infra::database::shift_repository::PgShiftRepository;
        use crate::infra::database::silo_repository::PgSiloRepository;

        migrate(&pool).await;
        let company = Uuid::now_v7();
        let action = |id| ActionPerformed::new(&Caller::system(None), "drying.test", "test", id);
        let dryer = Dryer::new(company, "Secador 1", None).unwrap();
        PgDryerRepository::new(pool.clone())
            .register(&dryer, &action(dryer.id()))
            .await
            .unwrap();
        let mut silo = Silo::new(company, "Silo 3").unwrap();
        let silos = PgSiloRepository::new(pool.clone());
        silos.register(&silo, &action(silo.id())).await.unwrap();
        let operator = Uuid::now_v7();
        let mut shift = Shift::open(
            company,
            OpenShift {
                dryer_id: dryer.id(),
                date: "2026-03-15".parse().unwrap(),
                period: ShiftPeriod::Night,
                operator_user_id: operator,
                helper_name: Some("João"),
                product_id: None,
                notes: Some("Chuva"),
            },
            "2026-03-15".parse().unwrap(),
        )
        .unwrap();
        let reading = shift
            .reading(
                Uuid::now_v7(),
                "2026-03-15T22:30:00Z".parse().unwrap(),
                &ReadingValues {
                    moisture_in: Some("18.5".parse().unwrap()),
                    moisture_out: None,
                    temperatures: [Some("85".parse().unwrap()), None, None],
                    silo_id: Some(silo.id()),
                },
                "2026-04-01T00:00:00Z".parse().unwrap(),
            )
            .unwrap();
        let reading_id = reading.id();
        shift.put_reading(reading);
        PgShiftRepository::new(pool.clone())
            .register(&shift, &[silo.id()], &action(shift.id()))
            .await
            .unwrap();
        silo.remove(chrono::Utc::now());
        silos.save(&silo, &action(silo.id())).await.unwrap();

        let files = export_company(&pool, company).await.unwrap();

        let paths: Vec<&str> = files.iter().map(ExportEntry::path).collect();
        assert_eq!(
            paths,
            [
                "secagem/secadores.csv",
                "secagem/silos.csv",
                "secagem/turnos.csv",
                "secagem/leituras.csv"
            ]
        );
        let text = |index: usize| String::from_utf8(files[index].bytes().to_vec()).unwrap();
        assert!(text(0).contains(&format!(
            "{};Secador 1;Temperatura 1;Temperatura 2;Temperatura 3;",
            dryer.id()
        )));
        assert!(!text(1).trim_end().ends_with(';'));
        assert!(text(2).contains(&format!(
            "{};{};15/03/2026;Noite;{operator};João;;Chuva;",
            shift.id(),
            dryer.id()
        )));
        assert!(text(3).contains(&format!(
            "{reading_id};{};15/03/2026 19:30:00;18,5;;85;;;{}\r\n",
            shift.id(),
            silo.id()
        )));
        assert!(
            export_company(&pool, Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
    }
}
