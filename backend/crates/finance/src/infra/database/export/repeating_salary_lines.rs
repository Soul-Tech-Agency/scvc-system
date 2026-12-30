use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, percentage};
use crate::enterprise::value_objects::calendar::format_month;
use crate::infra::database::corrupt;
use crate::infra::database::salary_lines::RepeatingPeriodRow;

const CSV: &str = "financeiro/acrescimos_e_descontos_que_se_repetem.csv";

#[derive(FromRow)]
struct Row {
    employee_id: Uuid,
    periods: Json<Vec<RepeatingPeriodRow>>,
}

/// A row per line; a month from which nothing repeats any more has a row without a name.
pub async fn lines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do funcionário",
        "A partir de",
        "Nome",
        "Soma ou desconta",
        "Valor",
        "% do bruto",
        "Último mês",
        "Observação",
    ]);
    each_row(
        conn,
        "SELECT employee_id, periods
         FROM finance.repeating_salary_lines
         WHERE company_id = $1 AND employee_id > $2
         ORDER BY employee_id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &Row| row.employee_id,
        |row: Row| {
            for period in row.periods.0 {
                let start = || {
                    [
                        CsvField::uuid(row.employee_id),
                        CsvField::text(format_month(period.first_month)),
                    ]
                };
                if period.lines.is_empty() {
                    let [employee, from] = start();
                    csv.row([
                        employee,
                        from,
                        CsvField::default(),
                        CsvField::default(),
                        CsvField::default(),
                        CsvField::default(),
                        CsvField::default(),
                        CsvField::default(),
                    ]);
                }
                for line in &period.lines {
                    let [employee, from] = start();
                    csv.row([
                        employee,
                        from,
                        CsvField::text(line.name.clone()),
                        CsvField::text(if line.kind == "deduct" {
                            "Desconta"
                        } else {
                            "Soma"
                        }),
                        line.amount.map(CsvField::money).unwrap_or_default(),
                        line.rate.map(percentage).unwrap_or_default(),
                        line.last_month
                            .map(|month| CsvField::text(format_month(month)))
                            .unwrap_or_default(),
                        line.notes.clone().map(CsvField::text).unwrap_or_default(),
                    ]);
                }
            }
            Ok(())
        },
    )
    .await?;
    csv.finish(CSV).map_err(corrupt)
}
