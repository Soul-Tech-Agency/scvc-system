use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{each_row, kilograms, removal};
use crate::infra::database::corrupt;

const CONTRACTS: &str = "financeiro/contratos_de_servico.csv";
const LINES: &str = "financeiro/linhas_dos_contratos_de_servico.csv";
const LINKS: &str = "financeiro/tickets_dos_contratos_de_servico.csv";
const STATEMENTS: &str = "financeiro/medicoes.csv";
const ITEMS: &str = "financeiro/itens_das_medicoes.csv";

fn service_type_label(text: &str) -> &'static str {
    match text {
        "cleaning" => "Limpeza",
        "drying" => "Secagem",
        _ => "",
    }
}

fn pricing_label(text: &str) -> &'static str {
    match text {
        "per_sack" => "Por saca",
        "per_ton" => "Por tonelada",
        "per_sack_per_moisture_point" => "Por saca e ponto de umidade",
        _ => "",
    }
}

fn basis_label(text: &str) -> &'static str {
    match text {
        "net_before_discounts" => "Peso líquido",
        "final_after_discounts" => "Peso final",
        _ => "",
    }
}

fn modality_label(text: &str) -> &'static str {
    match text {
        "term" => "A prazo",
        "on_delivery" => "Sobre rodas",
        _ => "",
    }
}

fn status_label(text: &str) -> &'static str {
    match text {
        "confirmed" => "Confirmada",
        "reversed" => "Estornada",
        _ => "",
    }
}

fn moisture(value: Option<Decimal>) -> CsvField<'static> {
    value.map(CsvField::decimal).unwrap_or_default()
}

#[derive(FromRow)]
struct ContractRow {
    id: Uuid,
    number: String,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    estimated_quantity: Option<i64>,
    billing_basis: String,
    payment_modality: String,
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    waives_withdrawal_fee: bool,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    waives_withdrawal_fee_until: Option<NaiveDate>,
}

pub async fn contracts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Número",
        "Id do cliente",
        "Id do produto",
        "Id da safra",
        "Quantidade estimada (kg)",
        "Base de cobrança",
        "Pagamento",
        "Dias de prazo",
        "Vencimento",
        "Período de",
        "Período até",
        "Isenta taxa de retirada",
        "Observações",
        "Encerrado em",
        "Criado em",
        "Removido em",
        "Isenta até",
    ]);
    each_row(
        conn,
        "SELECT id, number, partner_id, product_id, harvest_id, estimated_quantity, billing_basis,
                payment_modality, payment_term_days, payment_due_on, delivery_from, delivery_until,
                waives_withdrawal_fee, notes, closed_at, created_at, deleted_at,
                waives_withdrawal_fee_until
         FROM finance.service_contracts
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ContractRow| row.id,
        |row: ContractRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.number),
                CsvField::uuid(row.partner_id),
                CsvField::uuid(row.product_id),
                CsvField::uuid(row.harvest_id),
                row.estimated_quantity.map(kilograms).unwrap_or_default(),
                CsvField::text(basis_label(&row.billing_basis)),
                CsvField::text(modality_label(&row.payment_modality)),
                row.payment_term_days
                    .map(|days| CsvField::integer(i64::from(days)))
                    .unwrap_or_default(),
                row.payment_due_on.map(CsvField::date).unwrap_or_default(),
                CsvField::date(row.delivery_from),
                CsvField::date(row.delivery_until),
                CsvField::boolean(row.waives_withdrawal_fee),
                row.notes.map(CsvField::text).unwrap_or_default(),
                row.closed_at.map(CsvField::date_time).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                row.waives_withdrawal_fee_until
                    .map(CsvField::date)
                    .unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CONTRACTS).map_err(corrupt)
}

#[derive(FromRow)]
struct LineRow {
    service_contract_id: Uuid,
    position: i16,
    service_type: String,
    pricing: String,
    price: i64,
    base_moisture: Option<Decimal>,
}

pub async fn lines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do contrato de serviço",
        "Serviço",
        "Cobrança",
        "Preço",
        "Umidade base (%)",
    ]);
    each_row(
        conn,
        "SELECT service_contract_id, position, service_type, pricing, price, base_moisture
         FROM (SELECT service_contract_id, service_type, pricing, price, base_moisture,
                      CASE service_type WHEN 'cleaning' THEN 0 ELSE 1 END::smallint AS position
               FROM finance.service_lines WHERE company_id = $1) l
         WHERE (service_contract_id, position) > ($2, $3)
         ORDER BY service_contract_id, position
         LIMIT $4",
        company_id,
        (Uuid::nil(), -1_i16),
        |row: &LineRow| (row.service_contract_id, row.position),
        |row: LineRow| {
            csv.row([
                CsvField::uuid(row.service_contract_id),
                CsvField::text(service_type_label(&row.service_type)),
                CsvField::text(pricing_label(&row.pricing)),
                CsvField::money(row.price),
                moisture(row.base_moisture),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LINES).map_err(corrupt)
}

#[derive(FromRow)]
struct LinkRow {
    id: Uuid,
    service_contract_id: Uuid,
    ticket_id: Uuid,
    statement_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    measured_grams: i64,
}

pub async fn links(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato de serviço",
        "Id do ticket",
        "Id da medição",
        "Vinculado em",
        "Peso medido (kg)",
    ]);
    each_row(
        conn,
        "SELECT id, service_contract_id, ticket_id, statement_id, created_at, measured_grams
         FROM finance.service_ticket_links
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &LinkRow| row.id,
        |row: LinkRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.service_contract_id),
                CsvField::uuid(row.ticket_id),
                row.statement_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                kilograms(row.measured_grams),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LINKS).map_err(corrupt)
}

#[derive(FromRow)]
struct StatementRow {
    id: Uuid,
    service_contract_id: Uuid,
    issued_on: NaiveDate,
    category_id: Uuid,
    total: i64,
    status: String,
    reversed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

pub async fn statements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato de serviço",
        "Data",
        "Id da categoria",
        "Total",
        "Situação",
        "Estornada em",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, service_contract_id, issued_on, category_id, total, status, reversed_at,
                created_at
         FROM finance.service_statements
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &StatementRow| row.id,
        |row: StatementRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.service_contract_id),
                CsvField::date(row.issued_on),
                CsvField::uuid(row.category_id),
                CsvField::money(row.total),
                CsvField::text(status_label(&row.status)),
                row.reversed_at.map(CsvField::date_time).unwrap_or_default(),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(STATEMENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct ItemRow {
    statement_id: Uuid,
    ticket_id: Uuid,
    position: i16,
    service_type: String,
    pricing: String,
    price: i64,
    base_moisture: Option<Decimal>,
    basis_weight_grams: i64,
    measured_moisture: Option<Decimal>,
    moisture_points: Option<Decimal>,
    value: i64,
    scale_code: String,
    second_weighing_at: DateTime<Utc>,
}

pub async fn items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da medição",
        "Id do ticket",
        "Ticket",
        "Pesagem em",
        "Serviço",
        "Cobrança",
        "Preço",
        "Umidade base (%)",
        "Peso cobrado (kg)",
        "Umidade medida (%)",
        "Pontos de umidade",
        "Valor",
    ]);
    each_row(
        conn,
        "SELECT statement_id, ticket_id, position, service_type, pricing, price, base_moisture,
                basis_weight_grams, measured_moisture, moisture_points, value, scale_code,
                second_weighing_at
         FROM (SELECT *, CASE service_type WHEN 'cleaning' THEN 0 ELSE 1 END::smallint AS position
               FROM finance.service_statement_items WHERE company_id = $1) i
         WHERE (statement_id, ticket_id, position) > ($2, $3, $4)
         ORDER BY statement_id, ticket_id, position
         LIMIT $5",
        company_id,
        (Uuid::nil(), Uuid::nil(), -1_i16),
        |row: &ItemRow| (row.statement_id, row.ticket_id, row.position),
        |row: ItemRow| {
            csv.row([
                CsvField::uuid(row.statement_id),
                CsvField::uuid(row.ticket_id),
                CsvField::text(row.scale_code),
                CsvField::date_time(row.second_weighing_at),
                CsvField::text(service_type_label(&row.service_type)),
                CsvField::text(pricing_label(&row.pricing)),
                CsvField::money(row.price),
                moisture(row.base_moisture),
                kilograms(row.basis_weight_grams),
                moisture(row.measured_moisture),
                moisture(row.moisture_points),
                CsvField::money(row.value),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ITEMS).map_err(corrupt)
}
