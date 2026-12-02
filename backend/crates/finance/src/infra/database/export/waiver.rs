use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, kilograms};
use crate::enterprise::value_objects::waiver_shortfall::{
    LevelingCause, ShortfallChargeStatus, ShortfallOrigin,
};
use crate::infra::database::corrupt;

const ALLOCATIONS: &str = "financeiro/alocacoes_de_isencao_das_retiradas.csv";
const CHARGES: &str = "financeiro/cobrancas_de_isencao_excedida.csv";
const REDUCTIONS: &str = "financeiro/reducoes_das_cobrancas_de_isencao.csv";

fn end_reason_label(text: &str) -> &'static str {
    match text {
        "replaced" => "Substituída",
        "corrected" => "Corrigida",
        _ => "",
    }
}

fn status_label(status: ShortfallChargeStatus) -> &'static str {
    match status {
        ShortfallChargeStatus::Pending => "Pendente",
        ShortfallChargeStatus::Approved => "Aprovada",
        ShortfallChargeStatus::Dismissed => "Dispensada",
        ShortfallChargeStatus::Canceled => "Cancelada",
    }
}

fn origin_label(origin: ShortfallOrigin) -> &'static str {
    match origin {
        ShortfallOrigin::TicketUnlinked => "Ticket desvinculado",
        ShortfallOrigin::TicketCorrected => "Peso do ticket corrigido",
    }
}

fn uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map(CsvField::uuid).unwrap_or_default()
}

fn cause(text: Option<String>) -> Result<CsvField<'static>, RepositoryError> {
    Ok(match text {
        Some(text) => CsvField::text(text.parse::<LevelingCause>().map_err(corrupt)?.reason()),
        None => CsvField::default(),
    })
}

#[derive(FromRow)]
struct AllocationRow {
    id: Uuid,
    withdrawal_id: Uuid,
    service_contract_id: Uuid,
    quantity: i64,
    position: i16,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
    ended_at: Option<DateTime<Utc>>,
    ended_by: Option<Uuid>,
    end_reason: Option<String>,
    correction_note: Option<String>,
}

pub async fn allocations(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da retirada",
        "Id do contrato de serviço",
        "Quantidade isenta (kg)",
        "Posição",
        "Criada em",
        "Criada por",
        "Encerrada em",
        "Encerrada por",
        "Motivo do encerramento",
        "Nota da correção",
    ]);
    each_row(
        conn,
        "SELECT id, withdrawal_id, service_contract_id, quantity, position, created_at, created_by,
                ended_at, ended_by, end_reason, correction_note
         FROM finance.withdrawal_waiver_allocations
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &AllocationRow| row.id,
        |row: AllocationRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.withdrawal_id),
                CsvField::uuid(row.service_contract_id),
                kilograms(row.quantity),
                CsvField::integer(i64::from(row.position)),
                CsvField::date_time(row.created_at),
                uuid(row.created_by),
                row.ended_at.map(CsvField::date_time).unwrap_or_default(),
                uuid(row.ended_by),
                row.end_reason
                    .map(|reason| CsvField::text(end_reason_label(&reason)))
                    .unwrap_or_default(),
                row.correction_note.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ALLOCATIONS).map_err(corrupt)
}

#[derive(FromRow)]
struct ChargeRow {
    id: Uuid,
    service_contract_id: Uuid,
    partner_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    original_quantity: i64,
    origin: String,
    ticket_id: Uuid,
    fee_per_sack: Option<i64>,
    status: String,
    due_on: Option<NaiveDate>,
    decided_by: Option<Uuid>,
    decided_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    title_id: Option<Uuid>,
    cancel_cause: Option<String>,
    cancel_ticket_id: Option<Uuid>,
    cancel_withdrawal_id: Option<Uuid>,
    cancel_movement_id: Option<Uuid>,
    created_by: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub async fn charges(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato de serviço",
        "Id do cliente",
        "Id do produto",
        "Quantidade (kg)",
        "Quantidade original (kg)",
        "Origem",
        "Id do ticket",
        "Taxa por saca",
        "Situação",
        "Vencimento",
        "Decidida por",
        "Decidida em",
        "Motivo",
        "Id do título",
        "Causa do cancelamento",
        "Id do ticket do cancelamento",
        "Id da retirada do cancelamento",
        "Id do movimento do cancelamento",
        "Criada por",
        "Versão",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, service_contract_id, partner_id, product_id, quantity, original_quantity,
                origin, ticket_id, fee_per_sack, status, due_on, decided_by, decided_at, reason,
                title_id, cancel_cause, cancel_ticket_id, cancel_withdrawal_id,
                cancel_movement_id, created_by, version, created_at
         FROM finance.waiver_shortfall_charges
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ChargeRow| row.id,
        |row: ChargeRow| {
            let origin: ShortfallOrigin = row.origin.parse().map_err(corrupt)?;
            let status: ShortfallChargeStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.service_contract_id),
                CsvField::uuid(row.partner_id),
                CsvField::uuid(row.product_id),
                kilograms(row.quantity),
                kilograms(row.original_quantity),
                CsvField::text(origin_label(origin)),
                CsvField::uuid(row.ticket_id),
                row.fee_per_sack.map(CsvField::money).unwrap_or_default(),
                CsvField::text(status_label(status)),
                row.due_on.map(CsvField::date).unwrap_or_default(),
                uuid(row.decided_by),
                row.decided_at.map(CsvField::date_time).unwrap_or_default(),
                row.reason.map(CsvField::text).unwrap_or_default(),
                uuid(row.title_id),
                cause(row.cancel_cause)?,
                uuid(row.cancel_ticket_id),
                uuid(row.cancel_withdrawal_id),
                uuid(row.cancel_movement_id),
                uuid(row.created_by),
                CsvField::integer(row.version),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CHARGES).map_err(corrupt)
}

#[derive(FromRow)]
struct ReductionRow {
    id: Uuid,
    charge_id: Uuid,
    quantity_before: i64,
    quantity_after: i64,
    cause: String,
    ticket_id: Option<Uuid>,
    withdrawal_id: Option<Uuid>,
    movement_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    created_by: Option<Uuid>,
}

pub async fn reductions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da cobrança",
        "Quantidade antes (kg)",
        "Quantidade depois (kg)",
        "Causa",
        "Id do ticket",
        "Id da retirada",
        "Id do movimento",
        "Criada em",
        "Criada por",
    ]);
    each_row(
        conn,
        "SELECT id, charge_id, quantity_before, quantity_after, cause, ticket_id, withdrawal_id,
                movement_id, created_at, created_by
         FROM finance.waiver_shortfall_charge_reductions
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ReductionRow| row.id,
        |row: ReductionRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.charge_id),
                kilograms(row.quantity_before),
                kilograms(row.quantity_after),
                cause(Some(row.cause))?,
                uuid(row.ticket_id),
                uuid(row.withdrawal_id),
                uuid(row.movement_id),
                CsvField::date_time(row.created_at),
                uuid(row.created_by),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(REDUCTIONS).map_err(corrupt)
}
