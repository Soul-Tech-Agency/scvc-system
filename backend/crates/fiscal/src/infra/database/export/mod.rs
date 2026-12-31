mod labels;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::corrupt;
use crate::enterprise::entities::certificate::brasilia_date;
use crate::enterprise::entities::number_voiding::NumberRange;
use crate::enterprise::value_objects::correction_status::CorrectionStatus;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceKind, IssueStatus, OperationKind, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::infra::gateways::danfe;

const PROFILE: &str = "fiscal/perfil_fiscal.csv";
const TAX_PROFILES: &str = "fiscal/perfis_fiscais_de_clientes.csv";
const PARTNER_TAX_PROFILES: &str = "fiscal/perfis_fiscais_dos_parceiros.csv";
const TAX_RULES: &str = "fiscal/regras_fiscais.csv";
const TAX_RULE_VERSIONS: &str = "fiscal/vigencias_das_regras_fiscais.csv";
const PRODUCT_TAXES: &str = "fiscal/dados_fiscais_dos_produtos.csv";
const INVOICES: &str = "fiscal/notas.csv";
const ANSWERS: &str = "fiscal/respostas_da_sefaz.csv";
const CORRECTIONS: &str = "fiscal/cartas_de_correcao.csv";
const VOIDINGS: &str = "fiscal/inutilizacoes.csv";
const VOIDINGS_FOLDER: &str = "fiscal/notas/inutilizacoes";
const ISSUED_FOLDER: &str = "fiscal/notas/emitidas";
const RECEIVED_FOLDER: &str = "fiscal/notas/recebidas";

const ROWS_PER_QUERY: i64 = 1_000;
const TABLES_PAGE: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NotePages {
    notes: i64,
    bytes: i64,
}

impl NotePages {
    fn least_weight(self) -> i64 {
        (self.bytes + self.notes - 1) / self.notes
    }
}

const NOTE_PAGES: NotePages = NotePages {
    notes: 50,
    bytes: 20_000_000,
};

type NotesOfPages = Arc<[Vec<Uuid>]>;

static CHOSEN_NOTES: LazyLock<Mutex<HashMap<Uuid, NotesOfPages>>> = LazyLock::new(Mutex::default);

fn chosen_notes() -> MutexGuard<'static, HashMap<Uuid, NotesOfPages>> {
    CHOSEN_NOTES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub async fn export_company_page(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match page.checked_sub(TABLES_PAGE + 1) {
        Some(index) => note_files(pool, company_id, index, NOTE_PAGES).await,
        None if page == TABLES_PAGE => tables(pool, company_id).await,
        None => Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        })),
    }
}

async fn snapshot(pool: &PgPool) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

async fn tables(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let mut files = vec![
        profile(&mut tx, company_id).await?,
        tax_profiles(&mut tx, company_id).await?,
        partner_tax_profiles(&mut tx, company_id).await?,
        tax_rules(&mut tx, company_id).await?,
        tax_rule_versions(&mut tx, company_id).await?,
        product_taxes(&mut tx, company_id).await?,
        invoices(&mut tx, company_id).await?,
        answers(&mut tx, company_id).await?,
        corrections(&mut tx, company_id).await?,
        voidings(&mut tx, company_id).await?,
    ];
    files.extend(voiding_files(&mut tx, company_id).await?);
    let pages = choose_notes(&mut tx, company_id, NOTE_PAGES).await?;
    tx.commit().await?;
    if pages.is_empty() {
        chosen_notes().remove(&company_id);
    }
    Ok((files, !pages.is_empty()))
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    company_id: Uuid,
    legal_name: String,
    trade_name: Option<String>,
    state_registration: String,
    tax_regime: String,
    street: String,
    number: String,
    complement: Option<String>,
    district: String,
    city: String,
    city_code: String,
    state: String,
    zip: String,
    environment: String,
    series: Option<i32>,
    next_number: Option<i64>,
    next_production_number: Option<i64>,
    payment_means: Option<String>,
    updated_at: DateTime<Utc>,
    certificate_owner: Option<String>,
    certificate_expires_at: Option<DateTime<Utc>>,
}

async fn profile(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let row: Option<ProfileRow> = sqlx::query_as(concat!(
        "SELECT p.company_id, p.legal_name, p.trade_name, p.state_registration, p.tax_regime,
                p.street, p.number, p.complement, p.district, p.city, p.city_code, p.state, p.zip,
                p.environment, p.series, ",
        next_free_number!("p.next_number", "'homologation'"),
        " AS next_number, ",
        next_free_number!("p.next_production_number", "'production'"),
        " AS next_production_number, p.payment_means, p.updated_at,
                c.owner AS certificate_owner, c.expires_at AS certificate_expires_at
         FROM fiscal.profiles p
         LEFT JOIN fiscal.certificates c ON c.company_id = p.company_id
         WHERE p.company_id = $1",
    ))
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id da companhia",
        "Razão social",
        "Nome fantasia",
        "Inscrição estadual",
        "Regime tributário",
        "Rua",
        "Número",
        "Complemento",
        "Bairro",
        "Cidade",
        "Código IBGE da cidade",
        "UF",
        "CEP",
        "Ambiente",
        "Série",
        "Próximo número (homologação)",
        "Próximo número (produção)",
        "Atualizado em",
        "Titular do certificado",
        "Certificado vence em",
        "Meio de pagamento das parcelas",
    ]);
    if let Some(row) = row {
        let regime: TaxRegime = row.tax_regime.parse().map_err(corrupt)?;
        let environment: NfeEnvironment = row.environment.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.company_id),
            CsvField::text(row.legal_name),
            row.trade_name.map(CsvField::text).unwrap_or_default(),
            CsvField::text(row.state_registration),
            CsvField::text(labels::tax_regime(regime)),
            CsvField::text(row.street),
            CsvField::text(row.number),
            row.complement.map(CsvField::text).unwrap_or_default(),
            CsvField::text(row.district),
            CsvField::text(row.city),
            CsvField::text(row.city_code),
            CsvField::text(row.state),
            CsvField::text(row.zip),
            CsvField::text(labels::environment(environment)),
            row.series
                .map(|series| CsvField::integer(i64::from(series)))
                .unwrap_or_default(),
            row.next_number.map(CsvField::integer).unwrap_or_default(),
            row.next_production_number
                .map(CsvField::integer)
                .unwrap_or_default(),
            CsvField::date_time(row.updated_at),
            row.certificate_owner
                .map(CsvField::text)
                .unwrap_or_default(),
            row.certificate_expires_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            row.payment_means
                .map(|means| means.parse::<PaymentMeans>())
                .transpose()
                .map_err(corrupt)?
                .map(|means| CsvField::text(labels::payment_means(means)))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(PROFILE).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct TaxProfileRow {
    id: Uuid,
    name: String,
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn tax_profiles(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<TaxProfileRow> = sqlx::query_as(
        "SELECT id, name, system_key, created_at, deleted_at
         FROM fiscal.customer_tax_profiles
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Perfil do sistema",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        let key = row
            .system_key
            .as_deref()
            .map(str::parse::<SystemTaxProfile>)
            .transpose()
            .map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            key.map(|key| CsvField::text(labels::system_profile(key)))
                .unwrap_or_default(),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(TAX_PROFILES).map_err(corrupt)
}

async fn partner_tax_profiles(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT partner_id, profile_id
         FROM fiscal.partner_tax_profiles
         WHERE company_id = $1
         ORDER BY partner_id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id do parceiro", "Id do perfil fiscal"]);
    for (partner_id, profile_id) in rows {
        csv.row([CsvField::uuid(partner_id), CsvField::uuid(profile_id)]);
    }
    csv.finish(PARTNER_TAX_PROFILES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct TaxRuleRow {
    id: Uuid,
    name: String,
    operation: String,
    profile_id: Uuid,
    destination: String,
    ncm: Option<String>,
    nature: Option<String>,
    cfop: Option<String>,
    taxes: Option<String>,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn tax_rules(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<TaxRuleRow> = sqlx::query_as(
        "SELECT r.id, r.name, r.operation, r.profile_id, r.destination, r.ncm,
                v.nature, v.cfop, v.taxes::text AS taxes, v.additional_info, r.created_at,
                r.deleted_at
         FROM fiscal.tax_rules r
         LEFT JOIN LATERAL (
           SELECT w.nature, w.cfop, w.taxes, w.additional_info
           FROM fiscal.tax_rule_versions w
           WHERE w.rule_id = r.id AND w.deleted_at IS NULL
             AND (w.valid_from IS NULL OR w.valid_from <= $2)
           ORDER BY w.valid_from DESC NULLS LAST
           LIMIT 1
         ) v ON TRUE
         WHERE r.company_id = $1
         ORDER BY r.created_at, r.id",
    )
    .bind(company_id)
    .bind(brasilia_date(Utc::now()))
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Operação",
        "Id do perfil fiscal",
        "Destino",
        "NCM",
        "Natureza da operação",
        "CFOP",
        "Impostos",
        "Informações complementares",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        let operation: FiscalOperation = row.operation.parse().map_err(corrupt)?;
        let destination: Destination = row.destination.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(labels::fiscal_operation(operation)),
            CsvField::uuid(row.profile_id),
            CsvField::text(labels::destination(destination)),
            row.ncm.map(CsvField::text).unwrap_or_default(),
            row.nature.map(CsvField::text).unwrap_or_default(),
            row.cfop.map(CsvField::text).unwrap_or_default(),
            row.taxes.map(CsvField::text).unwrap_or_default(),
            row.additional_info.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(TAX_RULES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct TaxRuleVersionRow {
    id: Uuid,
    rule_id: Uuid,
    valid_from: Option<NaiveDate>,
    nature: String,
    cfop: String,
    taxes: String,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn tax_rule_versions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<TaxRuleVersionRow> = sqlx::query_as(
        "SELECT id, rule_id, valid_from, nature, cfop, taxes::text AS taxes, additional_info,
                created_at, deleted_at
         FROM fiscal.tax_rule_versions
         WHERE company_id = $1
         ORDER BY rule_id, valid_from NULLS FIRST, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da regra",
        "Vale a partir de",
        "Natureza da operação",
        "CFOP",
        "Impostos",
        "Informações complementares",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.rule_id),
            row.valid_from.map(CsvField::date).unwrap_or_default(),
            CsvField::text(row.nature),
            CsvField::text(row.cfop),
            CsvField::text(row.taxes),
            row.additional_info.map(CsvField::text).unwrap_or_default(),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(TAX_RULE_VERSIONS).map_err(corrupt)
}

async fn product_taxes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT product_id, ncm, unit
         FROM fiscal.product_taxes
         WHERE company_id = $1
         ORDER BY product_id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id do produto", "NCM", "Unidade"]);
    for (product_id, ncm, unit) in rows {
        csv.row([
            CsvField::uuid(product_id),
            CsvField::text(ncm),
            CsvField::text(unit),
        ]);
    }
    csv.finish(PRODUCT_TAXES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct InvoiceRow {
    id: Uuid,
    direction: String,
    kind: String,
    access_key: Option<String>,
    number: String,
    series: Option<String>,
    issuer_document: String,
    issuer_name: String,
    recipient_document: Option<String>,
    issued_on: NaiveDate,
    total: i64,
    operation: Option<String>,
    operation_id: Option<Uuid>,
    status: Option<String>,
    environment: Option<String>,
    tax_rule_id: Option<Uuid>,
    additional_info: Option<String>,
    reason: Option<String>,
    protocol: Option<String>,
    canceled_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    recorded_month: Option<NaiveDate>,
    late_remark: Option<String>,
    ticket_id: Option<Uuid>,
    ticket_code: Option<String>,
}

async fn invoices(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Direção",
        "Espécie",
        "Chave de acesso",
        "Número",
        "Série",
        "Documento do emitente",
        "Nome do emitente",
        "Documento do destinatário",
        "Data de emissão",
        "Valor total",
        "Operação",
        "Id da operação",
        "Situação",
        "Ambiente",
        "Id da regra fiscal",
        "Informações complementares",
        "Motivo do cancelamento",
        "Protocolo do cancelamento",
        "Cancelada em",
        "Criada em",
        "Removida em",
        "Mês do lançamento",
        "Observação do lançamento",
        "Id do ticket",
        "Código do ticket ao ligar",
    ]);
    let mut after: Option<(DateTime<Utc>, Uuid)> = None;
    loop {
        let rows: Vec<InvoiceRow> = sqlx::query_as(
            "SELECT i.id, i.direction, i.kind, i.access_key, i.number, i.series,
                    i.issuer_document, i.issuer_name, i.recipient_document, i.issued_on, i.total,
                    o.operation, o.operation_id, s.status, s.environment, s.tax_rule_id,
                    s.additional_info, c.reason, c.protocol, c.canceled_at, i.created_at,
                    i.deleted_at, i.recorded_month, i.late_remark, t.ticket_id, t.ticket_code
             FROM fiscal.invoices i
             LEFT JOIN fiscal.invoice_operations o ON o.invoice_id = i.id
             LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
             LEFT JOIN fiscal.invoice_cancellations c ON c.invoice_id = i.id
             LEFT JOIN fiscal.invoice_tickets t ON t.invoice_id = i.id
             WHERE i.company_id = $1
               AND ($2::timestamptz IS NULL OR (i.created_at, i.id) > ($2, $3::uuid))
             ORDER BY i.created_at, i.id
             LIMIT $4",
        )
        .bind(company_id)
        .bind(after.map(|(created_at, _)| created_at))
        .bind(after.map(|(_, id)| id))
        .bind(ROWS_PER_QUERY)
        .fetch_all(&mut *conn)
        .await?;
        let last_query = rows.len() < ROWS_PER_QUERY as usize;
        after = rows.last().map(|row| (row.created_at, row.id));
        for row in rows {
            invoice_row(&mut csv, row)?;
        }
        if last_query {
            break;
        }
    }
    csv.finish(INVOICES).map_err(corrupt)
}

fn invoice_row(csv: &mut CsvWriter<26>, row: InvoiceRow) -> Result<(), RepositoryError> {
    let direction: InvoiceDirection = row.direction.parse().map_err(corrupt)?;
    let kind: InvoiceKind = row.kind.parse().map_err(corrupt)?;
    let operation = row
        .operation
        .as_deref()
        .map(str::parse::<OperationKind>)
        .transpose()
        .map_err(corrupt)?;
    let status = row
        .status
        .as_deref()
        .map(str::parse::<IssueStatus>)
        .transpose()
        .map_err(corrupt)?;
    let environment = row
        .environment
        .as_deref()
        .map(str::parse::<NfeEnvironment>)
        .transpose()
        .map_err(corrupt)?;
    csv.row([
        CsvField::uuid(row.id),
        CsvField::text(labels::direction(direction)),
        CsvField::text(labels::kind(kind)),
        row.access_key.map(CsvField::text).unwrap_or_default(),
        CsvField::text(row.number),
        row.series.map(CsvField::text).unwrap_or_default(),
        CsvField::text(row.issuer_document),
        CsvField::text(row.issuer_name),
        row.recipient_document
            .map(CsvField::text)
            .unwrap_or_default(),
        CsvField::date(row.issued_on),
        CsvField::money(row.total),
        operation
            .map(|operation| CsvField::text(labels::operation(operation)))
            .unwrap_or_default(),
        row.operation_id.map(CsvField::uuid).unwrap_or_default(),
        status
            .map(|status| CsvField::text(labels::status(status)))
            .unwrap_or_default(),
        environment
            .map(|environment| CsvField::text(labels::environment(environment)))
            .unwrap_or_default(),
        row.tax_rule_id.map(CsvField::uuid).unwrap_or_default(),
        row.additional_info.map(CsvField::text).unwrap_or_default(),
        row.reason.map(CsvField::text).unwrap_or_default(),
        row.protocol.map(CsvField::text).unwrap_or_default(),
        row.canceled_at.map(CsvField::date_time).unwrap_or_default(),
        CsvField::date_time(row.created_at),
        row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        row.recorded_month.map(CsvField::date).unwrap_or_default(),
        row.late_remark.map(CsvField::text).unwrap_or_default(),
        row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
        row.ticket_code.map(CsvField::text).unwrap_or_default(),
    ]);
    Ok(())
}

#[derive(sqlx::FromRow)]
struct AnswerRow {
    invoice_id: Uuid,
    answered_at: DateTime<Utc>,
    step: String,
    result: String,
    code: String,
    message: String,
    reference: Option<String>,
}

async fn answers(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da nota",
        "Respondida em",
        "Etapa",
        "Resultado",
        "Código",
        "Mensagem",
        "Referência",
    ]);
    let mut after: Option<(Uuid, DateTime<Utc>)> = None;
    loop {
        let rows: Vec<AnswerRow> = sqlx::query_as(
            "SELECT a.invoice_id, a.answered_at, a.step, a.result, a.code, a.message, a.reference
             FROM fiscal.sefaz_answers a
             JOIN fiscal.invoices i ON i.id = a.invoice_id
             WHERE i.company_id = $1
               AND ($2::uuid IS NULL OR (a.invoice_id, a.answered_at) > ($2, $3::timestamptz))
             ORDER BY a.invoice_id, a.answered_at
             LIMIT $4",
        )
        .bind(company_id)
        .bind(after.map(|(invoice_id, _)| invoice_id))
        .bind(after.map(|(_, answered_at)| answered_at))
        .bind(ROWS_PER_QUERY)
        .fetch_all(&mut *conn)
        .await?;
        let last_query = rows.len() < ROWS_PER_QUERY as usize;
        after = rows.last().map(|row| (row.invoice_id, row.answered_at));
        for row in rows {
            let step: SefazStep = row.step.parse().map_err(corrupt)?;
            let result: IssueStatus = row.result.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.invoice_id),
                CsvField::date_time_seconds(row.answered_at),
                CsvField::text(labels::step(step)),
                CsvField::text(labels::status(result)),
                CsvField::text(row.code),
                CsvField::text(row.message),
                row.reference.map(CsvField::text).unwrap_or_default(),
            ]);
        }
        if last_query {
            break;
        }
    }
    csv.finish(ANSWERS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct CorrectionRow {
    id: Uuid,
    invoice_id: Uuid,
    access_key: Option<String>,
    sequence: i16,
    status: String,
    text: String,
    protocol: Option<String>,
    message: Option<String>,
    sent_at: DateTime<Utc>,
    registered_at: Option<DateTime<Utc>>,
}

async fn corrections(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da nota",
        "Chave de acesso",
        "Sequência",
        "Situação",
        "Texto",
        "Protocolo",
        "Mensagem da SEFAZ",
        "Enviada em",
        "Registrada em",
    ]);
    let mut after: Option<(Uuid, i16, Uuid)> = None;
    loop {
        let rows: Vec<CorrectionRow> = sqlx::query_as(
            "SELECT c.id, c.invoice_id, i.access_key, c.sequence, c.status, c.text, c.protocol,
                    c.message, c.sent_at, c.registered_at
             FROM fiscal.invoice_corrections c
             JOIN fiscal.invoices i ON i.id = c.invoice_id
             WHERE c.company_id = $1
               AND ($2::uuid IS NULL OR (c.invoice_id, c.sequence, c.id) > ($2, $3::smallint, $4))
             ORDER BY c.invoice_id, c.sequence, c.id
             LIMIT $5",
        )
        .bind(company_id)
        .bind(after.map(|(invoice_id, _, _)| invoice_id))
        .bind(after.map(|(_, sequence, _)| sequence))
        .bind(after.map(|(_, _, id)| id))
        .bind(ROWS_PER_QUERY)
        .fetch_all(&mut *conn)
        .await?;
        let last_query = rows.len() < ROWS_PER_QUERY as usize;
        after = rows
            .last()
            .map(|row| (row.invoice_id, row.sequence, row.id));
        for row in rows {
            let status: CorrectionStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.invoice_id),
                row.access_key.map(CsvField::text).unwrap_or_default(),
                CsvField::integer(i64::from(row.sequence)),
                CsvField::text(labels::correction(status)),
                CsvField::text(row.text),
                row.protocol.map(CsvField::text).unwrap_or_default(),
                row.message.map(CsvField::text).unwrap_or_default(),
                CsvField::date_time_seconds(row.sent_at),
                row.registered_at
                    .map(CsvField::date_time_seconds)
                    .unwrap_or_default(),
            ]);
        }
        if last_query {
            break;
        }
    }
    csv.finish(CORRECTIONS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct VoidingRow {
    id: Uuid,
    environment: String,
    series: i32,
    first_number: i64,
    last_number: i64,
    status: String,
    reason: String,
    protocol: Option<String>,
    message: Option<String>,
    sent_at: DateTime<Utc>,
    registered_at: Option<DateTime<Utc>>,
}

async fn voidings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Série",
        "Primeiro número",
        "Último número",
        "Ambiente",
        "Situação",
        "Motivo",
        "Protocolo",
        "Mensagem da SEFAZ",
        "Enviada em",
        "Registrada em",
    ]);
    let mut after: Option<Uuid> = None;
    loop {
        let rows: Vec<VoidingRow> = sqlx::query_as(
            "SELECT id, environment, series, first_number, last_number, status, reason, protocol,
                    message, sent_at, registered_at
             FROM fiscal.number_voidings
             WHERE company_id = $1 AND ($2::uuid IS NULL OR id > $2)
             ORDER BY id
             LIMIT $3",
        )
        .bind(company_id)
        .bind(after)
        .bind(ROWS_PER_QUERY)
        .fetch_all(&mut *conn)
        .await?;
        let last_query = rows.len() < ROWS_PER_QUERY as usize;
        after = rows.last().map(|row| row.id);
        for row in rows {
            let environment: NfeEnvironment = row.environment.parse().map_err(corrupt)?;
            let status: CorrectionStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::integer(i64::from(row.series)),
                CsvField::integer(row.first_number),
                CsvField::integer(row.last_number),
                CsvField::text(labels::environment(environment)),
                CsvField::text(labels::correction(status)),
                CsvField::text(row.reason),
                row.protocol.map(CsvField::text).unwrap_or_default(),
                row.message.map(CsvField::text).unwrap_or_default(),
                CsvField::date_time_seconds(row.sent_at),
                row.registered_at
                    .map(CsvField::date_time_seconds)
                    .unwrap_or_default(),
            ]);
        }
        if last_query {
            break;
        }
    }
    csv.finish(VOIDINGS).map_err(corrupt)
}

async fn voiding_files(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let rows: Vec<(String, i32, i64, i64, Vec<u8>)> = sqlx::query_as(
        "SELECT environment, series, first_number, last_number, xml
         FROM fiscal.number_voidings
         WHERE company_id = $1 AND xml IS NOT NULL
         ORDER BY id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(environment, series, first, last, xml)| {
            let range = NumberRange {
                environment: environment.parse().map_err(corrupt)?,
                series,
                first,
                last,
            };
            ExportEntry::new(format!("{VOIDINGS_FOLDER}/{}.xml", range.name()), xml)
                .map_err(corrupt)
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct PlacedNote {
    id: Uuid,
    direction: String,
    access_key: Option<String>,
    deleted_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct FileRow {
    invoice_id: Uuid,
    kind: String,
    storage_key: Option<String>,
    size: i64,
    sha256: String,
    content: Option<Vec<u8>>,
}

async fn choose_notes(
    conn: &mut PgConnection,
    company_id: Uuid,
    limits: NotePages,
) -> Result<NotesOfPages, RepositoryError> {
    let pages: Vec<Vec<Uuid>> = sqlx::query_scalar(
        "SELECT array_agg(id ORDER BY created_at, id)
         FROM (
           SELECT i.id, i.created_at,
                  div(COALESCE(sum(w.weight) OVER (
                        ORDER BY i.created_at, i.id
                        ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING), 0),
                      $2::bigint)::bigint AS page
           FROM fiscal.invoices i
           CROSS JOIN LATERAL (
             SELECT GREATEST($3::bigint, CASE WHEN i.direction = 'received' THEN (
                      SELECT COALESCE(sum(f.size), 0)
                      FROM fiscal.invoice_files f
                      WHERE f.invoice_id = i.id AND f.kind IN ('received_xml', 'received_pdf',
                                     'received_xml_superseded'))
                    ELSE 0 END) + (
                      SELECT COALESCE(sum(octet_length(c.event_xml)), 0)
                      FROM fiscal.invoice_corrections c
                      WHERE c.invoice_id = i.id) AS weight
           ) w
           WHERE i.company_id = $1
         ) placed
         GROUP BY page
         ORDER BY page",
    )
    .bind(company_id)
    .bind(limits.bytes)
    .bind(limits.least_weight())
    .fetch_all(&mut *conn)
    .await?;
    let pages: NotesOfPages = pages.into();
    chosen_notes().insert(company_id, pages.clone());
    Ok(pages)
}

async fn note_files(
    pool: &PgPool,
    company_id: Uuid,
    index: u32,
    limits: NotePages,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    let mut tx = snapshot(pool).await?;
    let chosen = chosen_notes().get(&company_id).cloned();
    let pages = match chosen {
        Some(pages) => pages,
        None => choose_notes(&mut tx, company_id, limits).await?,
    };
    let has_more = index.saturating_add(1) < pages.len();
    if !has_more {
        chosen_notes().remove(&company_id);
    }
    let ids = pages.get(index).cloned().unwrap_or_default();
    let notes: Vec<PlacedNote> = sqlx::query_as(
        "SELECT id, direction, access_key, deleted_at
         FROM fiscal.invoices WHERE company_id = $1 AND id = ANY($2)
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;
    let files: Vec<FileRow> = if ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT f.invoice_id, f.kind, f.storage_key, f.size, f.sha256,
                    CASE WHEN f.storage_key IS NULL THEN f.content END AS content
             FROM fiscal.invoice_files f
             JOIN fiscal.invoices i ON i.id = f.invoice_id
             WHERE f.invoice_id = ANY($1)
               AND (f.storage_key IS NULL OR f.storage_key LIKE 'fiscal/' || i.company_id || '/%')
               AND f.kind IN ('authorized_xml', 'danfe', 'cancellation_xml', 'received_xml',
                              'received_pdf', 'received_xml_superseded')
             ORDER BY array_position($1, f.invoice_id), f.kind",
        )
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?
    };
    let letters: Vec<(Uuid, i16, Vec<u8>)> = sqlx::query_as(
        "SELECT invoice_id, sequence, event_xml
         FROM fiscal.invoice_corrections
         WHERE company_id = $1 AND invoice_id = ANY($2) AND event_xml IS NOT NULL
         ORDER BY array_position($2, invoice_id), sequence",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    let notes: HashMap<Uuid, PlacedNote> = notes.into_iter().map(|note| (note.id, note)).collect();
    let with_danfe: HashSet<Uuid> = files
        .iter()
        .filter(|file| file.kind == FileKind::Danfe.as_str())
        .map(|file| file.invoice_id)
        .collect();
    let mut entries = Vec::with_capacity(files.len());
    for file in files {
        let kind: FileKind = file.kind.parse().map_err(corrupt)?;
        let note = notes.get(&file.invoice_id).ok_or_else(|| {
            RepositoryError::Unexpected("a file of a note not in the page".into())
        })?;
        let rendered = match &file.content {
            Some(content) if kind == FileKind::AuthorizedXml && !with_danfe.contains(&note.id) => {
                rendered_danfe(note.id, content).await
            }
            _ => None,
        };
        if let Some(path) = file_path(note, kind)? {
            let entry = match (file.storage_key, file.content) {
                (Some(key), _) => {
                    let size = u64::try_from(file.size).map_err(|_| {
                        RepositoryError::Unexpected("a note's file has a negative size".into())
                    })?;
                    ExportEntry::stored_checked(path, key, size, file.sha256)
                }
                (None, Some(content)) => ExportEntry::new(path, content),
                (None, None) => {
                    return Err(RepositoryError::Unexpected(
                        "a note's file is in no place".into(),
                    ));
                }
            };
            entries.push(entry.map_err(corrupt)?);
        }
        if let (Some(pdf), Some(path)) = (rendered, file_path(note, FileKind::Danfe)?) {
            entries.push(ExportEntry::new(path, pdf).map_err(corrupt)?);
        }
    }
    for (invoice_id, sequence, xml) in letters {
        let name = notes
            .get(&invoice_id)
            .and_then(|note| note.access_key.clone())
            .unwrap_or_else(|| invoice_id.to_string());
        let path = format!("{ISSUED_FOLDER}/{name}-cce-{sequence}.xml");
        entries.push(ExportEntry::new(path, xml).map_err(corrupt)?);
    }
    Ok((entries, has_more))
}

async fn rendered_danfe(invoice_id: Uuid, authorized_xml: &[u8]) -> Option<Vec<u8>> {
    let xml = String::from_utf8_lossy(authorized_xml).into_owned();
    match tokio::task::spawn_blocking(move || danfe::render(&xml)).await {
        Ok(Ok(pdf)) => Some(pdf),
        Ok(Err(_)) => {
            tracing::warn!(invoice_id = %invoice_id, error = "danfe_render_failed", "the DANFE could not be rendered for the export");
            None
        }
        Err(_) => {
            tracing::warn!(invoice_id = %invoice_id, error = "danfe_render_stopped", "the DANFE rendering stopped during the export");
            None
        }
    }
}

fn file_path(note: &PlacedNote, kind: FileKind) -> Result<Option<String>, RepositoryError> {
    let direction: InvoiceDirection = note.direction.parse().map_err(corrupt)?;
    let id = note.id.to_string();
    let name = match (direction, note.access_key.as_deref(), note.deleted_at) {
        (InvoiceDirection::Issued, Some(key), _)
        | (InvoiceDirection::Received, Some(key), None) => key,
        _ => id.as_str(),
    };
    Ok(match kind {
        FileKind::AuthorizedXml => Some(format!("{ISSUED_FOLDER}/{name}.xml")),
        FileKind::Danfe => Some(format!("{ISSUED_FOLDER}/{name}.pdf")),
        FileKind::CancellationXml => Some(format!("{ISSUED_FOLDER}/{name}-cancelamento.xml")),
        FileKind::ReceivedXml => Some(format!("{RECEIVED_FOLDER}/{name}.xml")),
        FileKind::ReceivedPdf => Some(format!("{RECEIVED_FOLDER}/{name}.pdf")),
        FileKind::ReceivedXmlSuperseded => {
            Some(format!("{RECEIVED_FOLDER}/{name}-substituido.xml"))
        }
        FileKind::SignedXml => None,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fmt::{Debug, Write};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use chrono::{DateTime, Utc};
    use sha2::{Digest, Sha256};
    use shared_kernel::RepositoryError;
    use shared_kernel::export::{ExportContent, ExportEntry, StoredCheck};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{NotePages, export_company_page, note_files};
    use crate::application::usecases::fixtures::access_key;
    use crate::infra::database::testing::migrate;

    const BOM: &str = "\u{feff}";
    const TABLES: [&str; 10] = [
        "fiscal/perfil_fiscal.csv",
        "fiscal/perfis_fiscais_de_clientes.csv",
        "fiscal/perfis_fiscais_dos_parceiros.csv",
        "fiscal/regras_fiscais.csv",
        "fiscal/vigencias_das_regras_fiscais.csv",
        "fiscal/dados_fiscais_dos_produtos.csv",
        "fiscal/notas.csv",
        "fiscal/respostas_da_sefaz.csv",
        "fiscal/cartas_de_correcao.csv",
        "fiscal/inutilizacoes.csv",
    ];

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn text(entries: &[ExportEntry], path: &str) -> String {
        let entry = entries
            .iter()
            .find(|entry| entry.path() == path)
            .unwrap_or_else(|| panic!("{path} is missing"));
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    }

    fn lines(entries: &[ExportEntry], path: &str) -> Vec<String> {
        text(entries, path)
            .trim_start_matches(BOM)
            .split("\r\n")
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn paths(entries: &[ExportEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| entry.path().to_string())
            .collect()
    }

    async fn page(pool: &PgPool, company_id: Uuid, page: u32) -> (Vec<ExportEntry>, bool) {
        export_company_page(pool, company_id, page).await.unwrap()
    }

    async fn every_page(pool: &PgPool, company_id: Uuid) -> Vec<ExportEntry> {
        let mut entries = Vec::new();
        let mut number = 1;
        loop {
            let (files, has_more) = page(pool, company_id, number).await;
            entries.extend(files);
            if !has_more {
                return entries;
            }
            number += 1;
        }
    }

    async fn small_pages(pool: &PgPool, company_id: Uuid, limits: NotePages) -> Vec<Vec<String>> {
        let mut pages = Vec::new();
        let mut index = 0;
        loop {
            let (files, has_more) = note_files(pool, company_id, index, limits).await.unwrap();
            pages.push(paths(&files));
            if !has_more {
                return pages;
            }
            index += 1;
        }
    }

    struct Seed<'a> {
        pool: &'a PgPool,
    }

    struct Issued<'a> {
        company_id: Uuid,
        rule_id: Uuid,
        number: &'a str,
        key: Option<String>,
        status: &'a str,
        created_at: &'a str,
        additional_info: Option<&'a str>,
    }

    struct Received<'a> {
        company_id: Uuid,
        kind: &'a str,
        key: Option<String>,
        issuer_name: &'a str,
        created_at: &'a str,
        deleted_at: Option<&'a str>,
    }

    impl Seed<'_> {
        async fn profile(&self, company_id: Uuid) {
            sqlx::query(
                "INSERT INTO fiscal.profiles
                   (company_id, legal_name, trade_name, state_registration, tax_regime, street,
                    number, complement, district, city, city_code, state, zip, environment, series,
                    next_number, updated_at)
                 VALUES ($1, 'Cerealista Boa Safra Ltda', 'Boa Safra', '9012345678', 'normal',
                         'Rua das Flores', '100', NULL, 'Centro', 'Curitiba', '4106902', 'PR',
                         '80010000', 'homologation', 1, 2, $2)",
            )
            .bind(company_id)
            .bind(at("2026-10-15T13:30:00Z"))
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn certificate(&self, company_id: Uuid) {
            sqlx::query(
                "INSERT INTO fiscal.certificates (company_id, pfx, password, owner, expires_at)
                 VALUES ($1, 'PFX-SELADO-SECRETO'::bytea, 'SENHA-SELADA-SECRETA'::bytea,
                         'TITULAR DO CERTIFICADO', $2)",
            )
            .bind(company_id)
            .bind(at("2027-10-15T13:30:00Z"))
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn tax_profile(
            &self,
            company_id: Uuid,
            name: &str,
            system_key: Option<&str>,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO fiscal.customer_tax_profiles
                   (id, company_id, name, system_key, created_at, deleted_at)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(system_key)
            .bind(at("2026-10-15T13:30:00Z"))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn partner_tax_profile(&self, company_id: Uuid, partner_id: Uuid, profile_id: Uuid) {
            sqlx::query(
                "INSERT INTO fiscal.partner_tax_profiles (company_id, partner_id, profile_id)
                 VALUES ($1, $2, $3)",
            )
            .bind(company_id)
            .bind(partner_id)
            .bind(profile_id)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn rule(
            &self,
            company_id: Uuid,
            profile_id: Uuid,
            nature: &str,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO fiscal.tax_rules
                   (id, company_id, name, operation, profile_id, destination, ncm, nature, cfop,
                    taxes, additional_info, created_at, deleted_at)
                 VALUES ($1, $2, $3, 'sale', $4, 'in_state', '10059010', $5, '5101',
                         '{\"cst\": \"41\"}'::jsonb, 'Texto legal', $6, $7)",
            )
            .bind(id)
            .bind(company_id)
            .bind(format!("Venda {id}"))
            .bind(profile_id)
            .bind(nature)
            .bind(at("2026-10-15T13:30:00Z"))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            crate::infra::database::testing::version_rules(self.pool).await;
            id
        }

        async fn product_tax(&self, company_id: Uuid, product_id: Uuid) {
            sqlx::query(
                "INSERT INTO fiscal.product_taxes (company_id, product_id, ncm, unit)
                 VALUES ($1, $2, '10059010', 'KG')",
            )
            .bind(company_id)
            .bind(product_id)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn issued(&self, note: Issued<'_>) -> (Uuid, Uuid) {
            let (id, sale_id) = (Uuid::now_v7(), Uuid::now_v7());
            sqlx::query(
                "INSERT INTO fiscal.invoices
                   (id, company_id, direction, kind, access_key, number, series, issuer_document,
                    issuer_name, recipient_document, issued_on, total, created_at, deleted_at,
                    environment)
                 VALUES ($1, $2, 'issued', 'nfe', $3, $4, '1', '11222333000181',
                         'Cerealista Boa Safra Ltda', '52998224725', '2026-10-15', 6500000, $5,
                         NULL, 'homologation')",
            )
            .bind(id)
            .bind(note.company_id)
            .bind(note.key)
            .bind(note.number)
            .bind(at(note.created_at))
            .execute(self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
                 VALUES ($1, 'sale', $2)",
            )
            .bind(id)
            .bind(sale_id)
            .execute(self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO fiscal.issued_invoices
                   (invoice_id, sale_id, status, environment, tax_rule_id, processing_since,
                    additional_info, tax_rule_version_id)
                 VALUES ($1, $2, $3, 'homologation', $4, $5, $6, $4)",
            )
            .bind(id)
            .bind(sale_id)
            .bind(note.status)
            .bind(note.rule_id)
            .bind(at(note.created_at))
            .bind(note.additional_info)
            .execute(self.pool)
            .await
            .unwrap();
            (id, sale_id)
        }

        async fn received(&self, note: Received<'_>) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO fiscal.invoices
                   (id, company_id, direction, kind, access_key, number, series, issuer_document,
                    issuer_name, recipient_document, issued_on, total, created_at, deleted_at)
                 VALUES ($1, $2, 'received', $3, $4, '77', NULL, '52998224725', $5, NULL,
                         '2026-10-01', 2196050, $6, $7)",
            )
            .bind(id)
            .bind(note.company_id)
            .bind(note.kind)
            .bind(note.key)
            .bind(note.issuer_name)
            .bind(at(note.created_at))
            .bind(note.deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn plain_received(&self, company_id: Uuid, created_at: &str, pdf: &[u8]) -> Uuid {
            let id = self
                .received(Received {
                    company_id,
                    kind: "other",
                    key: None,
                    issuer_name: "Produtor",
                    created_at,
                    deleted_at: None,
                })
                .await;
            self.file(id, "received_pdf", pdf).await;
            id
        }

        async fn file(&self, invoice_id: Uuid, kind: &str, content: &[u8]) {
            let digest: String = Sha256::digest(content)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            sqlx::query(
                "INSERT INTO fiscal.invoice_files
                   (invoice_id, kind, content_type, size, sha256, content)
                 VALUES ($1, $2, 'application/octet-stream', $3, $4, $5)",
            )
            .bind(invoice_id)
            .bind(kind)
            .bind(content.len() as i64)
            .bind(digest)
            .bind(content)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn answer(
            &self,
            invoice_id: Uuid,
            step: &str,
            result: &str,
            message: &str,
            when: &str,
        ) {
            sqlx::query(
                "INSERT INTO fiscal.sefaz_answers
                   (invoice_id, answered_at, step, result, code, message, reference)
                 VALUES ($1, $2, $3, $4, '100', $5, '141260000000001')",
            )
            .bind(invoice_id)
            .bind(at(when))
            .bind(step)
            .bind(result)
            .bind(message)
            .execute(self.pool)
            .await
            .unwrap();
        }

        async fn cancellation(&self, invoice_id: Uuid) {
            sqlx::query(
                "INSERT INTO fiscal.invoice_cancellations (invoice_id, reason, protocol, canceled_at)
                 VALUES ($1, 'Venda desfeita a pedido do comprador', '141260000000002', $2)",
            )
            .bind(invoice_id)
            .bind(at("2026-10-15T15:00:00Z"))
            .execute(self.pool)
            .await
            .unwrap();
        }
    }

    struct Company {
        id: Uuid,
        producer_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
        rule_id: Uuid,
        issued_id: Uuid,
        sale_id: Uuid,
        issued_key: String,
        received_id: Uuid,
        received_key: String,
        paper_id: Uuid,
    }

    async fn company(seed: &Seed<'_>, seed_number: u64) -> Company {
        let id = Uuid::now_v7();
        seed.profile(id).await;
        seed.certificate(id).await;
        let producer_id = seed
            .tax_profile(id, "Produtor rural", Some("rural_producer"), None)
            .await;
        let partner_id = Uuid::now_v7();
        seed.partner_tax_profile(id, partner_id, producer_id).await;
        let rule_id = seed
            .rule(
                id,
                producer_id,
                "Venda de produção do estabelecimento",
                None,
            )
            .await;
        let product_id = Uuid::now_v7();
        seed.product_tax(id, product_id).await;

        let issued_key = access_key(seed_number).as_str().to_string();
        let (issued_id, sale_id) = seed
            .issued(Issued {
                company_id: id,
                rule_id,
                number: "1",
                key: Some(issued_key.clone()),
                status: "canceled",
                created_at: "2026-10-15T13:30:00Z",
                additional_info: Some("Pedido 123"),
            })
            .await;
        seed.answer(
            issued_id,
            "transmission",
            "authorized",
            "Autorizado o uso da NF-e",
            "2026-10-15T13:31:05Z",
        )
        .await;
        seed.answer(
            issued_id,
            "cancellation",
            "canceled",
            "Evento registrado",
            "2026-10-15T15:00:00Z",
        )
        .await;
        seed.cancellation(issued_id).await;
        seed.file(issued_id, "signed_xml", b"<NFe>assinada</NFe>")
            .await;
        seed.file(
            issued_id,
            "authorized_xml",
            b"<nfeProc>autorizada</nfeProc>",
        )
        .await;
        seed.file(issued_id, "danfe", b"%PDF-danfe").await;
        seed.file(issued_id, "cancellation_xml", b"<procEventoNFe/>")
            .await;

        let received_key = access_key(seed_number + 1).as_str().to_string();
        let received_id = seed
            .received(Received {
                company_id: id,
                kind: "nfe",
                key: Some(received_key.clone()),
                issuer_name: "João da Silva",
                created_at: "2026-10-15T14:00:00Z",
                deleted_at: None,
            })
            .await;
        seed.file(received_id, "received_xml", b"<nfeProc>recebida</nfeProc>")
            .await;
        seed.file(received_id, "received_pdf", b"%PDF-recebida")
            .await;
        let paper_id = seed
            .plain_received(id, "2026-10-15T14:30:00Z", b"%PDF-papel")
            .await;

        Company {
            id,
            producer_id,
            partner_id,
            product_id,
            rule_id,
            issued_id,
            sale_id,
            issued_key,
            received_id,
            received_key,
            paper_id,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_first_page_has_every_table_with_its_pt_br_header_and_says_note_files_follow(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 100).await;

        let (files, has_more) = page(&pool, company.id, 1).await;

        assert_eq!(paths(&files), TABLES);
        assert!(has_more);
        let headers: Vec<String> = TABLES
            .iter()
            .map(|path| lines(&files, path)[0].clone())
            .collect();
        assert_eq!(
            headers,
            [
                "Id da companhia;Razão social;Nome fantasia;Inscrição estadual;Regime tributário;Rua;Número;Complemento;Bairro;Cidade;Código IBGE da cidade;UF;CEP;Ambiente;Série;Próximo número (homologação);Próximo número (produção);Atualizado em;Titular do certificado;Certificado vence em;Meio de pagamento das parcelas",
                "Id;Nome;Perfil do sistema;Criado em;Removido em",
                "Id do parceiro;Id do perfil fiscal",
                "Id;Nome;Operação;Id do perfil fiscal;Destino;NCM;Natureza da operação;CFOP;Impostos;Informações complementares;Criada em;Removida em",
                "Id;Id da regra;Vale a partir de;Natureza da operação;CFOP;Impostos;Informações complementares;Criada em;Removida em",
                "Id do produto;NCM;Unidade",
                "Id;Direção;Espécie;Chave de acesso;Número;Série;Documento do emitente;Nome do emitente;Documento do destinatário;Data de emissão;Valor total;Operação;Id da operação;Situação;Ambiente;Id da regra fiscal;Informações complementares;Motivo do cancelamento;Protocolo do cancelamento;Cancelada em;Criada em;Removida em;Mês do lançamento;Observação do lançamento;Id do ticket;Código do ticket ao ligar",
                "Id da nota;Respondida em;Etapa;Resultado;Código;Mensagem;Referência",
                "Id da nota;Chave de acesso;Sequência;Situação;Texto;Protocolo;Mensagem da SEFAZ;Enviada em;Registrada em",
                "Série;Primeiro número;Último número;Ambiente;Situação;Motivo;Protocolo;Mensagem da SEFAZ;Enviada em;Registrada em",
            ]
        );
        for path in TABLES {
            assert!(text(&files, path).starts_with(BOM), "{path}");
            assert!(text(&files, path).ends_with("\r\n"), "{path}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_tables_carry_each_value_with_the_labels_users_read(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 200).await;
        let ticket_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.invoice_tickets
               (invoice_id, ticket_id, company_id, ticket_code, created_at)
             VALUES ($1, $2, $3, '48213', now())",
        )
        .bind(company.received_id)
        .bind(ticket_id)
        .bind(company.id)
        .execute(&pool)
        .await
        .unwrap();

        let (files, _) = page(&pool, company.id, 1).await;

        assert_eq!(
            lines(&files, TABLES[0])[1],
            format!(
                "{};Cerealista Boa Safra Ltda;Boa Safra;9012345678;Regime normal;Rua das Flores;100;;Centro;Curitiba;4106902;PR;80010000;Homologação;1;2;;15/10/2026 10:30;TITULAR DO CERTIFICADO;15/10/2027 10:30;",
                company.id
            )
        );
        assert_eq!(
            lines(&files, TABLES[1])[1],
            format!(
                "{};Produtor rural;Produtor rural;15/10/2026 10:30;",
                company.producer_id
            )
        );
        assert_eq!(
            lines(&files, TABLES[2])[1],
            format!("{};{}", company.partner_id, company.producer_id)
        );
        assert_eq!(
            lines(&files, TABLES[3])[1],
            format!(
                "{rule};Venda {rule};Venda;{profile};Dentro do estado;10059010;Venda de produção do estabelecimento;5101;\"{{\"\"cst\"\": \"\"41\"\"}}\";Texto legal;15/10/2026 10:30;",
                rule = company.rule_id,
                profile = company.producer_id
            )
        );
        assert_eq!(
            lines(&files, TABLES[4])[1],
            format!(
                "{rule};{rule};;Venda de produção do estabelecimento;5101;\"{{\"\"cst\"\": \"\"41\"\"}}\";Texto legal;15/10/2026 10:30;",
                rule = company.rule_id
            )
        );
        assert_eq!(
            lines(&files, TABLES[5])[1],
            format!("{};10059010;KG", company.product_id)
        );
        let notes = lines(&files, TABLES[6]);
        assert_eq!(notes.len(), 4);
        assert_eq!(
            notes[1],
            format!(
                "{};Emitida;NF-e (modelo 55);{};1;1;11222333000181;Cerealista Boa Safra Ltda;52998224725;15/10/2026;65000,00;Venda;{};Cancelada;Homologação;{};Pedido 123;Venda desfeita a pedido do comprador;141260000000002;15/10/2026 12:00;15/10/2026 10:30;;;;;",
                company.issued_id, company.issued_key, company.sale_id, company.rule_id
            )
        );
        assert_eq!(
            notes[2],
            format!(
                "{};Recebida;NF-e (modelo 55);{};77;;52998224725;João da Silva;;01/10/2026;21960,50;;;;;;;;;;15/10/2026 11:00;;;;{ticket_id};48213",
                company.received_id, company.received_key
            )
        );
        assert!(notes[3].starts_with(&format!("{};Recebida;Outra;;77;", company.paper_id)));
        assert_eq!(
            lines(&files, TABLES[7])[1..],
            [
                format!(
                    "{};15/10/2026 10:31:05;Envio;Autorizada;100;Autorizado o uso da NF-e;141260000000001",
                    company.issued_id
                ),
                format!(
                    "{};15/10/2026 12:00:00;Cancelamento;Cancelada;100;Evento registrado;141260000000001",
                    company.issued_id
                ),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_note_files_go_as_stored_under_their_access_key_or_their_id_and_a_missing_danfe_is_rendered(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 300).await;
        let without_danfe_key = access_key(310).as_str().to_string();
        let (without_danfe, _) = seed
            .issued(Issued {
                company_id: company.id,
                rule_id: company.rule_id,
                number: "2",
                key: Some(without_danfe_key.clone()),
                status: "authorized",
                created_at: "2026-10-15T16:00:00Z",
                additional_info: None,
            })
            .await;
        seed.file(
            without_danfe,
            "authorized_xml",
            crate::infra::gateways::danfe::data::tests::authorized_xml().as_bytes(),
        )
        .await;
        let unreadable_key = access_key(320).as_str().to_string();
        let (unreadable, _) = seed
            .issued(Issued {
                company_id: company.id,
                rule_id: company.rule_id,
                number: "3",
                key: Some(unreadable_key.clone()),
                status: "authorized",
                created_at: "2026-10-15T17:00:00Z",
                additional_info: None,
            })
            .await;
        seed.file(unreadable, "authorized_xml", b"<nfeProc>3</nfeProc>")
            .await;

        let (files, has_more) = page(&pool, company.id, 2).await;

        assert!(!has_more);
        let issued = format!("fiscal/notas/emitidas/{}", company.issued_key);
        let received = format!("fiscal/notas/recebidas/{}", company.received_key);
        assert_eq!(
            paths(&files),
            [
                format!("{issued}.xml"),
                format!("{issued}-cancelamento.xml"),
                format!("{issued}.pdf"),
                format!("{received}.pdf"),
                format!("{received}.xml"),
                format!("fiscal/notas/recebidas/{}.pdf", company.paper_id),
                format!("fiscal/notas/emitidas/{without_danfe_key}.xml"),
                format!("fiscal/notas/emitidas/{without_danfe_key}.pdf"),
                format!("fiscal/notas/emitidas/{unreadable_key}.xml"),
            ]
        );
        let rendered = format!("fiscal/notas/emitidas/{without_danfe_key}.pdf");
        assert!(
            files
                .iter()
                .find(|entry| entry.path() == rendered)
                .is_some_and(|entry| entry.bytes().starts_with(b"%PDF-"))
        );
        assert_eq!(
            text(&files, &format!("{issued}.xml")),
            "<nfeProc>autorizada</nfeProc>"
        );
        assert_eq!(text(&files, &format!("{issued}.pdf")), "%PDF-danfe");
        assert_eq!(text(&files, &format!("{received}.pdf")), "%PDF-recebida");
        assert!(
            files
                .iter()
                .all(|entry| entry.bytes() != b"<NFe>assinada</NFe>")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_received_file_in_the_bucket_goes_as_a_stored_entry_with_its_key(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let in_bucket = seed
            .plain_received(company_id, "2026-10-15T14:30:00Z", b"%PDF-balde")
            .await;
        let inline = seed
            .plain_received(company_id, "2026-10-15T14:31:00Z", b"%PDF-banco")
            .await;
        let foreign = seed
            .plain_received(company_id, "2026-10-15T14:32:00Z", b"%PDF-fora")
            .await;
        let key = format!("fiscal/{company_id}/{}", Uuid::now_v7());
        for (id, key) in [
            (in_bucket, key.clone()),
            (
                foreign,
                format!("fiscal/{}/{}", Uuid::now_v7(), Uuid::now_v7()),
            ),
        ] {
            sqlx::query(
                "UPDATE fiscal.invoice_files SET storage_key = $2, content = NULL
                 WHERE invoice_id = $1",
            )
            .bind(id)
            .bind(key)
            .execute(&pool)
            .await
            .unwrap();
        }

        let files = every_page(&pool, company_id).await;
        let entry = |id: Uuid| {
            let path = format!("fiscal/notas/recebidas/{id}.pdf");
            files.iter().find(|entry| entry.path() == path)
        };

        assert!(entry(in_bucket).unwrap().content() == &ExportContent::Stored { key });
        assert_eq!(
            entry(in_bucket).unwrap().stored_check(),
            Some(&StoredCheck {
                size_bytes: 10,
                sha256: Sha256::digest(b"%PDF-balde")
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect(),
            })
        );
        assert_eq!(entry(inline).unwrap().stored_check(), None);
        assert!(entry(inline).unwrap().content() == &ExportContent::Bytes(b"%PDF-banco".to_vec()));
        assert!(entry(foreign).is_none());
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_fiscal_data_has_its_headers_and_no_note_pages(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();

        let (files, has_more) = page(&pool, company_id, 1).await;
        let (notes, more_notes) = page(&pool, company_id, 2).await;

        assert_eq!(paths(&files), TABLES);
        for path in TABLES {
            assert_eq!(lines(&files, path).len(), 1, "{path}");
        }
        assert!(!has_more);
        assert!(notes.is_empty());
        assert!(!more_notes);
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_data_and_files_never_appear(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let mine = company(&seed, 400).await;
        let other = company(&seed, 500).await;

        let exported = every_page(&pool, mine.id).await;

        let everything: String = exported
            .iter()
            .map(|entry| String::from_utf8_lossy(entry.bytes()).to_string())
            .collect::<Vec<_>>()
            .join("\n");
        for foreign in [
            other.id,
            other.producer_id,
            other.partner_id,
            other.product_id,
            other.rule_id,
            other.issued_id,
            other.received_id,
            other.paper_id,
        ] {
            assert!(!everything.contains(&foreign.to_string()), "{foreign}");
        }
        assert!(!everything.contains(&other.issued_key));
        assert!(
            paths(&exported).iter().all(
                |path| !path.contains(&other.issued_key) && !path.contains(&other.received_key)
            )
        );
        assert!(everything.contains(&mine.issued_id.to_string()));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removed_company_is_exported_with_its_removed_records_and_their_files(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 600).await;
        let removed_profile = seed
            .tax_profile(
                company.id,
                "Cooperativa",
                None,
                Some("2026-10-16T13:00:00Z"),
            )
            .await;
        let removed_rule = seed
            .rule(
                company.id,
                company.producer_id,
                "Venda antiga",
                Some("2026-10-16T13:00:00Z"),
            )
            .await;
        let removed_note = seed
            .received(Received {
                company_id: company.id,
                kind: "nfe",
                key: Some(company.received_key.clone()),
                issuer_name: "João da Silva",
                created_at: "2026-10-01T14:00:00Z",
                deleted_at: Some("2026-10-02T14:00:00Z"),
            })
            .await;
        seed.file(removed_note, "received_xml", b"<nfeProc>removida</nfeProc>")
            .await;

        let exported = every_page(&pool, company.id).await;

        assert!(
            lines(&exported, TABLES[1])
                .iter()
                .any(|line| line.starts_with(&removed_profile.to_string())
                    && line.ends_with("16/10/2026 10:00"))
        );
        assert!(
            lines(&exported, TABLES[3])
                .iter()
                .any(|line| line.starts_with(&removed_rule.to_string())
                    && line.ends_with("16/10/2026 10:00"))
        );
        assert!(
            lines(&exported, TABLES[6])
                .iter()
                .any(|line| line.starts_with(&removed_note.to_string())
                    && line.ends_with("02/10/2026 11:00;;;;"))
        );
        assert_eq!(
            text(
                &exported,
                &format!("fiscal/notas/recebidas/{removed_note}.xml")
            ),
            "<nfeProc>removida</nfeProc>"
        );
        assert_eq!(
            text(
                &exported,
                &format!("fiscal/notas/recebidas/{}.xml", company.received_key)
            ),
            "<nfeProc>recebida</nfeProc>"
        );
        let unique: BTreeSet<String> = paths(&exported).into_iter().collect();
        assert_eq!(unique.len(), exported.len());
    }

    #[sqlx::test(migrations = false)]
    async fn of_the_certificate_only_its_owner_and_expiry_are_exported_never_the_file_or_password(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 700).await;

        let exported = every_page(&pool, company.id).await;

        for entry in &exported {
            let content = String::from_utf8_lossy(entry.bytes());
            for secret in ["PFX-SELADO-SECRETO", "SENHA-SELADA-SECRETA"] {
                assert!(!content.contains(secret), "{} holds {secret}", entry.path());
            }
            assert!(!entry.path().contains("certificado"));
        }
        assert!(
            lines(&exported, TABLES[0])[1].ends_with(";TITULAR DO CERTIFICADO;15/10/2027 10:30;")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn texts_that_look_like_formulas_are_guarded(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let profile_id = seed
            .tax_profile(company_id, "+Cooperativa", None, None)
            .await;
        seed.rule(company_id, profile_id, "-1+1", None).await;
        let note = seed
            .received(Received {
                company_id,
                kind: "other",
                key: None,
                issuer_name: "=HIPERLINK(\"http://x\")",
                created_at: "2026-10-15T13:30:00Z",
                deleted_at: None,
            })
            .await;

        let (files, _) = page(&pool, company_id, 1).await;

        assert!(lines(&files, TABLES[1])[1].contains(";'+Cooperativa;"));
        assert!(lines(&files, TABLES[3])[1].contains(";'-1+1;"));
        assert_eq!(
            lines(&files, TABLES[6])[1],
            format!(
                "{note};Recebida;Outra;;77;;52998224725;\"'=HIPERLINK(\"\"http://x\"\")\";;01/10/2026;21960,50;;;;;;;;;;15/10/2026 10:30;;;;;"
            )
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_page_holds_at_most_fifty_notes_and_says_when_more_follow(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let mut ids = Vec::new();
        for minute in 0..51 {
            let created_at = format!("2026-10-15T13:{minute:02}:00Z");
            ids.push(seed.plain_received(company_id, &created_at, b"%PDF").await);
        }

        let (first, more_after_first) = page(&pool, company_id, 2).await;
        let (second, more_after_second) = page(&pool, company_id, 3).await;
        let (beyond, more_beyond) = page(&pool, company_id, 4).await;

        assert_eq!(first.len(), 50);
        assert!(more_after_first);
        assert_eq!(
            paths(&second),
            [format!("fiscal/notas/recebidas/{}.pdf", ids[50])]
        );
        assert!(!more_after_second);
        assert!(beyond.is_empty());
        assert!(!more_beyond);
        let expected: Vec<String> = ids
            .iter()
            .map(|id| format!("fiscal/notas/recebidas/{id}.pdf"))
            .collect();
        assert_eq!([paths(&first), paths(&second)].concat(), expected);
    }

    #[sqlx::test(migrations = false)]
    async fn a_received_note_deleted_for_good_between_two_pages_leaves_no_other_out(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let mut ids = Vec::new();
        for minute in 0..53 {
            let created_at = format!("2026-10-15T13:{minute:02}:00Z");
            ids.push(seed.plain_received(company_id, &created_at, b"%PDF").await);
        }

        let (_, notes_follow) = page(&pool, company_id, 1).await;
        let (first, more) = page(&pool, company_id, 2).await;
        let deleted = [ids[3], ids[4], ids[51]];
        sqlx::query("DELETE FROM fiscal.invoices WHERE id = ANY($1)")
            .bind(&deleted[..])
            .execute(&pool)
            .await
            .unwrap();
        let (second, more_after_second) = page(&pool, company_id, 3).await;

        assert!(notes_follow && more && !more_after_second);
        assert_eq!(first.len(), 50);
        assert_eq!(
            paths(&second),
            [ids[50], ids[52]].map(|id| format!("fiscal/notas/recebidas/{id}.pdf"))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_page_holds_its_byte_budget_plus_at_most_one_note(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let mut sizes = Vec::new();
        for (minute, size) in [400, 400, 400, 900, 50, 50, 700, 300]
            .into_iter()
            .enumerate()
        {
            let created_at = format!("2026-10-15T13:{minute:02}:00Z");
            let id = seed
                .plain_received(company_id, &created_at, &vec![b'x'; size])
                .await;
            sizes.push((format!("fiscal/notas/recebidas/{id}.pdf"), size));
        }
        let limits = NotePages {
            notes: 10,
            bytes: 1_000,
        };

        let pages = small_pages(&pool, company_id, limits).await;

        let size_of = |path: &String| {
            sizes
                .iter()
                .find(|(stored, _)| stored == path)
                .map(|(_, size)| *size)
                .unwrap()
        };
        for page in &pages {
            let bytes: usize = page.iter().map(size_of).sum();
            let largest = page.iter().map(size_of).max().unwrap_or_default();
            assert!(bytes <= 1_000 + largest, "{bytes} in {page:?}");
        }
        assert!(pages.len() > 2);
        let all: Vec<String> = pages.concat();
        let expected: Vec<String> = sizes.iter().map(|(path, _)| path.clone()).collect();
        assert_eq!(all, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn the_count_bound_holds_for_notes_with_tiny_files(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        for minute in 0..7 {
            let created_at = format!("2026-10-15T13:{minute:02}:00Z");
            seed.plain_received(company_id, &created_at, b"x").await;
        }

        let pages = small_pages(
            &pool,
            company_id,
            NotePages {
                notes: 3,
                bytes: 1_000,
            },
        )
        .await;

        assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [3, 3, 1]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_note_authorized_or_added_between_pages_moves_no_page_edge(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let profile_id = seed
            .tax_profile(company_id, "Produtor rural", Some("rural_producer"), None)
            .await;
        let rule_id = seed.rule(company_id, profile_id, "Venda", None).await;
        let processing_key = access_key(800).as_str().to_string();
        let (processing, _) = seed
            .issued(Issued {
                company_id,
                rule_id,
                number: "1",
                key: Some(processing_key.clone()),
                status: "processing",
                created_at: "2026-10-15T13:00:00Z",
                additional_info: None,
            })
            .await;
        for minute in 1..8 {
            let created_at = format!("2026-10-15T13:{minute:02}:00Z");
            seed.plain_received(company_id, &created_at, &[b'x'; 300])
                .await;
        }
        let limits = NotePages {
            notes: 3,
            bytes: 1_000,
        };
        let before = small_pages(&pool, company_id, limits).await;

        seed.file(processing, "authorized_xml", &[b'x'; 900]).await;
        seed.file(processing, "danfe", &[b'x'; 900]).await;
        let added = seed
            .plain_received(company_id, "2026-10-15T14:00:00Z", b"novo")
            .await;
        let after = small_pages(&pool, company_id, limits).await;

        let authorized = [
            format!("fiscal/notas/emitidas/{processing_key}.xml"),
            format!("fiscal/notas/emitidas/{processing_key}.pdf"),
            format!("fiscal/notas/recebidas/{added}.pdf"),
        ];
        for (index, page) in before.iter().enumerate() {
            let kept: Vec<&String> = after[index]
                .iter()
                .filter(|path| !authorized.contains(path))
                .collect();
            assert_eq!(kept, page.iter().collect::<Vec<_>>(), "page {index}");
        }
        assert!(after[0].contains(&authorized[0]));
        assert!(after.last().unwrap().contains(&authorized[2]));
        assert_eq!(after.concat().len(), before.concat().len() + 3);
    }

    #[sqlx::test(migrations = false)]
    async fn page_zero_does_not_exist(pool: PgPool) {
        migrate(&pool).await;

        assert!(matches!(
            export_company_page(&pool, Uuid::now_v7(), 0).await,
            Err(RepositoryError::Unexpected(_))
        ));
    }

    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<String>>>);

    struct Fields(String);

    impl tracing::field::Visit for Fields {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn Debug) {
            let _ = write!(self.0, "{}={:?} ", field.name(), value);
        }
    }

    impl tracing::Subscriber for Logs {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            let mut fields = Fields(String::new());
            event.record(&mut fields);
            self.0
                .lock()
                .unwrap()
                .push(format!("{} {}", event.metadata().level(), fields.0));
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    async fn wait_until_a_query_waits_for_a_lock(pool: &PgPool) {
        for _ in 0..2_000 {
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_stat_activity
                                WHERE datname = current_database() AND wait_event_type = 'Lock')",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("no query ever waited for the lock");
    }

    async fn rule_for(seed: &Seed<'_>, company_id: Uuid) -> Uuid {
        let profile_id = seed
            .tax_profile(company_id, "Produtor rural", Some("rural_producer"), None)
            .await;
        seed.rule(company_id, profile_id, "Venda", None).await
    }

    fn every_byte(length: usize) -> Vec<u8> {
        (0..=255u8).cycle().take(length).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn the_first_page_reads_one_snapshot_whatever_is_saved_while_it_is_read(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE fiscal.product_taxes IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *holder)
            .await
            .unwrap();
        let reader = tokio::spawn({
            let pool = pool.clone();
            async move { export_company_page(&pool, company_id, 1).await }
        });
        wait_until_a_query_waits_for_a_lock(&pool).await;

        seed.plain_received(company_id, "2026-10-15T13:30:00Z", b"%PDF")
            .await;
        holder.commit().await.unwrap();
        let (files, has_more) = reader.await.unwrap().unwrap();

        assert_eq!(lines(&files, TABLES[6]).len(), 1);
        assert!(!has_more);
        let (later, later_has_more) = page(&pool, company_id, 1).await;
        assert_eq!(lines(&later, TABLES[6]).len(), 2);
        assert!(later_has_more);
    }

    #[sqlx::test(migrations = false)]
    async fn an_empty_series_or_counter_is_an_empty_cell_and_each_counter_has_its_column(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        sqlx::query(
            "UPDATE fiscal.profiles SET series = NULL, next_number = NULL, next_production_number = 7
             WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        let (files, _) = page(&pool, company_id, 1).await;

        assert_eq!(
            lines(&files, TABLES[0])[1],
            format!(
                "{company_id};Cerealista Boa Safra Ltda;Boa Safra;9012345678;Regime normal;Rua das Flores;100;;Centro;Curitiba;4106902;PR;80010000;Homologação;;;7;15/10/2026 10:30;;;"
            )
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_next_number_of_the_profile_skips_the_live_voidings(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        sqlx::query("UPDATE fiscal.profiles SET next_production_number = 7 WHERE company_id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at, code, message)
             VALUES (gen_random_uuid(), $1, 'homologation', 1, 2, 3, 2026,
                     'Números pulados no sistema', 'sending', now(), NULL, NULL),
                    (gen_random_uuid(), $1, 'homologation', 1, 4, 4, 2026,
                     'Números pulados no sistema', 'sending', now(), NULL, NULL),
                    (gen_random_uuid(), $1, 'production', 1, 7, 9, 2026,
                     'Números pulados no sistema', 'rejected', now(), '241', 'Recusada')",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        let (files, _) = page(&pool, company_id, 1).await;

        let profile = &lines(&files, TABLES[0])[1];
        assert!(profile.contains(";Homologação;1;5;7;"), "{profile}");
    }

    #[sqlx::test(migrations = false)]
    async fn without_a_certificate_its_owner_and_expiry_are_empty(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        sqlx::query("UPDATE fiscal.profiles SET payment_means = '15' WHERE company_id = $1")
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();

        let (files, _) = page(&pool, company_id, 1).await;

        assert_eq!(
            lines(&files, TABLES[0])[1],
            format!(
                "{company_id};Cerealista Boa Safra Ltda;Boa Safra;9012345678;Regime normal;Rua das Flores;100;;Centro;Curitiba;4106902;PR;80010000;Homologação;1;2;;15/10/2026 10:30;;;Boleto bancário"
            )
        );
    }

    #[sqlx::test(migrations = false)]
    async fn every_label_reaches_the_csv_files_as_users_read_it(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        sqlx::query(
            "UPDATE fiscal.profiles
             SET tax_regime = 'simples_excess', environment = 'production'
             WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let taxpayer = seed
            .tax_profile(company_id, "Contribuinte", Some("taxpayer"), None)
            .await;
        seed.tax_profile(company_id, "Sem IE", Some("non_taxpayer"), None)
            .await;
        let rule_id = seed.rule(company_id, taxpayer, "Venda", None).await;
        sqlx::query(
            "INSERT INTO fiscal.tax_rules
               (id, company_id, name, operation, profile_id, destination, ncm, nature, cfop,
                taxes, additional_info, created_at)
             VALUES ($1, $2, 'Fora do estado', 'sale', $3, 'out_of_state', NULL, 'Venda', '6101',
                     '{}'::jsonb, NULL, $4)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(taxpayer)
        .bind(at("2026-10-15T13:30:00Z"))
        .execute(&pool)
        .await
        .unwrap();
        crate::infra::database::testing::version_rules(&pool).await;
        let mut answers = Vec::new();
        for (index, status) in ["processing", "rejected", "denied", "authorized"]
            .into_iter()
            .enumerate()
        {
            let number = (index + 1).to_string();
            let (id, _) = seed
                .issued(Issued {
                    company_id,
                    rule_id,
                    number: &number,
                    key: Some(access_key(1_000 + index as u64).as_str().to_string()),
                    status,
                    created_at: &format!("2026-10-15T13:0{index}:00Z"),
                    additional_info: None,
                })
                .await;
            answers.push(id);
        }
        sqlx::query("UPDATE fiscal.issued_invoices SET environment = 'production'")
            .execute(&pool)
            .await
            .unwrap();
        seed.answer(
            answers[0],
            "query",
            "processing",
            "Em processamento",
            "2026-10-15T13:10:00Z",
        )
        .await;
        seed.answer(
            answers[1],
            "transmission",
            "rejected",
            "Rejeição",
            "2026-10-15T13:11:00Z",
        )
        .await;
        seed.answer(
            answers[2],
            "transmission",
            "denied",
            "Uso Denegado",
            "2026-10-15T13:12:00Z",
        )
        .await;
        seed.answer(
            answers[3],
            "cancellation",
            "canceled",
            "Cancelado",
            "2026-10-15T13:13:00Z",
        )
        .await;
        for (index, operation) in ["purchase", "freight", "input_purchase"]
            .into_iter()
            .enumerate()
        {
            let id = seed
                .received(Received {
                    company_id,
                    kind: "cte",
                    key: Some(access_key(2_000 + index as u64).as_str().to_string()),
                    issuer_name: "Transportadora",
                    created_at: &format!("2026-10-15T14:0{index}:00Z"),
                    deleted_at: None,
                })
                .await;
            sqlx::query(
                "INSERT INTO fiscal.invoice_operations (invoice_id, operation, operation_id)
                 VALUES ($1, $2, $3)",
            )
            .bind(id)
            .bind(operation)
            .bind(Uuid::now_v7())
            .execute(&pool)
            .await
            .unwrap();
        }

        let (files, _) = page(&pool, company_id, 1).await;

        let fields = |path: &str| -> Vec<String> {
            lines(&files, path)
                .iter()
                .flat_map(|line| line.split(';').map(str::to_string).collect::<Vec<_>>())
                .collect()
        };
        for (path, expected) in [
            (
                TABLES[0],
                vec!["Simples Nacional, excesso de sublimite", "Produção"],
            ),
            (
                TABLES[1],
                vec!["Empresa contribuinte do ICMS", "Não contribuinte"],
            ),
            (
                TABLES[3],
                vec!["Venda", "Dentro do estado", "Fora do estado"],
            ),
            (
                TABLES[6],
                vec![
                    "Emitida",
                    "Recebida",
                    "NF-e (modelo 55)",
                    "CT-e",
                    "Processando",
                    "Rejeitada",
                    "Denegada",
                    "Autorizada",
                    "Produção",
                    "Venda",
                    "Compra de grão",
                    "Frete",
                    "Compra de insumos",
                ],
            ),
            (
                TABLES[7],
                vec![
                    "Consulta",
                    "Envio",
                    "Cancelamento",
                    "Processando",
                    "Rejeitada",
                    "Denegada",
                    "Cancelada",
                ],
            ),
        ] {
            let found = fields(path);
            for label in expected {
                assert!(found.iter().any(|field| field == label), "{path}: {label}");
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_text_of_sefaz_and_of_the_user_is_guarded_against_formulas(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.profile(company_id).await;
        sqlx::query("UPDATE fiscal.profiles SET legal_name = '=1+1', trade_name = '@alvo'")
            .execute(&pool)
            .await
            .unwrap();
        let rule_id = rule_for(&seed, company_id).await;
        let (id, _) = seed
            .issued(Issued {
                company_id,
                rule_id,
                number: "1",
                key: Some(access_key(3_000).as_str().to_string()),
                status: "canceled",
                created_at: "2026-10-15T13:30:00Z",
                additional_info: Some("+55 pedido"),
            })
            .await;
        sqlx::query("UPDATE fiscal.invoices SET issuer_name = '-cmd'")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO fiscal.invoice_cancellations (invoice_id, reason, protocol, canceled_at)
             VALUES ($1, '=Motivo do cancelamento', '141260000000002', $2)",
        )
        .bind(id)
        .bind(at("2026-10-15T15:00:00Z"))
        .execute(&pool)
        .await
        .unwrap();
        seed.answer(
            id,
            "transmission",
            "authorized",
            "@mensagem da SEFAZ",
            "2026-10-15T13:31:05Z",
        )
        .await;

        let (files, _) = page(&pool, company_id, 1).await;

        let profile = lines(&files, TABLES[0])[1].clone();
        assert!(profile.contains(";'=1+1;'@alvo;"), "{profile}");
        let note = lines(&files, TABLES[6])[1].clone();
        assert!(note.contains(";'-cmd;"), "{note}");
        assert!(note.contains(";'+55 pedido;"), "{note}");
        assert!(note.contains(";'=Motivo do cancelamento;"), "{note}");
        assert!(lines(&files, TABLES[7])[1].contains(";'@mensagem da SEFAZ;"));
    }

    #[sqlx::test(migrations = false)]
    async fn the_files_go_byte_for_byte_whatever_their_bytes(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let rule_id = rule_for(&seed, company_id).await;
        let xml = [b"\xef\xbb\xbf".to_vec(), every_byte(300_000)].concat();
        let pdf: Vec<u8> = every_byte(70_000).into_iter().rev().collect();
        let cancellation = b"\r\n\0<procEventoNFe/>\r\n".to_vec();
        let key = access_key(4_000).as_str().to_string();
        let (issued, _) = seed
            .issued(Issued {
                company_id,
                rule_id,
                number: "1",
                key: Some(key.clone()),
                status: "canceled",
                created_at: "2026-10-15T13:30:00Z",
                additional_info: None,
            })
            .await;
        seed.file(issued, "authorized_xml", &xml).await;
        seed.file(issued, "danfe", &pdf).await;
        seed.file(issued, "cancellation_xml", &cancellation).await;
        let received = seed
            .received(Received {
                company_id,
                kind: "nfe",
                key: Some(access_key(4_001).as_str().to_string()),
                issuer_name: "João",
                created_at: "2026-10-15T14:00:00Z",
                deleted_at: None,
            })
            .await;
        seed.file(received, "received_xml", &pdf).await;
        seed.file(received, "received_pdf", &xml).await;

        let exported = every_page(&pool, company_id).await;

        let bytes = |path: String| -> Vec<u8> {
            exported
                .iter()
                .find(|entry| entry.path() == path)
                .unwrap_or_else(|| panic!("{path} is missing"))
                .bytes()
                .to_vec()
        };
        let issued_path = format!("fiscal/notas/emitidas/{key}");
        assert_eq!(bytes(format!("{issued_path}.xml")), xml);
        assert_eq!(bytes(format!("{issued_path}.pdf")), pdf);
        assert_eq!(
            bytes(format!("{issued_path}-cancelamento.xml")),
            cancellation
        );
        let received_path = format!("fiscal/notas/recebidas/{}", access_key(4_001).as_str());
        assert_eq!(bytes(format!("{received_path}.xml")), pdf);
        assert_eq!(bytes(format!("{received_path}.pdf")), xml);
    }

    #[sqlx::test(migrations = false)]
    async fn another_companys_notes_never_count_toward_the_page_edges(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let (mine, other) = (Uuid::now_v7(), Uuid::now_v7());
        let mut mine_paths = Vec::new();
        for index in 0..5 {
            let id = seed
                .plain_received(
                    mine,
                    &format!("2026-10-15T13:{:02}:00Z", index * 2),
                    &[b'x'; 300],
                )
                .await;
            mine_paths.push(format!("fiscal/notas/recebidas/{id}.pdf"));
            seed.plain_received(
                other,
                &format!("2026-10-15T13:{:02}:00Z", index * 2 + 1),
                &[b'y'; 900],
            )
            .await;
        }

        let pages = small_pages(
            &pool,
            mine,
            NotePages {
                notes: 3,
                bytes: 1_000,
            },
        )
        .await;

        assert_eq!(pages, [mine_paths[..3].to_vec(), mine_paths[3..].to_vec()]);
    }

    #[sqlx::test(migrations = false)]
    async fn notes_saved_at_the_same_instant_keep_one_order_and_each_appears_once(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let mut ids = Vec::new();
        for _ in 0..5 {
            ids.push(
                seed.plain_received(company_id, "2026-10-15T13:00:00Z", b"x")
                    .await,
            );
        }
        ids.sort();
        let expected: Vec<String> = ids
            .iter()
            .map(|id| format!("fiscal/notas/recebidas/{id}.pdf"))
            .collect();
        let limits = NotePages {
            notes: 2,
            bytes: 1_000,
        };

        let first = small_pages(&pool, company_id, limits).await;
        let second = small_pages(&pool, company_id, limits).await;

        assert_eq!(first, second);
        assert_eq!(first.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        assert_eq!(first.concat(), expected);
    }

    #[sqlx::test(migrations = false)]
    async fn an_issued_note_weighs_the_least_whatever_its_files(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let rule_id = rule_for(&seed, company_id).await;
        for index in 0..4 {
            let number = (index + 1).to_string();
            let (id, _) = seed
                .issued(Issued {
                    company_id,
                    rule_id,
                    number: &number,
                    key: Some(access_key(5_000 + index).as_str().to_string()),
                    status: "authorized",
                    created_at: &format!("2026-10-15T13:0{index}:00Z"),
                    additional_info: None,
                })
                .await;
            seed.file(id, "authorized_xml", &[b'x'; 5_000]).await;
            seed.file(id, "danfe", &[b'p'; 5_000]).await;
        }

        let pages = small_pages(
            &pool,
            company_id,
            NotePages {
                notes: 3,
                bytes: 1_000,
            },
        )
        .await;

        assert_eq!(pages.iter().map(Vec::len).collect::<Vec<_>>(), [6, 2]);
    }

    #[sqlx::test(migrations = false)]
    async fn the_letters_go_in_their_table_and_the_registered_xml_counts_in_the_page(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let rule_id = rule_for(&seed, company_id).await;
        let mut ids = Vec::new();
        for index in 0..2 {
            let number = (index + 1).to_string();
            let (id, _) = seed
                .issued(Issued {
                    company_id,
                    rule_id,
                    number: &number,
                    key: Some(access_key(6_000 + index).as_str().to_string()),
                    status: "authorized",
                    created_at: &format!("2026-10-15T13:0{index}:00Z"),
                    additional_info: None,
                })
                .await;
            ids.push(id);
        }
        sqlx::query(
            "INSERT INTO fiscal.invoice_corrections
               (id, invoice_id, company_id, sequence, text, status, sent_at, code, message, protocol,
                registered_at, event_xml)
             VALUES (gen_random_uuid(), $1, $2, 2, 'Primeira carta enviada', 'rejected', $3, '501', 'Prazo', NULL,
                     NULL, NULL),
                    (gen_random_uuid(), $1, $2, 2, '=Segunda carta enviada', 'registered', $3, '135', 'Registrado',
                     '141260000000088', $3, $4),
                    (gen_random_uuid(), $1, $2, 3, 'Terceira carta enviada', 'sending', $3, NULL, NULL, NULL, NULL,
                     NULL)",
        )
        .bind(ids[0])
        .bind(company_id)
        .bind(at("2026-10-15T13:30:00Z"))
        .bind(vec![b'x'; 800])
        .execute(&pool)
        .await
        .unwrap();
        let key = access_key(6_000);
        let key = key.as_str();
        let id = ids[0];

        let (tables, _) = page(&pool, company_id, 1).await;
        let rows = lines(&tables, "fiscal/cartas_de_correcao.csv");
        assert_eq!(rows.len(), 4);
        let with = |text: &str| rows[1..3].iter().any(|row| row.contains(text));
        assert!(
            rows[1..]
                .iter()
                .all(|row| row.starts_with(&format!("{id};")))
        );
        assert!(with(";2;Recusada;Primeira carta enviada;"));
        assert!(with(";2;Registrada;'=Segunda carta enviada;"));
        assert!(rows[3].contains(";3;Enviando;Terceira carta enviada;"));

        super::chosen_notes().remove(&company_id);
        let limits = NotePages {
            notes: 10,
            bytes: 1_000,
        };
        let pages = small_pages(&pool, company_id, limits).await;
        assert_eq!(pages[0], [format!("fiscal/notas/emitidas/{key}-cce-2.xml")]);
        assert_eq!(pages.len(), 1);
        sqlx::query(
            "UPDATE fiscal.invoice_corrections SET event_xml = $1 WHERE status = 'registered'",
        )
        .bind(vec![b'x'; 900])
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(small_pages(&pool, company_id, limits).await.len(), 2);

        let (foreign, _) = page(&pool, Uuid::now_v7(), 1).await;
        assert_eq!(lines(&foreign, "fiscal/cartas_de_correcao.csv").len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn the_voidings_go_in_their_table_and_the_registered_ones_with_their_xml(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO fiscal.number_voidings
               (id, company_id, environment, series, first_number, last_number, year, reason,
                status, sent_at, code, message, protocol, registered_at, xml)
             SELECT gen_random_uuid(), $1, environment, 1, 3, 4, 2026,
                    'Números pulados no sistema', 'registered', $2, '102', 'Homologado', '141',
                    $2, 'xml'::bytea
             FROM unnest(ARRAY['homologation', 'production']) environment
             UNION ALL
             SELECT gen_random_uuid(), $1, 'production', 1, 7, 7, 2026,
                    '=Números pulados no sistema', 'rejected', $2, '241', 'Recusado', NULL, NULL,
                    NULL",
        )
        .bind(company_id)
        .bind(at("2026-10-15T13:30:00Z"))
        .execute(&pool)
        .await
        .unwrap();

        let (entries, _) = page(&pool, company_id, 1).await;
        let rows = lines(&entries, "fiscal/inutilizacoes.csv");

        assert_eq!(rows.len(), 4);
        let with = |text: &str| rows.iter().any(|row| row.starts_with(text));
        assert!(with(
            "1;3;4;Homologação;Registrada;Números pulados no sistema;141;"
        ));
        assert!(with(
            "1;3;4;Produção;Registrada;Números pulados no sistema;141;"
        ));
        assert!(with(
            "1;7;7;Produção;Recusada;'=Números pulados no sistema;;Recusado;"
        ));
        let mut files = paths(&entries).split_off(TABLES.len());
        files.sort();
        assert_eq!(
            files,
            [
                "fiscal/notas/inutilizacoes/1-3-4-homologacao.xml",
                "fiscal/notas/inutilizacoes/1-3-4.xml"
            ]
        );
        let (foreign, _) = page(&pool, Uuid::now_v7(), 1).await;
        assert_eq!(foreign.len(), TABLES.len());
    }

    #[sqlx::test(migrations = false)]
    async fn the_real_budget_is_twenty_megabytes_plus_at_most_one_note(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        for index in 0..5 {
            let id = seed
                .received(Received {
                    company_id,
                    kind: "other",
                    key: None,
                    issuer_name: "Produtor",
                    created_at: &format!("2026-10-15T13:0{index}:00Z"),
                    deleted_at: None,
                })
                .await;
            seed.file(id, "received_xml", &vec![b'x'; 1_000_000]).await;
            seed.file(id, "received_pdf", &vec![b'y'; 5_000_000]).await;
        }

        let (first, more_after_first) = page(&pool, company_id, 2).await;
        let (second, more_after_second) = page(&pool, company_id, 3).await;

        let bytes = |entries: &[ExportEntry]| -> usize {
            entries.iter().map(|entry| entry.bytes().len()).sum()
        };
        assert_eq!(first.len(), 8);
        assert_eq!(bytes(&first), 24_000_000);
        assert!(bytes(&first) <= 20_000_000 + 6_000_000);
        assert!(more_after_first);
        assert_eq!(second.len(), 2);
        assert!(!more_after_second);
    }

    #[sqlx::test(migrations = false)]
    async fn a_page_far_past_the_end_is_empty(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        seed.plain_received(company_id, "2026-10-15T13:00:00Z", b"x")
            .await;

        let (files, has_more) = page(&pool, company_id, u32::MAX).await;

        assert!(files.is_empty());
        assert!(!has_more);
    }

    #[sqlx::test(migrations = false)]
    async fn a_danfe_that_cannot_be_rendered_is_logged_by_id_only_and_the_export_goes_on(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company_id = Uuid::now_v7();
        let rule_id = rule_for(&seed, company_id).await;
        let personal =
            "<dest><CPF>52998224725</CPF><xNome>Maria Aparecida dos Santos</xNome></dest>";
        let broken = [
            format!("<nfeProc><NFe><infNFe>{personal}"),
            format!("<nfeProc><NFe><infNFe>{personal}</infNFe></NFe></nfeProc>"),
            format!(
                "<!DOCTYPE a [<!ENTITY n \"Maria Aparecida\">]><nfeProc>{personal}&n;</nfeProc>"
            ),
            format!("<nfeProc>{personal}</nfeProc><nfeProc>{personal}"),
        ];
        let mut notes = Vec::new();
        for (index, xml) in broken.iter().enumerate() {
            let number = (index + 1).to_string();
            let key = access_key(6_000 + index as u64).as_str().to_string();
            let (id, _) = seed
                .issued(Issued {
                    company_id,
                    rule_id,
                    number: &number,
                    key: Some(key.clone()),
                    status: "authorized",
                    created_at: &format!("2026-10-15T13:0{index}:00Z"),
                    additional_info: None,
                })
                .await;
            seed.file(id, "authorized_xml", xml.as_bytes()).await;
            notes.push((id, key));
        }
        let good_key = access_key(6_100).as_str().to_string();
        let (good, _) = seed
            .issued(Issued {
                company_id,
                rule_id,
                number: "9",
                key: Some(good_key.clone()),
                status: "authorized",
                created_at: "2026-10-15T14:00:00Z",
                additional_info: None,
            })
            .await;
        seed.file(
            good,
            "authorized_xml",
            crate::infra::gateways::danfe::data::tests::authorized_xml().as_bytes(),
        )
        .await;
        let logs = Logs::default();
        let guard = tracing::subscriber::set_default(logs.clone());

        let (files, has_more) = page(&pool, company_id, 2).await;

        drop(guard);
        assert!(!has_more);
        for (_, key) in &notes {
            let pdf = format!("fiscal/notas/emitidas/{key}.pdf");
            assert!(files.iter().all(|entry| entry.path() != pdf), "{pdf}");
            let xml = format!("fiscal/notas/emitidas/{key}.xml");
            assert!(files.iter().any(|entry| entry.path() == xml), "{xml}");
        }
        let good_pdf = format!("fiscal/notas/emitidas/{good_key}.pdf");
        assert!(files.iter().any(|entry| entry.path() == good_pdf));
        let logged = logs.0.lock().unwrap().join("\n");
        let warnings: Vec<&str> = logged
            .lines()
            .filter(|line| line.starts_with("WARN ") && line.contains("DANFE"))
            .collect();
        assert_eq!(warnings.len(), notes.len(), "{logged}");
        for (id, _) in &notes {
            let own = warnings
                .iter()
                .filter(|line| line.contains(&id.to_string()));
            assert_eq!(own.count(), 1, "{id} is not logged once");
        }
        for personal_data in ["Maria", "Aparecida", "52998224725", "Santos"] {
            assert!(
                !logged.contains(personal_data),
                "{personal_data} in the log: {logged}"
            );
        }
    }
    #[sqlx::test(migrations = false)]
    async fn the_rules_file_takes_the_version_in_force_and_the_versions_file_lists_all(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = company(&seed, 100).await;
        for (valid_from, cfop, removed) in [
            ("2020-01-01", "5102", false),
            ("2021-01-01", "5949", true),
            ("2099-01-01", "5103", false),
        ] {
            sqlx::query(
                "INSERT INTO fiscal.tax_rule_versions
                   (id, company_id, rule_id, valid_from, nature, cfop, taxes, created_at,
                    deleted_at)
                 VALUES ($1, $2, $3, $4::date, 'Natureza nova', $5, '{}'::jsonb, now(),
                         CASE WHEN $6 THEN now() END)",
            )
            .bind(Uuid::now_v7())
            .bind(company.id)
            .bind(company.rule_id)
            .bind(valid_from)
            .bind(cfop)
            .bind(removed)
            .execute(&pool)
            .await
            .unwrap();
        }

        let (files, _) = page(&pool, company.id, 1).await;

        let rules = lines(&files, TABLES[3]);
        assert_eq!(rules.len(), 2);
        assert!(rules[1].contains(";Natureza nova;5102;"), "{}", rules[1]);
        let versions = lines(&files, TABLES[4]);
        assert_eq!(versions.len(), 5);
        let own = |from: &str, cfop: &str| {
            versions.iter().any(|line| {
                line.contains(&format!(";{from};")) && line.contains(&format!(";{cfop};"))
            })
        };
        assert!(
            versions[1..]
                .iter()
                .any(|line| line.starts_with(&format!("{rule};{rule};;", rule = company.rule_id)))
        );
        assert!(own("01/01/2020", "5102"));
        assert!(own("01/01/2099", "5103"));
        assert!(own("01/01/2021", "5949"));
        assert!(
            versions
                .iter()
                .any(|line| line.contains(";5949;") && !line.ends_with(';'))
        );
    }
}
