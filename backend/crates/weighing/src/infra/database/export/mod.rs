mod labels;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::value_objects::PartnerType;
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::enterprise::value_objects::deletion_reason::DeletionReasonCode;
use crate::enterprise::value_objects::direction::Direction;
use crate::enterprise::value_objects::manual_ticket::{ManualReason, manual_code};
use crate::enterprise::value_objects::scale_review::EventActorKind;
use crate::enterprise::value_objects::stock_status::StockStatus;

const SCALES: &str = "balanca/balancas.csv";
const TICKETS: &str = "balanca/tickets.csv";
const PARTICIPANTS: &str = "balanca/participantes_dos_tickets.csv";
const DISCOUNTS: &str = "balanca/descontos_dos_tickets.csv";
const CORRECTIONS: &str = "balanca/correcoes_dos_tickets.csv";
const REMOVALS: &str = "balanca/exclusoes_na_balanca_dos_tickets.csv";
const REMOVAL_EVENTS: &str = "balanca/historico_das_exclusoes_na_balanca.csv";
const CHANGES: &str = "balanca/alteracoes_na_balanca_dos_tickets.csv";
const REDOS: &str = "balanca/tickets_refeitos_na_balanca.csv";
const CODES: &str = "balanca/codigos_da_balanca.csv";
const LIST_SEPARATOR: &str = ", ";
const GRAMS: u8 = 3;

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    if !has_scales(&mut tx, company_id).await? {
        tx.commit().await?;
        return Ok(Vec::new());
    }
    let files = vec![
        scales(&mut tx, company_id).await?,
        tickets(&mut tx, company_id).await?,
        participants(&mut tx, company_id).await?,
        discounts(&mut tx, company_id).await?,
        corrections(&mut tx, company_id).await?,
        scale_removals(&mut tx, company_id).await?,
        scale_removal_events(&mut tx, company_id).await?,
        scale_changes(&mut tx, company_id).await?,
        scale_redos(&mut tx, company_id).await?,
        codes(&mut tx, company_id).await?,
    ];
    tx.commit().await?;
    Ok(files)
}

async fn has_scales(conn: &mut PgConnection, company_id: Uuid) -> Result<bool, RepositoryError> {
    let exists =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM weighing.scales WHERE company_id = $1)")
            .bind(company_id)
            .fetch_one(&mut *conn)
            .await?;
    Ok(exists)
}

#[derive(sqlx::FromRow)]
struct ScaleRow {
    id: Uuid,
    name: String,
    responsible_user_id: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    open_tickets_reported_at: Option<DateTime<Utc>>,
}

async fn scales(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ScaleRow> = sqlx::query_as(
        "SELECT id, name, responsible_user_id, created_at, deleted_at, open_tickets_reported_at
         FROM weighing.scales
         WHERE company_id = $1 AND kind = 'scale'
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Id do responsável",
        "Criada em",
        "Removida em",
        "Tickets em andamento recebidos em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::uuid(row.responsible_user_id),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
            row.open_tickets_reported_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
        ]);
    }
    csv.finish(SCALES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct TicketRow {
    id: Uuid,
    scale_id: Uuid,
    external_id: String,
    scale_code: String,
    direction: String,
    first_weighing_at: DateTime<Utc>,
    second_weighing_at: DateTime<Utc>,
    gross_weight_kg: i32,
    tare_weight_kg: i32,
    net_weight_kg: i32,
    discount_weight_grams: i64,
    final_weight_grams: i64,
    stock_weight_grams: Option<i64>,
    tractor_plate: Option<String>,
    trailer_plates: Vec<String>,
    product_alias_id: Option<Uuid>,
    product_name: Option<String>,
    third_party: bool,
    stock_status: String,
    stock_movement_id: Option<Uuid>,
    stock_rejection: Option<String>,
    harvest_id: Option<Uuid>,
    alerted_at: Option<DateTime<Utc>>,
    corrected: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    manual_number: Option<i64>,
    manual_reason: Option<String>,
    manual_reason_text: Option<String>,
    source_document: Option<String>,
    created_by_user_id: Option<Uuid>,
    not_posted_at: Option<DateTime<Utc>>,
    not_posted_by_user_id: Option<Uuid>,
    not_posted_reason: Option<String>,
    covered_by: Option<String>,
    covered_by_id: Option<Uuid>,
    covered_quantity_grams: Option<i64>,
    posted_anyway_for: Option<String>,
    removal_reason: Option<String>,
    removed_by_user_id: Option<Uuid>,
    single_discount_approved_at: Option<DateTime<Utc>>,
    single_discount_approved_by_user_id: Option<Uuid>,
    single_discount_reason: Option<String>,
    without_harvest: bool,
    weight_checked_at: Option<DateTime<Utc>>,
    weight_checked_by_user_id: Option<Uuid>,
    approval_decided_at: Option<DateTime<Utc>>,
    approval_decided_by_user_id: Option<Uuid>,
    approval_refusal_reason: Option<String>,
}

const MANUAL_SCALE: &str = "Ticket manual";

async fn tickets(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<TicketRow> = sqlx::query_as(
        "SELECT t.id, t.scale_id, t.external_id, t.scale_code, t.direction, t.first_weighing_at,
                t.second_weighing_at, t.gross_weight_kg, t.tare_weight_kg, t.net_weight_kg,
                t.discount_weight_grams, t.final_weight_grams, k.stock_weight_grams,
                t.tractor_plate, t.trailer_plates,
                p.alias_id AS product_alias_id, p.name AS product_name, t.third_party,
                k.stock_status, k.stock_movement_id, k.stock_rejection, k.harvest_id, k.alerted_at,
                EXISTS (
                  SELECT 1 FROM weighing.ticket_corrections c WHERE c.ticket_id = t.id
                ) AS corrected,
                t.created_at, t.deleted_at, m.number AS manual_number,
                m.reason AS manual_reason, m.reason_text AS manual_reason_text,
                m.source_document, m.created_by_user_id, k.not_posted_at,
                k.not_posted_by_user_id, k.not_posted_reason, k.covered_by, k.covered_by_id,
                k.covered_quantity_grams, k.posted_anyway_for, t.removal_reason,
                t.removed_by_user_id, t.single_discount_approved_at,
                t.single_discount_approved_by_user_id, t.single_discount_reason,
                (k.without_harvest AND k.harvest_id IS NULL) AS without_harvest,
                t.weight_checked_at, t.weight_checked_by_user_id, m.approval_decided_at,
                m.approval_decided_by_user_id, m.approval_refusal_reason
         FROM weighing.tickets t
         JOIN weighing.ticket_stock k ON k.ticket_id = t.id
         LEFT JOIN weighing.ticket_products p ON p.ticket_id = t.id
         LEFT JOIN weighing.manual_tickets m ON m.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da balança",
        "ID na balança",
        "Código do ticket",
        "Sentido",
        "Data da 1ª pesagem",
        "Data da 2ª pesagem",
        "Peso bruto (kg)",
        "Tara (kg)",
        "Peso líquido (kg)",
        "Descontos (kg)",
        "Peso final (kg)",
        "Peso lançado no estoque (kg)",
        "Placa do cavalo",
        "Placas da carreta",
        "Id do código do produto",
        "Produto",
        "Pesagem avulsa",
        "Situação no estoque",
        "Id do movimento do estoque",
        "Recusa do estoque",
        "Id da safra",
        "Último aviso em",
        "Corrigido",
        "Recebido em",
        "Removido em",
        "Origem",
        "Número manual",
        "Motivo do ticket manual",
        "Nº do documento de origem",
        "Lançado por",
        "Marcado «Não lançar» em",
        "Marcado «Não lançar» por",
        "Motivo de não lançar",
        "Coberto por",
        "Id da saída que cobre",
        "Quantidade coberta (kg)",
        "Lançado mesmo assim para",
        "Motivo da remoção",
        "Removido por",
        "Desconto único conferido em",
        "Desconto único conferido por",
        "Motivo do desconto único",
        "Escolhido sem safra",
        "Peso conferido em",
        "Peso conferido por",
        "Aprovado ou recusado em",
        "Aprovado ou recusado por",
        "Motivo da recusa na aprovação",
    ]);
    for row in rows {
        let direction: Direction = row.direction.parse().map_err(corrupt)?;
        let status: StockStatus = row.stock_status.parse().map_err(corrupt)?;
        let reason = row
            .manual_reason
            .as_deref()
            .map(|code| ManualReason::restore(code, row.manual_reason_text.clone()))
            .transpose()
            .map_err(corrupt)?;
        let manual = row.manual_number.is_some();
        csv.row([
            CsvField::uuid(row.id),
            if manual {
                CsvField::default()
            } else {
                CsvField::uuid(row.scale_id)
            },
            CsvField::text(row.external_id),
            CsvField::text(row.scale_code),
            CsvField::text(labels::direction(direction)),
            CsvField::date_time(row.first_weighing_at),
            CsvField::date_time(row.second_weighing_at),
            CsvField::integer(i64::from(row.gross_weight_kg)),
            CsvField::integer(i64::from(row.tare_weight_kg)),
            CsvField::integer(i64::from(row.net_weight_kg)),
            CsvField::quantity(row.discount_weight_grams, GRAMS),
            CsvField::quantity(row.final_weight_grams, GRAMS),
            row.stock_weight_grams
                .map(|grams| CsvField::quantity(grams, GRAMS))
                .unwrap_or_default(),
            row.tractor_plate.map(CsvField::text).unwrap_or_default(),
            CsvField::text(row.trailer_plates.join(LIST_SEPARATOR)),
            row.product_alias_id.map(CsvField::uuid).unwrap_or_default(),
            row.product_name.map(CsvField::text).unwrap_or_default(),
            CsvField::boolean(row.third_party),
            CsvField::text(labels::stock_status(status, row.stock_rejection.as_deref())),
            row.stock_movement_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.stock_rejection
                .as_deref()
                .map(|code| CsvField::text(labels::stock_rejection(code)))
                .unwrap_or_default(),
            row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
            row.alerted_at.map(CsvField::date_time).unwrap_or_default(),
            CsvField::boolean(row.corrected),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
            CsvField::text(if manual { "Manual" } else { "Balança" }),
            row.manual_number
                .map(|number| CsvField::text(manual_code(number)))
                .unwrap_or_default(),
            reason
                .map(|reason| CsvField::text(reason.label()))
                .unwrap_or_default(),
            row.source_document.map(CsvField::text).unwrap_or_default(),
            row.created_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.not_posted_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.not_posted_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.not_posted_reason
                .map(CsvField::text)
                .unwrap_or_default(),
            row.covered_by
                .as_deref()
                .map(|kind| CsvField::text(labels::covered_by(kind)))
                .unwrap_or_default(),
            row.covered_by_id.map(CsvField::uuid).unwrap_or_default(),
            row.covered_quantity_grams
                .map(|grams| CsvField::quantity(grams, GRAMS))
                .unwrap_or_default(),
            row.posted_anyway_for
                .map(CsvField::text)
                .unwrap_or_default(),
            row.removal_reason.map(CsvField::text).unwrap_or_default(),
            row.removed_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.single_discount_approved_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.single_discount_approved_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.single_discount_reason
                .map(CsvField::text)
                .unwrap_or_default(),
            CsvField::boolean(row.without_harvest),
            row.weight_checked_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.weight_checked_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.approval_decided_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.approval_decided_by_user_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.approval_refusal_reason
                .map(CsvField::text)
                .unwrap_or_default(),
        ]);
    }
    csv.finish(TICKETS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ParticipantRow {
    ticket_id: Uuid,
    partner_type: String,
    alias_id: Uuid,
    name: Option<String>,
}

async fn participants(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ParticipantRow> = sqlx::query_as(
        "SELECT p.ticket_id, p.partner_type, p.alias_id, p.name
         FROM weighing.tickets t
         JOIN weighing.ticket_participants p ON p.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id,
                  array_position(
                    ARRAY['producer', 'customer', 'carrier', 'driver', 'grain_merchant'],
                    p.partner_type)",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do ticket",
        "Papel",
        "Id do código do participante",
        "Nome",
    ]);
    for row in rows {
        let partner_type: PartnerType = row.partner_type.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.ticket_id),
            CsvField::text(labels::partner_type(partner_type)),
            CsvField::uuid(row.alias_id),
            row.name.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(PARTICIPANTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct DiscountRow {
    ticket_id: Uuid,
    alias_id: Uuid,
    name: Option<String>,
    measured_value: Option<Decimal>,
    discount_percentage: Option<Decimal>,
    weight_grams: i64,
}

async fn discounts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<DiscountRow> = sqlx::query_as(
        "SELECT d.ticket_id, d.alias_id, d.name, d.measured_value, d.discount_percentage,
                d.weight_grams
         FROM weighing.tickets t
         JOIN weighing.ticket_discounts d ON d.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id, d.position",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do ticket",
        "Id do código do desconto",
        "Desconto",
        "Medido",
        "Percentual",
        "Peso descontado (kg)",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.ticket_id),
            CsvField::uuid(row.alias_id),
            row.name.map(CsvField::text).unwrap_or_default(),
            row.measured_value
                .map(CsvField::decimal)
                .unwrap_or_default(),
            row.discount_percentage
                .map(CsvField::decimal)
                .unwrap_or_default(),
            CsvField::quantity(row.weight_grams, GRAMS),
        ]);
    }
    csv.finish(DISCOUNTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct CorrectionRow {
    ticket_id: Uuid,
    corrected_at: DateTime<Utc>,
    user_id: Option<Uuid>,
    reason: String,
    fields: Vec<String>,
}

async fn corrections(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CorrectionRow> = sqlx::query_as(
        "SELECT c.ticket_id, c.corrected_at, c.user_id, c.reason, c.fields
         FROM weighing.tickets t
         JOIN weighing.ticket_corrections c ON c.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id, c.corrected_at",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do ticket",
        "Corrigido em",
        "Id do usuário",
        "O que mudou",
        "Motivo",
    ]);
    for row in rows {
        let fields: Vec<&str> = row
            .fields
            .iter()
            .map(|field| labels::correction_field(field))
            .collect();
        csv.row([
            CsvField::uuid(row.ticket_id),
            CsvField::date_time_seconds(row.corrected_at),
            row.user_id.map_or_else(CsvField::empty, CsvField::uuid),
            CsvField::text(fields.join(LIST_SEPARATOR)),
            CsvField::text(row.reason),
        ]);
    }
    csv.finish(CORRECTIONS).map_err(corrupt)
}

fn parsed<T: std::str::FromStr<Err = DomainError>>(text: &str) -> Result<T, RepositoryError> {
    text.parse().map_err(corrupt)
}

fn reason_label(code: Option<&str>) -> Result<CsvField<'static>, RepositoryError> {
    code.map(|code| {
        parsed::<DeletionReasonCode>(code).map(|code| CsvField::text(labels::deletion_reason(code)))
    })
    .transpose()
    .map(Option::unwrap_or_default)
}

#[derive(sqlx::FromRow)]
struct ScaleRemovalRow {
    id: Uuid,
    ticket_id: Uuid,
    status: String,
    outcome: String,
    reasons: Vec<String>,
    detected_at: DateTime<Utc>,
    removed_at_scale_at: Option<DateTime<Utc>>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    returned_at: Option<DateTime<Utc>>,
    reason: Option<String>,
    reason_note: Option<String>,
    reason_set_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct ScaleChangeRow {
    id: Uuid,
    ticket_id: Uuid,
    status: String,
    fields: Vec<String>,
    changes: String,
    reasons: Vec<String>,
    detected_at: DateTime<Utc>,
    changed_at_scale_at: Option<DateTime<Utc>>,
    automatic: bool,
    reversed_at: Option<DateTime<Utc>>,
    applied_at: Option<DateTime<Utc>>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
    decision_reason: Option<String>,
}

fn optional_time(at: Option<DateTime<Utc>>) -> CsvField<'static> {
    at.map_or_else(CsvField::empty, CsvField::date_time_seconds)
}

async fn scale_changes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ScaleChangeRow> = sqlx::query_as(
        "SELECT g.id, g.ticket_id, g.status,
                ARRAY(SELECT c->>'field' FROM jsonb_array_elements(g.changes) AS c) AS fields,
                g.changes::text AS changes, g.reasons, g.detected_at, g.changed_at_scale_at,
                g.automatic, g.reversed_at, g.applied_at, g.resolved_at, g.resolved_by_user_id,
                g.decision_reason
         FROM weighing.tickets t
         JOIN weighing.ticket_scale_changes g ON g.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id, g.detected_at, g.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da alteração",
        "Id do ticket",
        "Situação",
        "Campos alterados",
        "Antes e depois",
        "Motivos da revisão",
        "Detectado em",
        "Alterado na balança em",
        "Automático",
        "Estornado em",
        "Aplicado em",
        "Decidido em",
        "Id do usuário que decidiu",
        "Motivo da decisão",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.ticket_id),
            CsvField::text(row.status),
            CsvField::text(row.fields.join(LIST_SEPARATOR)),
            CsvField::text(row.changes),
            CsvField::text(row.reasons.join(LIST_SEPARATOR)),
            CsvField::date_time_seconds(row.detected_at),
            optional_time(row.changed_at_scale_at),
            CsvField::text(if row.automatic { "Sim" } else { "Não" }),
            optional_time(row.reversed_at),
            optional_time(row.applied_at),
            optional_time(row.resolved_at),
            row.resolved_by_user_id
                .map_or_else(CsvField::empty, CsvField::uuid),
            row.decision_reason
                .map_or_else(CsvField::empty, CsvField::text),
        ]);
    }
    csv.finish(CHANGES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ScaleRedoRow {
    id: Uuid,
    old_ticket_id: Uuid,
    new_ticket_id: Uuid,
    status: String,
    matched_on: Vec<String>,
    suggested_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
    resolved_by_user_id: Option<Uuid>,
}

async fn scale_redos(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ScaleRedoRow> = sqlx::query_as(
        "SELECT d.id, d.old_ticket_id, d.new_ticket_id, d.status, d.matched_on, d.suggested_at,
                d.resolved_at, d.resolved_by_user_id
         FROM weighing.ticket_scale_redos d
         JOIN weighing.tickets t ON t.id = d.old_ticket_id
         WHERE t.company_id = $1
         ORDER BY d.suggested_at, d.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da ligação",
        "Id do ticket excluído",
        "Id do novo ticket",
        "Situação",
        "Critérios",
        "Sugerido em",
        "Decidido em",
        "Id do usuário que decidiu",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.old_ticket_id),
            CsvField::uuid(row.new_ticket_id),
            CsvField::text(row.status),
            CsvField::text(row.matched_on.join(LIST_SEPARATOR)),
            CsvField::date_time_seconds(row.suggested_at),
            optional_time(row.resolved_at),
            row.resolved_by_user_id
                .map_or_else(CsvField::empty, CsvField::uuid),
        ]);
    }
    csv.finish(REDOS).map_err(corrupt)
}

async fn scale_removals(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ScaleRemovalRow> = sqlx::query_as(
        "SELECT r.id, r.ticket_id, r.status, r.outcome, r.reasons, r.detected_at,
                r.removed_at_scale_at, r.resolved_at, r.resolved_by_user_id, r.reversed_at,
                r.returned_at, r.reason, r.reason_note, r.reason_set_at
         FROM weighing.tickets t
         JOIN weighing.ticket_scale_removals r ON r.ticket_id = t.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id, r.detected_at",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da exclusão",
        "Id do ticket",
        "Situação",
        "Resultado",
        "Motivos da revisão",
        "Detectado em",
        "Excluído na balança em",
        "Decidido em",
        "Id do usuário que decidiu",
        "Estornado em",
        "Voltou na balança em",
        "Motivo da exclusão",
        "Texto do motivo",
        "Motivo informado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.ticket_id),
            CsvField::text(labels::scale_removal_status(parsed(&row.status)?)),
            CsvField::text(labels::removal_outcome(parsed(&row.outcome)?)),
            CsvField::text(row.reasons.join(LIST_SEPARATOR)),
            CsvField::date_time_seconds(row.detected_at),
            row.removed_at_scale_at
                .map_or_else(CsvField::empty, CsvField::date_time_seconds),
            row.resolved_at
                .map_or_else(CsvField::empty, CsvField::date_time_seconds),
            row.resolved_by_user_id
                .map_or_else(CsvField::empty, CsvField::uuid),
            row.reversed_at
                .map_or_else(CsvField::empty, CsvField::date_time_seconds),
            row.returned_at
                .map_or_else(CsvField::empty, CsvField::date_time_seconds),
            reason_label(row.reason.as_deref())?,
            row.reason_note.map(CsvField::text).unwrap_or_default(),
            row.reason_set_at
                .map_or_else(CsvField::empty, CsvField::date_time_seconds),
        ]);
    }
    csv.finish(REMOVALS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct ScaleRemovalEventRow {
    episode_id: Uuid,
    at: DateTime<Utc>,
    kind: String,
    actor_kind: String,
    user_id: Option<Uuid>,
    reason: Option<String>,
    reason_note: Option<String>,
}

async fn scale_removal_events(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ScaleRemovalEventRow> = sqlx::query_as(
        "SELECT e.episode_id, e.at, e.kind, e.actor_kind, e.user_id,
                e.data->>'reason' AS reason, e.data->>'reason_note' AS reason_note
         FROM weighing.tickets t
         JOIN weighing.ticket_scale_removals r ON r.ticket_id = t.id
         JOIN weighing.ticket_scale_removal_events e ON e.episode_id = r.id
         WHERE t.company_id = $1
         ORDER BY t.second_weighing_at, t.id, r.detected_at, e.at, e.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da exclusão",
        "Em",
        "O que aconteceu",
        "Quem",
        "Id do usuário",
        "Motivo da exclusão",
        "Texto do motivo",
    ]);
    for row in rows {
        let actor = match parsed::<EventActorKind>(&row.actor_kind)? {
            EventActorKind::User => "Usuário",
            EventActorKind::System => "Sistema",
            EventActorKind::Integration => "Balança",
        };
        csv.row([
            CsvField::uuid(row.episode_id),
            CsvField::date_time_seconds(row.at),
            CsvField::text(labels::removal_event(parsed(&row.kind)?)),
            CsvField::text(actor),
            row.user_id.map_or_else(CsvField::empty, CsvField::uuid),
            reason_label(row.reason.as_deref())?,
            row.reason_note.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(REMOVAL_EVENTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct CodeRow {
    kind: String,
    id: Uuid,
    scale_id: Uuid,
    partner_type: Option<String>,
    external_id: String,
    name: Option<String>,
    partner_id: Option<Uuid>,
    own_stock: Option<bool>,
    product_id: Option<Uuid>,
    moisture: Option<bool>,
    no_stock: Option<bool>,
    impurity: Option<bool>,
    created_at: DateTime<Utc>,
    moisture_before: Option<String>,
    manual: bool,
}

async fn codes(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CodeRow> = sqlx::query_as(
        "SELECT codes.kind, codes.id, codes.scale_id, codes.partner_type, codes.external_id,
                codes.name, codes.partner_id, codes.own_stock, codes.product_id, codes.moisture,
                codes.no_stock, codes.impurity, codes.created_at, codes.moisture_before,
                s.kind = 'manual' AS manual
         FROM (
           SELECT 1 AS kind_order, 'participant' AS kind, id, scale_id, partner_type, external_id,
                  name, partner_id, own_stock, NULL::uuid AS product_id, NULL::boolean AS moisture,
                  NULL::boolean AS no_stock, NULL::boolean AS impurity, created_at,
                  NULL::text AS moisture_before
           FROM weighing.participant_aliases
           WHERE company_id = $1
           UNION ALL
           SELECT 2, 'product', id, scale_id, NULL, external_id, name, NULL, NULL, product_id,
                  NULL, no_stock, NULL, created_at, NULL
           FROM weighing.product_aliases
           WHERE company_id = $1
           UNION ALL
           SELECT 3, 'discount', id, scale_id, NULL, external_id, name, NULL, NULL, NULL,
                  moisture, NULL, impurity, created_at,
                  (SELECT string_agg(
                            CASE WHEN c.moisture_before THEN 'Sim' ELSE 'Não' END || ' até ' ||
                              to_char(c.changed_at AT TIME ZONE 'America/Sao_Paulo',
                                      'DD/MM/YYYY HH24:MI'),
                            ', ' ORDER BY c.changed_at)
                   FROM weighing.discount_moisture_changes c
                   WHERE c.alias_id = discount_aliases.id)
           FROM weighing.discount_aliases
           WHERE company_id = $1
         ) codes
         JOIN weighing.scales s ON s.id = codes.scale_id
         ORDER BY codes.kind_order, codes.created_at, codes.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da balança",
        "Tipo",
        "Papel",
        "Código",
        "Nome",
        "Id do parceiro",
        "Estoque da companhia",
        "Id do produto",
        "Criado em",
        "Umidade",
        "Não vai ao estoque",
        "Impureza",
        "Umidade antes",
    ]);
    for row in rows {
        let kind = labels::code_kind(&row.kind).ok_or_else(|| {
            corrupt(DomainError::Invalid {
                field: "kind",
                message: "Tipo de código da balança inválido.".to_string(),
            })
        })?;
        let partner_type = row
            .partner_type
            .as_deref()
            .map(str::parse::<PartnerType>)
            .transpose()
            .map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            if row.manual {
                CsvField::text(MANUAL_SCALE)
            } else {
                CsvField::uuid(row.scale_id)
            },
            CsvField::text(kind),
            partner_type
                .map(|partner_type| CsvField::text(labels::partner_type(partner_type)))
                .unwrap_or_default(),
            CsvField::text(row.external_id),
            row.name.map(CsvField::text).unwrap_or_default(),
            row.partner_id.map(CsvField::uuid).unwrap_or_default(),
            row.own_stock.map(CsvField::boolean).unwrap_or_default(),
            row.product_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            if row.moisture == Some(true) {
                CsvField::text("Umidade")
            } else {
                CsvField::default()
            },
            if row.no_stock == Some(true) {
                CsvField::text("Sim")
            } else {
                CsvField::default()
            },
            if row.impurity == Some(true) {
                CsvField::text("Impureza")
            } else {
                CsvField::default()
            },
            row.moisture_before.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(CODES).map_err(corrupt)
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use rust_decimal::Decimal;
    use shared_kernel::RepositoryError;
    use shared_kernel::export::ExportEntry;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::export_company;
    use crate::infra::database::testing::migrate;

    const BOM: &str = "\u{feff}";

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn csv(lines: &[String]) -> String {
        format!("{BOM}{}\r\n", lines.join("\r\n"))
    }

    fn file(entries: &[ExportEntry], path: &str) -> String {
        let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    }

    fn first_column(text: &str) -> Vec<String> {
        text.trim_start_matches(BOM)
            .split("\r\n")
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| line.split(';').next().unwrap().to_string())
            .collect()
    }

    fn lines(text: &str) -> Vec<&str> {
        text.trim_start_matches(BOM)
            .split("\r\n")
            .filter(|line| !line.is_empty())
            .collect()
    }

    fn contents(entries: &[ExportEntry]) -> Vec<(String, Vec<u8>)> {
        entries
            .iter()
            .map(|entry| (entry.path().to_string(), entry.bytes().to_vec()))
            .collect()
    }

    struct ParticipantCode<'a> {
        partner_type: &'a str,
        external_id: &'a str,
        name: Option<&'a str>,
        partner_id: Option<Uuid>,
        own_stock: bool,
    }

    #[derive(Default)]
    struct TicketSeed<'a> {
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &'a str,
        scale_code: &'a str,
        direction: &'a str,
        weights: (i32, i32, i64),
        weighings: (&'a str, &'a str),
        tractor_plate: Option<&'a str>,
        trailer_plates: Vec<&'a str>,
        product: Option<(Option<&'a str>, Uuid)>,
        third_party: bool,
        stock_status: &'a str,
        stock_movement_id: Option<Uuid>,
        stock_rejection: Option<&'a str>,
        harvest_id: Option<Uuid>,
        stock_weight_grams: Option<i64>,
        alerted_at: Option<&'a str>,
        created_at: &'a str,
        deleted_at: Option<&'a str>,
    }

    struct Seed<'a> {
        pool: &'a PgPool,
    }

    impl Seed<'_> {
        async fn scale(
            &self,
            company_id: Uuid,
            name: &str,
            responsible_user_id: Uuid,
            created_at: &str,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.scales
                   (id, company_id, name, responsible_user_id, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(responsible_user_id)
            .bind(at(created_at))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn participant_code(
            &self,
            (company_id, scale_id): (Uuid, Uuid),
            code: ParticipantCode<'_>,
            created_at: &str,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.participant_aliases
                   (id, company_id, scale_id, partner_type, external_id, name, normalized_name,
                    partner_id, own_stock, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, '', $7, $8, $9)",
            )
            .bind(id)
            .bind(company_id)
            .bind(scale_id)
            .bind(code.partner_type)
            .bind(code.external_id)
            .bind(code.name)
            .bind(code.partner_id)
            .bind(code.own_stock)
            .bind(at(created_at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn product_code(
            &self,
            (company_id, scale_id): (Uuid, Uuid),
            (external_id, name): (&str, Option<&str>),
            product_id: Option<Uuid>,
            created_at: &str,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.product_aliases
                   (id, company_id, scale_id, external_id, name, normalized_name, product_id,
                    created_at)
                 VALUES ($1, $2, $3, $4, $5, '', $6, $7)",
            )
            .bind(id)
            .bind(company_id)
            .bind(scale_id)
            .bind(external_id)
            .bind(name)
            .bind(product_id)
            .bind(at(created_at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn discount_code(
            &self,
            (company_id, scale_id): (Uuid, Uuid),
            (external_id, name): (&str, Option<&str>),
            created_at: &str,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO weighing.discount_aliases
                   (id, company_id, scale_id, external_id, name, normalized_name, created_at)
                 VALUES ($1, $2, $3, $4, $5, '', $6)",
            )
            .bind(id)
            .bind(company_id)
            .bind(scale_id)
            .bind(external_id)
            .bind(name)
            .bind(at(created_at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn ticket(&self, seed: TicketSeed<'_>) -> Uuid {
            let id = Uuid::now_v7();
            let (tare, gross, discount) = seed.weights;
            sqlx::query(
                "INSERT INTO weighing.tickets
                   (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                    gross_weight_kg, discount_weight_grams, first_weighing_at, second_weighing_at,
                    tractor_plate, trailer_plates, third_party, sent_fingerprint, created_at,
                    deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 'f', $15,
                         $16)",
            )
            .bind(id)
            .bind(seed.company_id)
            .bind(seed.scale_id)
            .bind(seed.external_id)
            .bind(seed.scale_code)
            .bind(seed.direction)
            .bind(tare)
            .bind(gross)
            .bind(discount)
            .bind(at(seed.weighings.0))
            .bind(at(seed.weighings.1))
            .bind(seed.tractor_plate)
            .bind(seed.trailer_plates)
            .bind(seed.third_party)
            .bind(at(seed.created_at))
            .bind(seed.deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO weighing.ticket_stock
                   (ticket_id, stock_status, stock_movement_id, stock_rejection, harvest_id,
                    stock_weight_grams, alerted_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(id)
            .bind(seed.stock_status)
            .bind(seed.stock_movement_id)
            .bind(seed.stock_rejection)
            .bind(seed.harvest_id)
            .bind(seed.stock_weight_grams)
            .bind(seed.alerted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            if let Some((name, alias_id)) = seed.product {
                sqlx::query(
                    "INSERT INTO weighing.ticket_products (ticket_id, name, alias_id)
                     VALUES ($1, $2, $3)",
                )
                .bind(id)
                .bind(name)
                .bind(alias_id)
                .execute(self.pool)
                .await
                .unwrap();
            }
            id
        }

        async fn participant(
            &self,
            ticket_id: Uuid,
            partner_type: &str,
            name: Option<&str>,
            alias_id: Uuid,
        ) {
            sqlx::query(
                "INSERT INTO weighing.ticket_participants (ticket_id, partner_type, name, alias_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(ticket_id)
            .bind(partner_type)
            .bind(name)
            .bind(alias_id)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn discount(
            &self,
            (ticket_id, alias_id, position): (Uuid, Uuid, i16),
            name: Option<&str>,
            (measured_value, discount_percentage): (Option<&str>, Option<&str>),
            weight_grams: i64,
        ) {
            sqlx::query(
                "INSERT INTO weighing.ticket_discounts
                   (ticket_id, alias_id, position, name, measured_value, discount_percentage,
                    weight_grams)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(ticket_id)
            .bind(alias_id)
            .bind(position)
            .bind(name)
            .bind(measured_value.map(|value| value.parse::<Decimal>().unwrap()))
            .bind(discount_percentage.map(|value| value.parse::<Decimal>().unwrap()))
            .bind(weight_grams)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn correction(
            &self,
            ticket_id: Uuid,
            corrected_at: &str,
            user_id: Uuid,
            reason: &str,
            fields: &[&str],
        ) {
            sqlx::query(
                "INSERT INTO weighing.ticket_corrections
                   (ticket_id, corrected_at, user_id, reason, fields)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(ticket_id)
            .bind(at(corrected_at))
            .bind(user_id)
            .bind(reason)
            .bind(fields)
            .execute(self.pool)
            .await
            .unwrap();
        }
    }

    struct Scenario {
        company: Uuid,
        other: Uuid,
        responsible: Uuid,
        former: Uuid,
        ana: Uuid,
        bruno: Uuid,
        marcos_partner: Uuid,
        buyer_partner: Uuid,
        soy_product: Uuid,
        corn_product: Uuid,
        movement: Uuid,
        harvest: Uuid,
        matriz: Uuid,
        old_scale: Uuid,
        other_scale: Uuid,
        marcos: Uuid,
        own: Uuid,
        driver: Uuid,
        buyer: Uuid,
        corn: Uuid,
        soy: Uuid,
        nameless_product: Uuid,
        moisture: Uuid,
        nameless_discount: Uuid,
        other_codes: [Uuid; 3],
        posted: Uuid,
        third: Uuid,
        rejected: Uuid,
        reverted: Uuid,
        awaiting: Uuid,
        foreign: Uuid,
    }

    async fn scenario(pool: &PgPool) -> Scenario {
        migrate(pool).await;
        let seed = Seed { pool };
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (responsible, former) = (Uuid::now_v7(), Uuid::now_v7());
        let (ana, bruno) = (Uuid::now_v7(), Uuid::now_v7());
        let (marcos_partner, buyer_partner) = (Uuid::now_v7(), Uuid::now_v7());
        let (soy_product, corn_product) = (Uuid::now_v7(), Uuid::now_v7());
        let (movement, harvest) = (Uuid::now_v7(), Uuid::now_v7());

        let matriz = seed
            .scale(
                company,
                "Balança da matriz",
                responsible,
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let old_scale = seed
            .scale(
                company,
                "Balança velha",
                former,
                "2026-03-01T12:05:00Z",
                Some("2026-03-20T15:30:00Z"),
            )
            .await;
        let other_scale = seed
            .scale(
                other,
                "Balança da matriz",
                responsible,
                "2026-03-01T11:00:00Z",
                None,
            )
            .await;

        let here = (company, matriz);
        let moisture = seed
            .discount_code(here, ("1", Some("Umidade")), "2026-03-02T11:00:00Z")
            .await;
        let marcos = seed
            .participant_code(
                here,
                ParticipantCode {
                    partner_type: "producer",
                    external_id: "15",
                    name: Some("Marcos"),
                    partner_id: Some(marcos_partner),
                    own_stock: false,
                },
                "2026-03-02T12:00:00Z",
            )
            .await;
        let own = seed
            .participant_code(
                here,
                ParticipantCode {
                    partner_type: "producer",
                    external_id: "1",
                    name: Some("Armazém próprio"),
                    partner_id: None,
                    own_stock: true,
                },
                "2026-03-02T12:01:00Z",
            )
            .await;
        let driver = seed
            .participant_code(
                here,
                ParticipantCode {
                    partner_type: "driver",
                    external_id: "41",
                    name: None,
                    partner_id: None,
                    own_stock: false,
                },
                "2026-03-02T12:02:00Z",
            )
            .await;
        let buyer = seed
            .participant_code(
                here,
                ParticipantCode {
                    partner_type: "customer",
                    external_id: "7",
                    name: Some("Cerealista; Beta"),
                    partner_id: Some(buyer_partner),
                    own_stock: false,
                },
                "2026-03-02T12:03:00Z",
            )
            .await;
        let corn = seed
            .product_code(
                (company, old_scale),
                ("3", Some("=MILHO")),
                Some(corn_product),
                "2026-03-01T13:00:00Z",
            )
            .await;
        let soy = seed
            .product_code(
                here,
                ("3", Some("SOJA")),
                Some(soy_product),
                "2026-03-02T12:04:00Z",
            )
            .await;
        let nameless_product = seed
            .product_code(here, ("9", None), None, "2026-03-02T12:05:00Z")
            .await;
        sqlx::query("UPDATE weighing.product_aliases SET no_stock = true WHERE id = $1")
            .bind(nameless_product)
            .execute(pool)
            .await
            .unwrap();
        let nameless_discount = seed
            .discount_code(here, ("2", None), "2026-03-02T12:07:00Z")
            .await;

        let there = (other, other_scale);
        let other_producer = seed
            .participant_code(
                there,
                ParticipantCode {
                    partner_type: "producer",
                    external_id: "15",
                    name: Some("Marcos"),
                    partner_id: None,
                    own_stock: false,
                },
                "2026-03-02T10:00:00Z",
            )
            .await;
        let other_product = seed
            .product_code(there, ("3", Some("SOJA")), None, "2026-03-02T10:01:00Z")
            .await;
        let other_discount = seed
            .discount_code(there, ("1", Some("Umidade")), "2026-03-02T10:02:00Z")
            .await;

        let foreign = seed
            .ticket(TicketSeed {
                company_id: other,
                scale_id: other_scale,
                external_id: "1001",
                scale_code: "48213",
                direction: "inbound",
                weights: (14_500, 32_500, 100_000),
                weighings: ("2026-03-03T10:00:00Z", "2026-03-03T10:30:00Z"),
                product: Some((Some("SOJA"), other_product)),
                stock_status: "awaiting_links",
                created_at: "2026-03-03T10:31:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.participant(foreign, "producer", Some("Marcos"), other_producer)
            .await;
        seed.discount(
            (foreign, other_discount, 0),
            Some("Umidade"),
            (Some("14"), Some("1")),
            100_000,
        )
        .await;
        seed.correction(
            foreign,
            "2026-03-03T11:00:00Z",
            ana,
            "Placa errada",
            &["tractor_plate"],
        )
        .await;

        let posted = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: matriz,
                external_id: "1001",
                scale_code: "48213",
                direction: "inbound",
                weights: (14_500, 32_500, 540_500),
                weighings: ("2026-03-03T11:41:00Z", "2026-03-03T12:12:00Z"),
                tractor_plate: Some("ABC1D23"),
                trailer_plates: vec!["DEF2G34", "HIJ3K45"],
                product: Some((Some("SOJA"), soy)),
                stock_status: "posted",
                stock_movement_id: Some(movement),
                harvest_id: Some(harvest),
                stock_weight_grams: Some(17_459_500),
                created_at: "2026-03-03T12:13:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.participant(posted, "driver", None, driver).await;
        seed.participant(posted, "producer", Some("Marcos"), marcos)
            .await;
        seed.discount((posted, nameless_discount, 1), None, (None, None), 0)
            .await;
        seed.discount(
            (posted, moisture, 0),
            Some("Umidade"),
            (Some("18.000"), Some("3.125")),
            540_500,
        )
        .await;
        seed.correction(
            posted,
            "2026-03-04T17:40:27Z",
            ana,
            "Placa digitada errada",
            &["tractor_plate"],
        )
        .await;

        let third = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: matriz,
                external_id: "1002",
                scale_code: "48214",
                direction: "outbound",
                weights: (10_000, 22_000, 0),
                weighings: ("2026-03-05T02:10:00Z", "2026-03-05T02:30:00Z"),
                third_party: true,
                stock_status: "skipped",
                created_at: "2026-03-05T02:31:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.correction(
            third,
            "2026-03-05T13:00:00Z",
            ana,
            "Caminhão do vizinho",
            &["third_party"],
        )
        .await;

        let rejected = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: matriz,
                external_id: "1003",
                scale_code: "48215",
                direction: "outbound",
                weights: (15_000, 45_000, 0),
                weighings: ("2026-03-06T12:00:00Z", "2026-03-06T12:30:00Z"),
                tractor_plate: Some("GHI3H45"),
                product: Some((Some("SOJA"), soy)),
                stock_status: "rejected",
                stock_rejection: Some("insufficient_stock"),
                stock_weight_grams: Some(30_000_000),
                created_at: "2026-03-06T12:31:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.participant(rejected, "customer", Some("Cerealista; Beta"), buyer)
            .await;
        seed.participant(rejected, "producer", Some("Armazém próprio"), own)
            .await;

        let reverted = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: matriz,
                external_id: "1004",
                scale_code: "48216",
                direction: "inbound",
                weights: (14_000, 30_000, 0),
                weighings: ("2026-03-07T12:00:00Z", "2026-03-07T12:20:00Z"),
                product: Some((Some("SOJA"), soy)),
                stock_status: "reverted",
                created_at: "2026-03-07T12:21:00Z",
                deleted_at: Some("2026-03-08T12:00:00Z"),
                ..TicketSeed::default()
            })
            .await;
        seed.participant(reverted, "producer", Some("Marcos"), marcos)
            .await;

        let awaiting = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: matriz,
                external_id: "1005",
                scale_code: "48217",
                direction: "inbound",
                weights: (12_000, 40_000, 0),
                weighings: ("2026-03-09T12:00:00Z", "2026-03-09T12:40:00Z"),
                product: Some((None, nameless_product)),
                stock_status: "awaiting_links",
                alerted_at: Some("2026-03-10T13:00:00Z"),
                created_at: "2026-03-09T12:41:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.correction(
            awaiting,
            "2026-03-09T16:00:00Z",
            ana,
            "Peso errado;\nconferido",
            &["gross_weight_kg", "discounts"],
        )
        .await;
        seed.correction(
            awaiting,
            "2026-03-09T15:00:00Z",
            bruno,
            "Operador escolheu outro código",
            &["product", "participants.producer"],
        )
        .await;

        Scenario {
            company,
            other,
            responsible,
            former,
            ana,
            bruno,
            marcos_partner,
            buyer_partner,
            soy_product,
            corn_product,
            movement,
            harvest,
            matriz,
            old_scale,
            other_scale,
            marcos,
            own,
            driver,
            buyer,
            corn,
            soy,
            nameless_product,
            moisture,
            nameless_discount,
            other_codes: [other_producer, other_product, other_discount],
            posted,
            third,
            rejected,
            reverted,
            awaiting,
            foreign,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_ten_files_of_the_scale_folder_in_order(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            files.iter().map(ExportEntry::path).collect::<Vec<_>>(),
            [
                "balanca/balancas.csv",
                "balanca/tickets.csv",
                "balanca/participantes_dos_tickets.csv",
                "balanca/descontos_dos_tickets.csv",
                "balanca/correcoes_dos_tickets.csv",
                "balanca/exclusoes_na_balanca_dos_tickets.csv",
                "balanca/historico_das_exclusoes_na_balanca.csv",
                "balanca/alteracoes_na_balanca_dos_tickets.csv",
                "balanca/tickets_refeitos_na_balanca.csv",
                "balanca/codigos_da_balanca.csv",
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_scales_with_the_removed_ones(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query("UPDATE weighing.scales SET open_tickets_reported_at = $2 WHERE id = $1")
            .bind(s.matriz)
            .bind(at("2026-03-21T12:00:00Z"))
            .execute(&pool)
            .await
            .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "balanca/balancas.csv"),
            csv(&[
                "Id;Nome;Id do responsável;Criada em;Removida em;\
                 Tickets em andamento recebidos em"
                    .to_string(),
                format!(
                    "{};Balança da matriz;{};01/03/2026 09:00;;21/03/2026 09:00",
                    s.matriz, s.responsible
                ),
                format!(
                    "{};Balança velha;{};01/03/2026 09:05;20/03/2026 12:30;",
                    s.old_scale, s.former
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_ticket_with_its_weights_stock_status_and_marks_in_brasilia_time(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        let m = s.matriz;
        assert_eq!(
            file(&files, "balanca/tickets.csv"),
            csv(&[
                "Id;Id da balança;ID na balança;Código do ticket;Sentido;Data da 1ª pesagem;\
                 Data da 2ª pesagem;Peso bruto (kg);Tara (kg);Peso líquido (kg);Descontos (kg);\
                 Peso final (kg);Peso lançado no estoque (kg);Placa do cavalo;Placas da carreta;\
                 Id do código do produto;Produto;Pesagem avulsa;Situação no estoque;\
                 Id do movimento do estoque;Recusa do estoque;Id da safra;Último aviso em;\
                 Corrigido;Recebido em;Removido em;Origem;Número manual;\
                 Motivo do ticket manual;Nº do documento de origem;Lançado por;\
                 Marcado «Não lançar» em;Marcado «Não lançar» por;Motivo de não lançar;\
                 Coberto por;Id da saída que cobre;Quantidade coberta (kg);\
                 Lançado mesmo assim para;Motivo da remoção;Removido por;\
                 Desconto único conferido em;Desconto único conferido por;\
                 Motivo do desconto único;Escolhido sem safra;\
                 Peso conferido em;Peso conferido por;Aprovado ou recusado em;\
                 Aprovado ou recusado por;Motivo da recusa na aprovação"
                    .to_string(),
                format!(
                    "{};{m};1001;48213;Entrada;03/03/2026 08:41;03/03/2026 09:12;32500;14500;\
                     18000;540,5;17459,5;17459,5;ABC1D23;DEF2G34, HIJ3K45;{};SOJA;Não;No estoque;\
                     {};;{};;Sim;03/03/2026 09:13;;Balança;;;;;;;;;;;;;;;;;Não;;;;;",
                    s.posted, s.soy, s.movement, s.harvest
                ),
                format!(
                    "{};{m};1002;48214;Saída;04/03/2026 23:10;04/03/2026 23:30;22000;10000;\
                     12000;0;12000;;;;;;Sim;Fora do estoque;;;;;Sim;04/03/2026 23:31;;\
                     Balança;;;;;;;;;;;;;;;;;Não;;;;;",
                    s.third
                ),
                format!(
                    "{};{m};1003;48215;Saída;06/03/2026 09:00;06/03/2026 09:30;45000;15000;\
                     30000;0;30000;30000;GHI3H45;;{};SOJA;Não;Recusado pelo estoque;;\
                     Saldo insuficiente;;;Não;06/03/2026 09:31;;Balança;;;;;;;;;;;;;;;;;Não;;;;;",
                    s.rejected, s.soy
                ),
                format!(
                    "{};{m};1004;48216;Entrada;07/03/2026 09:00;07/03/2026 09:20;30000;14000;\
                     16000;0;16000;;;;{};SOJA;Não;Lançamento desfeito;;;;;Não;07/03/2026 09:21;\
                     08/03/2026 09:00;Balança;;;;;;;;;;;;;;;;;Não;;;;;",
                    s.reverted, s.soy
                ),
                format!(
                    "{};{m};1005;48217;Entrada;09/03/2026 09:00;09/03/2026 09:40;40000;12000;\
                     28000;0;28000;;;;{};;Não;Aguardando vínculo;;;;10/03/2026 10:00;Sim;\
                     09/03/2026 09:41;;Balança;;;;;;;;;;;;;;;;;Não;;;;;",
                    s.awaiting, s.nameless_product
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_participants_of_each_ticket_by_role_with_a_name_less_one(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "balanca/participantes_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Papel;Id do código do participante;Nome".to_string(),
                format!("{};Produtor;{};Marcos", s.posted, s.marcos),
                format!("{};Motorista;{};", s.posted, s.driver),
                format!("{};Produtor;{};Armazém próprio", s.rejected, s.own),
                format!("{};Cliente;{};\"Cerealista; Beta\"", s.rejected, s.buyer),
                format!("{};Produtor;{};Marcos", s.reverted, s.marcos),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_discounts_in_their_order_with_decimal_commas(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "balanca/descontos_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Id do código do desconto;Desconto;Medido;Percentual;\
                 Peso descontado (kg)"
                    .to_string(),
                format!("{};{};Umidade;18;3,125;540,5", s.posted, s.moisture),
                format!("{};{};;;;0", s.posted, s.nameless_discount),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_corrections_oldest_first_with_the_fields_in_words(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "balanca/correcoes_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Corrigido em;Id do usuário;O que mudou;Motivo".to_string(),
                format!(
                    "{};04/03/2026 14:40:27;{};Placa do cavalo;Placa digitada errada",
                    s.posted, s.ana
                ),
                format!(
                    "{};05/03/2026 10:00:00;{};Pesagem avulsa;Caminhão do vizinho",
                    s.third, s.ana
                ),
                format!(
                    "{};09/03/2026 12:00:00;{};Produto, Produtor;Operador escolheu outro código",
                    s.awaiting, s.bruno
                ),
                format!(
                    "{};09/03/2026 13:00:00;{};Peso bruto, Descontos;\"Peso errado;\nconferido\"",
                    s.awaiting, s.ana
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_participant_product_and_discount_codes_with_their_links(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query(
            "INSERT INTO weighing.discount_moisture_changes (alias_id, changed_at, moisture_before)
             VALUES ($1, '2026-03-02T14:30:00Z', true), ($1, '2026-03-02T13:00:00Z', false)",
        )
        .bind(s.moisture)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE weighing.discount_aliases SET moisture = true WHERE id = $1")
            .bind(s.moisture)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE weighing.discount_aliases SET impurity = true WHERE id = $1")
            .bind(s.nameless_discount)
            .execute(&pool)
            .await
            .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        let m = s.matriz;
        assert_eq!(
            file(&files, "balanca/codigos_da_balanca.csv"),
            csv(&[
                "Id;Id da balança;Tipo;Papel;Código;Nome;Id do parceiro;Estoque da companhia;\
                 Id do produto;Criado em;Umidade;Não vai ao estoque;Impureza;Umidade antes"
                    .to_string(),
                format!(
                    "{};{m};Participante;Produtor;15;Marcos;{};Não;;02/03/2026 09:00;;;;",
                    s.marcos, s.marcos_partner
                ),
                format!(
                    "{};{m};Participante;Produtor;1;Armazém próprio;;Sim;;02/03/2026 09:01;;;;",
                    s.own
                ),
                format!(
                    "{};{m};Participante;Motorista;41;;;Não;;02/03/2026 09:02;;;;",
                    s.driver
                ),
                format!(
                    "{};{m};Participante;Cliente;7;\"Cerealista; Beta\";{};Não;;02/03/2026 09:03;;;;",
                    s.buyer, s.buyer_partner
                ),
                format!(
                    "{};{};Produto;;3;'=MILHO;;;{};01/03/2026 10:00;;;;",
                    s.corn, s.old_scale, s.corn_product
                ),
                format!(
                    "{};{m};Produto;;3;SOJA;;;{};02/03/2026 09:04;;;;",
                    s.soy, s.soy_product
                ),
                format!(
                    "{};{m};Produto;;9;;;;;02/03/2026 09:05;;Sim;;",
                    s.nameless_product
                ),
                format!(
                    "{};{m};Desconto;;1;Umidade;;;;02/03/2026 08:00;Umidade;;;\
                     Não até 02/03/2026 10:00, Sim até 02/03/2026 11:30",
                    s.moisture
                ),
                format!(
                    "{};{m};Desconto;;2;;;;;02/03/2026 09:07;;;Impureza;",
                    s.nameless_discount
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_exports_another_company_data(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.other).await.unwrap();

        let one = |id: Uuid| vec![id.to_string()];
        assert_eq!(
            first_column(&file(&files, "balanca/balancas.csv")),
            one(s.other_scale)
        );
        for path in [
            "balanca/tickets.csv",
            "balanca/participantes_dos_tickets.csv",
            "balanca/descontos_dos_tickets.csv",
            "balanca/correcoes_dos_tickets.csv",
        ] {
            assert_eq!(first_column(&file(&files, path)), one(s.foreign), "{path}");
        }
        assert_eq!(
            first_column(&file(&files, "balanca/codigos_da_balanca.csv")),
            s.other_codes.map(|id| id.to_string())
        );
        let foreign: Vec<String> = [s.other_scale, s.foreign]
            .into_iter()
            .chain(s.other_codes)
            .map(|id| id.to_string())
            .collect();
        let own = export_company(&pool, s.company).await.unwrap();
        assert!(own.iter().all(|entry| {
            let text = String::from_utf8_lossy(entry.bytes());
            foreign.iter().all(|id| !text.contains(id.as_str()))
        }));
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_scales_gets_no_files(pool: PgPool) {
        scenario(&pool).await;

        let files = export_company(&pool, Uuid::now_v7()).await.unwrap();

        assert!(files.is_empty());
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_whose_only_scale_was_removed_gets_every_file(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let responsible = Uuid::now_v7();
        let scale = Seed { pool: &pool }
            .scale(
                company,
                "Balança antiga",
                responsible,
                "2026-03-01T12:00:00Z",
                Some("2026-03-02T12:00:00Z"),
            )
            .await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(files.len(), 10);
        assert_eq!(
            first_column(&file(&files, "balanca/balancas.csv")),
            [scale.to_string()]
        );
        assert!(files[1..].iter().all(|entry| {
            let text = String::from_utf8_lossy(entry.bytes()).into_owned();
            first_column(&text).is_empty()
        }));
    }

    #[sqlx::test(migrations = false)]
    async fn words_each_known_stock_refusal_and_keeps_an_unknown_code_as_it_came(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = Uuid::now_v7();
        let scale = seed
            .scale(
                company,
                "Balança",
                Uuid::now_v7(),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let cases = [
            ("rejected", "awaiting_approval", "Esperando aprovação"),
            ("rejected", "approval_refused", "Recusado na aprovação"),
            ("rejected", "insufficient_stock", "Saldo insuficiente"),
            ("rejected", "product_not_found", "Produto não encontrado"),
            ("rejected", "owner_not_found", "Dono não encontrado"),
            ("rejected", "harvest_not_found", "Safra não encontrada"),
            ("rejected", "invalid", "Dados inválidos"),
            (
                "rejected",
                "refusal_from_a_newer_stock",
                "refusal_from_a_newer_stock",
            ),
            ("posted", "insufficient_stock", "Saldo insuficiente"),
        ];
        for (index, (status, code, _)) in cases.iter().enumerate() {
            let day = index + 1;
            seed.ticket(TicketSeed {
                company_id: company,
                scale_id: scale,
                external_id: &format!("{day}"),
                scale_code: &format!("4821{day}"),
                direction: "outbound",
                weights: (10_000, 20_000, 0),
                weighings: (
                    &format!("2026-03-0{day}T11:00:00Z"),
                    &format!("2026-03-0{day}T12:00:00Z"),
                ),
                stock_status: status,
                stock_movement_id: (*status == "posted").then(Uuid::now_v7),
                stock_rejection: Some(code),
                created_at: &format!("2026-03-0{day}T12:01:00Z"),
                ..TicketSeed::default()
            })
            .await;
        }

        let files = export_company(&pool, company).await.unwrap();

        let tickets = file(&files, "balanca/tickets.csv");
        let written: Vec<(String, String)> = lines(&tickets)
            .iter()
            .skip(1)
            .map(|line| {
                let columns: Vec<&str> = line.split(';').collect();
                (columns[18].to_string(), columns[20].to_string())
            })
            .collect();
        let expected: Vec<(String, String)> = cases
            .iter()
            .map(|(status, code, word)| {
                let situation = match (*status, *code) {
                    ("posted", _) => "No estoque",
                    (_, "awaiting_approval" | "approval_refused") => *word,
                    _ => "Recusado pelo estoque",
                };
                (situation.to_string(), word.to_string())
            })
            .collect();
        assert_eq!(written, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn guards_every_text_against_spreadsheet_formulas(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let (company, responsible, user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let scale = seed
            .scale(
                company,
                "=Balança",
                responsible,
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let here = (company, scale);
        let producer = seed
            .participant_code(
                here,
                ParticipantCode {
                    partner_type: "producer",
                    external_id: "+15",
                    name: Some("\tMarcos"),
                    partner_id: None,
                    own_stock: false,
                },
                "2026-03-02T12:00:00Z",
            )
            .await;
        let soy = seed
            .product_code(here, ("-3", Some("@SOJA")), None, "2026-03-02T12:01:00Z")
            .await;
        let moisture = seed
            .discount_code(here, ("=1", Some("=A1;B1")), "2026-03-02T12:02:00Z")
            .await;
        let ticket = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: scale,
                external_id: "-1001",
                scale_code: "+48213",
                direction: "inbound",
                weights: (14_500, 32_500, 540_000),
                weighings: ("2026-03-03T11:41:00Z", "2026-03-03T12:12:00Z"),
                tractor_plate: Some("@ABC1D23"),
                trailer_plates: vec!["=DEF2G34", "HIJ3K45"],
                product: Some((Some("=SOJA"), soy)),
                stock_status: "awaiting_links",
                created_at: "2026-03-03T12:13:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.participant(ticket, "producer", Some("@Marcos"), producer)
            .await;
        seed.discount(
            (ticket, moisture, 0),
            Some("-Umidade"),
            (Some("18"), Some("3.125")),
            540_000,
        )
        .await;
        seed.correction(
            ticket,
            "2026-03-04T17:40:00Z",
            user,
            "=1+1",
            &["tractor_plate"],
        )
        .await;
        seed.correction(
            ticket,
            "2026-03-04T17:41:00Z",
            user,
            "+1;2",
            &["tractor_plate"],
        )
        .await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            file(&files, "balanca/balancas.csv"),
            csv(&[
                "Id;Nome;Id do responsável;Criada em;Removida em;\
                 Tickets em andamento recebidos em"
                    .to_string(),
                format!("{scale};'=Balança;{responsible};01/03/2026 09:00;;"),
            ])
        );
        assert_eq!(
            lines(&file(&files, "balanca/tickets.csv"))[1],
            format!(
                "{ticket};{scale};'-1001;'+48213;Entrada;03/03/2026 08:41;03/03/2026 09:12;\
                 32500;14500;18000;540;17460;;'@ABC1D23;'=DEF2G34, HIJ3K45;{soy};'=SOJA;Não;\
                 Aguardando vínculo;;;;;Sim;03/03/2026 09:13;;Balança;;;;;;;;;;;;;;;;;Não;;;;;"
            )
        );
        assert_eq!(
            file(&files, "balanca/participantes_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Papel;Id do código do participante;Nome".to_string(),
                format!("{ticket};Produtor;{producer};'@Marcos"),
            ])
        );
        assert_eq!(
            file(&files, "balanca/descontos_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Id do código do desconto;Desconto;Medido;Percentual;\
                 Peso descontado (kg)"
                    .to_string(),
                format!("{ticket};{moisture};'-Umidade;18;3,125;540"),
            ])
        );
        let corrections = file(&files, "balanca/correcoes_dos_tickets.csv");
        let reasons: Vec<&str> = lines(&corrections)
            .into_iter()
            .skip(1)
            .map(|line| line.split_once(";Placa do cavalo;").unwrap().1)
            .collect();
        assert_eq!(reasons, ["'=1+1", "\"'+1;2\""]);
        assert_eq!(
            file(&files, "balanca/codigos_da_balanca.csv"),
            csv(&[
                "Id;Id da balança;Tipo;Papel;Código;Nome;Id do parceiro;Estoque da companhia;\
                 Id do produto;Criado em;Umidade;Não vai ao estoque;Impureza;Umidade antes"
                    .to_string(),
                format!(
                    "{producer};{scale};Participante;Produtor;'+15;'\tMarcos;;Não;;02/03/2026 09:00;;;;"
                ),
                format!("{soy};{scale};Produto;;'-3;'@SOJA;;;;02/03/2026 09:01;;;;"),
                format!("{moisture};{scale};Desconto;;'=1;\"'=A1;B1\";;;;02/03/2026 09:02;;;;"),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn writes_the_largest_weights_and_decimals_without_losing_a_digit(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let (company, responsible) = (Uuid::now_v7(), Uuid::now_v7());
        let scale = seed
            .scale(
                company,
                "Balança",
                responsible,
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let here = (company, scale);
        let moisture = seed
            .discount_code(here, ("1", Some("Umidade")), "2026-03-02T11:00:00Z")
            .await;
        let shrinkage = seed
            .discount_code(here, ("2", Some("Quebra")), "2026-03-02T11:01:00Z")
            .await;
        let impurity = seed
            .discount_code(here, ("3", Some("Impureza")), "2026-03-02T11:02:00Z")
            .await;
        let net = i64::from(i32::MAX - 1) * 1000 - 1;
        let ticket = seed
            .ticket(TicketSeed {
                company_id: company,
                scale_id: scale,
                external_id: "1",
                scale_code: "1",
                direction: "inbound",
                weights: (1, i32::MAX, net),
                stock_weight_grams: Some(i64::from(i32::MAX - 1) * 1000),
                weighings: ("2026-03-03T11:41:00Z", "2026-03-03T12:12:00Z"),
                stock_status: "skipped",
                created_at: "2026-03-03T12:13:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.discount(
            (ticket, moisture, 0),
            Some("Umidade"),
            (Some("999999.999"), Some("100")),
            net,
        )
        .await;
        seed.discount(
            (ticket, shrinkage, 1),
            Some("Quebra"),
            (Some("0.001"), Some("0.001")),
            0,
        )
        .await;
        seed.discount(
            (ticket, impurity, 2),
            Some("Impureza"),
            (Some("0"), Some("0")),
            0,
        )
        .await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            lines(&file(&files, "balanca/tickets.csv"))[1],
            format!(
                "{ticket};{scale};1;1;Entrada;03/03/2026 08:41;03/03/2026 09:12;2147483647;1;\
                 2147483646;2147483645,999;0,001;2147483646;;;;;Não;Fora do estoque;;;;;Não;\
                 03/03/2026 09:13;;Balança;;;;;;;;;;;;;;;;;Não;;;;;"
            )
        );
        assert_eq!(
            file(&files, "balanca/descontos_dos_tickets.csv"),
            csv(&[
                "Id do ticket;Id do código do desconto;Desconto;Medido;Percentual;\
                 Peso descontado (kg)"
                    .to_string(),
                format!("{ticket};{moisture};Umidade;999999,999;100;2147483645,999"),
                format!("{ticket};{shrinkage};Quebra;0,001;0,001;0"),
                format!("{ticket};{impurity};Impureza;0;0;0"),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_every_file_from_one_snapshot_even_while_the_tickets_change(pool: PgPool) {
        let s = scenario(&pool).await;
        let before = contents(&export_company(&pool, s.company).await.unwrap());
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE weighing.ticket_discounts IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *writer)
            .await
            .unwrap();
        let export = tokio::spawn({
            let pool = pool.clone();
            let company = s.company;
            async move { export_company(&pool, company).await }
        });

        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM pg_locks
                       WHERE NOT granted AND relation = 'weighing.ticket_discounts'::regclass)",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if waiting {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let seed = Seed { pool: &pool };
        let late = seed
            .ticket(TicketSeed {
                company_id: s.company,
                scale_id: s.matriz,
                external_id: "2001",
                scale_code: "49000",
                direction: "inbound",
                weights: (10_000, 20_000, 0),
                weighings: ("2026-04-02T11:00:00Z", "2026-04-02T12:00:00Z"),
                stock_status: "skipped",
                created_at: "2026-04-02T12:01:00Z",
                ..TicketSeed::default()
            })
            .await;
        seed.participant(late, "producer", Some("Novo"), s.marcos)
            .await;
        seed.correction(
            s.posted,
            "2026-04-02T12:00:00Z",
            s.ana,
            "Depois do início",
            &["scale_code"],
        )
        .await;
        seed.product_code(
            (s.company, s.matriz),
            ("77", Some("TRIGO")),
            None,
            "2026-04-02T12:00:00Z",
        )
        .await;
        sqlx::query("UPDATE weighing.ticket_discounts SET weight_grams = weight_grams + 1")
            .execute(&mut *writer)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_discounts (ticket_id, alias_id, position, weight_grams)

             VALUES ($1, $2, 0, 0)",
        )
        .bind(late)
        .bind(s.moisture)
        .execute(&mut *writer)
        .await
        .unwrap();
        writer.commit().await.unwrap();

        let files = export.await.unwrap().unwrap();

        assert_eq!(contents(&files), before);
        let current = export_company(&pool, s.company).await.unwrap();
        assert_ne!(contents(&current), before);
    }

    #[sqlx::test(migrations = false)]
    async fn exports_many_tickets_of_a_removed_scale_in_one_pass_and_in_a_stable_order(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;
        let rows = 2_000;
        sqlx::query(
            "INSERT INTO weighing.tickets
               (id, company_id, scale_id, external_id, scale_code, direction, tare_weight_kg,
                gross_weight_kg, first_weighing_at, second_weighing_at, sent_fingerprint,
                created_at)
             SELECT gen_random_uuid(), $1::uuid, $2::uuid, n::text, n::text, 'inbound', 1000,
                    2000, '2026-04-01T11:00:00Z', '2026-04-01T12:00:00Z', 'f',
                    '2026-04-01T12:01:00Z'
             FROM generate_series(1, $3::int) n",
        )
        .bind(s.company)
        .bind(s.old_scale)
        .bind(rows)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO weighing.ticket_stock (ticket_id, stock_status)
             SELECT id, 'skipped' FROM weighing.tickets WHERE scale_id = $1",
        )
        .bind(s.old_scale)
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        let tickets = file(&files, "balanca/tickets.csv");
        let ids = first_column(&tickets);
        assert_eq!(ids.len(), 5 + rows as usize);
        let bulk = &ids[5..];
        assert!(bulk.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            lines(&tickets)[6..]
                .iter()
                .all(|line| line.split(';').nth(1) == Some(s.old_scale.to_string().as_str()))
        );
        let again = export_company(&pool, s.company).await.unwrap();
        assert_eq!(file(&again, "balanca/tickets.csv"), tickets);
    }

    #[sqlx::test(migrations = false)]
    async fn fails_instead_of_writing_a_role_it_does_not_know(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query(
            "ALTER TABLE weighing.ticket_participants
             DROP CONSTRAINT ticket_participants_partner_type_check",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE weighing.ticket_participants SET partner_type = 'alien'
             WHERE ticket_id = $1 AND partner_type = 'driver'",
        )
        .bind(s.posted)
        .execute(&pool)
        .await
        .unwrap();

        let result = export_company(&pool, s.company).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }
}
