use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::each_row;
use crate::enterprise::value_objects::calendar::format_month;
use crate::infra::database::corrupt;

const CSV: &str = "financeiro/vales_descontados.csv";

#[derive(FromRow)]
struct Row {
    id: Uuid,
    parts: Json<Vec<Part>>,
}

#[derive(serde::Deserialize)]
struct Part {
    salary_id: Uuid,
    month: NaiveDate,
    amount: i64,
}

/// A row for each salary that took part of an advance, the one of its own month too.
pub async fn parts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id do vale", "Id do salário", "Mês do salário", "Valor"]);
    each_row(
        conn,
        "SELECT a.id, taken.parts
         FROM finance.employee_payments a
         CROSS JOIN LATERAL (
           SELECT jsonb_agg(jsonb_build_object('salary_id', s.id, 'month', s.reference_month,
                                               'amount', t.amount)
                            ORDER BY s.reference_month, s.id) AS parts
           FROM (SELECT a.deducted_from AS salary_id, a.deducted_amount AS amount
                 UNION ALL
                 SELECT p.salary_id, p.amount FROM finance.salary_advance_parts p
                 WHERE p.company_id = a.company_id AND p.advance_id = a.id) t
           JOIN finance.employee_payments s
             ON s.company_id = a.company_id AND s.id = t.salary_id
            AND s.kind = 'salary' AND s.status = 'registered'
           WHERE t.amount > 0) taken
         WHERE a.company_id = $1 AND a.id > $2 AND a.kind = 'advance'
           AND taken.parts IS NOT NULL
         ORDER BY a.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &Row| row.id,
        |row: Row| {
            for part in row.parts.0 {
                csv.row([
                    CsvField::uuid(row.id),
                    CsvField::uuid(part.salary_id),
                    CsvField::text(format_month(part.month)),
                    CsvField::money(part.amount),
                ]);
            }
            Ok(())
        },
    )
    .await?;
    csv.finish(CSV).map_err(corrupt)
}
