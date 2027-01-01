mod commission_reversals;
mod company_withdrawals;
mod contract_advances;
mod contract_attachments;
mod credit_cards;
mod documents;
mod input_receipts;
mod intercompany_settlements;
mod labels;
mod paid_by_other;
mod partner_attachments;
mod partner_credits;
mod repeating_salary_lines;
mod salary_advances;
mod sale_allocations;
mod service;
mod service_attachments;
mod shareholder;
mod sharing;
mod statements;
mod waiver;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::value_objects::{CompanyKind, MovementKind};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::postgres::{PgArguments, PgRow};
use sqlx::query::QueryAs;
use sqlx::types::Json;
use sqlx::{FromRow, PgConnection, PgPool, Postgres};
use uuid::Uuid;

pub use sharing::export_sharing;
pub use statements::export_statements_page;

use super::corrupt;
use super::salary_lines::SalaryLineRow;
use crate::application::usecases::hundredths;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::told_reversal;
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::{format_month, format_time};
use crate::enterprise::value_objects::card_kind::CardKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOriginKind;
use crate::enterprise::value_objects::commission_rate::CommissionRateKind;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::competence::CompetenceSource;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment;
use crate::enterprise::value_objects::employee_payment_kind::EmployeePaymentKind;
use crate::enterprise::value_objects::employee_payment_status::EmployeePaymentStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
use crate::enterprise::value_objects::freight_method::FreightMethod;
use crate::enterprise::value_objects::freight_terms::FreightTerms;
use crate::enterprise::value_objects::input_purchase_status::InputPurchaseStatus;
use crate::enterprise::value_objects::owner_group::OwnerGroup;
use crate::enterprise::value_objects::paid_days::days_of;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::quality_limit::{QualityLimitKind, QualityUnit};
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

const ACCOUNTS: &str = "financeiro/contas.csv";
const CARDS: &str = "financeiro/cartoes.csv";
const TRANSACTIONS: &str = "financeiro/lancamentos.csv";
const CATEGORIES: &str = "financeiro/categorias.csv";
const TITLES: &str = "financeiro/titulos.csv";
const INSTALLMENTS: &str = "financeiro/parcelas.csv";
const SETTLEMENTS: &str = "financeiro/baixas.csv";
/// The "Tipo" of a reversed payment whose money the customer keeps as a credit.
const KEPT_AS_CREDIT: &str = "Pagamento que ficou como crédito do cliente";
const CONTRACTS: &str = "financeiro/contratos.csv";
const FIXATIONS: &str = "financeiro/fixacoes.csv";
const LINKS: &str = "financeiro/ligacoes_entre_contratos.csv";
const PURCHASES: &str = "financeiro/compras.csv";
const PURCHASE_ITEMS: &str = "financeiro/itens_das_compras.csv";
const SALES: &str = "financeiro/vendas.csv";
const SALE_ITEMS: &str = "financeiro/itens_das_vendas.csv";
const WITHDRAWALS: &str = "financeiro/retiradas.csv";
const INPUT_PURCHASES: &str = "financeiro/compras_de_insumos.csv";
const EMPLOYEE_PAYMENTS: &str = "financeiro/pagamentos_a_funcionarios.csv";
const INPUT_PURCHASE_ITEMS: &str = "financeiro/itens_das_compras_de_insumos.csv";
const BOARD_PRICES: &str = "financeiro/lousas.csv";
const FREIGHTS: &str = "financeiro/fretes.csv";
const SETTINGS: &str = "financeiro/configuracoes.csv";
const SHAREHOLDERS: &str = "financeiro/socios.csv";
const WITHHOLDING_TAXES: &str = "financeiro/impostos_retidos.csv";
const PRODUCER_WITHHOLDINGS: &str = "financeiro/retencoes_dos_produtores.csv";
const PURCHASE_WITHHOLDINGS: &str = "financeiro/retencoes_das_compras.csv";
const PURCHASE_WITHHOLDING_PARTS: &str = "financeiro/partes_das_retencoes.csv";
const MONTHLY_WITHHOLDINGS: &str = "financeiro/retencoes_mensais.csv";
const BROKERAGES: &str = "financeiro/corretagens.csv";
const COMMISSIONS: &str = "financeiro/comissoes.csv";
const QUALITY_STANDARDS: &str = "financeiro/padroes_de_classificacao.csv";
const CONTRACT_QUALITY_ITEMS: &str = "financeiro/classificacao_dos_contratos.csv";
const HARVEST_CLOSINGS: &str = "financeiro/fechamentos_de_safra.csv";
const HARVEST_CLOSING_OWNERS: &str = "financeiro/saldos_dos_fechamentos.csv";
const HARVEST_CLOSING_TICKETS: &str = "financeiro/tickets_das_sobras.csv";
const BARTER_PURCHASES: &str = "financeiro/trocas.csv";
const OFFSETS: &str = "financeiro/compensacoes.csv";
const CONTRACT_BUYERS: &str = "financeiro/compradores_dos_contratos.csv";
const PARTNER_CONTRACTS: &str = "financeiro/contratos_de_socios.csv";

const PAGE_ROWS: i64 = 1_000;
const ONLY_PAGE: u32 = 1;
const FIRST_LINE: (Uuid, i16) = (Uuid::nil(), 0);

/// The tables and the files kept, from one reading: a removal during the build leaves no other file
/// out and moves no path the CSVs name.
async fn export_files(
    pool: &PgPool,
    company_id: Uuid,
    farm: bool,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let files = vec![
        accounts(&mut tx, company_id).await?,
        cards(&mut tx, company_id).await?,
        transactions(&mut tx, company_id).await?,
        categories(&mut tx, company_id).await?,
        titles(&mut tx, company_id).await?,
        installments(&mut tx, company_id).await?,
        settlements(&mut tx, company_id).await?,
        contracts(&mut tx, company_id).await?,
        fixations(&mut tx, company_id).await?,
        links(&mut tx, company_id).await?,
        purchases(&mut tx, company_id).await?,
        purchase_items(&mut tx, company_id).await?,
        sales(&mut tx, company_id).await?,
        sale_items(&mut tx, company_id).await?,
        sale_allocations::allocations(&mut tx, company_id).await?,
        sale_allocations::legacy_links(&mut tx, company_id).await?,
        withdrawals(&mut tx, company_id, farm).await?,
        company_withdrawals::withdrawals(&mut tx, company_id).await?,
        input_purchases(&mut tx, company_id).await?,
        input_purchase_items(&mut tx, company_id).await?,
        input_receipts::receipts(&mut tx, company_id).await?,
        input_receipts::items(&mut tx, company_id).await?,
        input_receipts::closings(&mut tx, company_id).await?,
        board_prices(&mut tx, company_id).await?,
        freights(&mut tx, company_id).await?,
        settings(&mut tx, company_id).await?,
        withholding_taxes(&mut tx, company_id).await?,
        producer_withholdings(&mut tx, company_id).await?,
        purchase_withholdings(&mut tx, company_id).await?,
        purchase_withholding_parts(&mut tx, company_id).await?,
        monthly_withholdings(&mut tx, company_id).await?,
        brokerages(&mut tx, company_id).await?,
        commissions(&mut tx, company_id).await?,
        commission_reversals::reversals(&mut tx, company_id).await?,
        commission_reversals::broker_debits(&mut tx, company_id).await?,
        commission_reversals::broker_debit_events(&mut tx, company_id).await?,
        commission_reversals::payments(&mut tx, company_id).await?,
        quality_items(&mut tx, company_id, QualityTable::Standards).await?,
        quality_items(&mut tx, company_id, QualityTable::Contracts).await?,
        employee_payments(&mut tx, company_id).await?,
        repeating_salary_lines::lines(&mut tx, company_id).await?,
        salary_advances::parts(&mut tx, company_id).await?,
        shareholders(&mut tx, company_id).await?,
        harvest_closings(&mut tx, company_id).await?,
        harvest_closing_owners(&mut tx, company_id).await?,
        harvest_closing_tickets(&mut tx, company_id).await?,
        barter_purchases(&mut tx, company_id).await?,
        offsets(&mut tx, company_id).await?,
        contract_buyers(&mut tx, company_id).await?,
        partner_contracts(&mut tx, company_id).await?,
        service::contracts(&mut tx, company_id).await?,
        service::lines(&mut tx, company_id).await?,
        service::links(&mut tx, company_id).await?,
        service::statements(&mut tx, company_id).await?,
        service::items(&mut tx, company_id).await?,
        waiver::allocations(&mut tx, company_id).await?,
        waiver::charges(&mut tx, company_id).await?,
        waiver::reductions(&mut tx, company_id).await?,
        shareholder::reference_prices(&mut tx, company_id).await?,
        shareholder::bill_marks(&mut tx, company_id).await?,
        credit_cards::terms(&mut tx, company_id).await?,
        credit_cards::bills(&mut tx, company_id).await?,
        credit_cards::entries(&mut tx, company_id).await?,
        credit_cards::payments(&mut tx, company_id).await?,
        credit_cards::carries(&mut tx, company_id).await?,
        credit_cards::refunds(&mut tx, company_id).await?,
        credit_cards::intercompany_refunds(&mut tx, company_id).await?,
        intercompany_settlements::settlements(&mut tx, company_id).await?,
        paid_by_other::labels(&mut tx, company_id).await?,
        paid_by_other::uses(&mut tx, company_id).await?,
        paid_by_other::reimbursements(&mut tx, company_id).await?,
        partner_credits::moves(&mut tx, company_id).await?,
        contract_advances::advances(&mut tx, company_id).await?,
        contract_advances::moves(&mut tx, company_id).await?,
    ];
    let attachments = contract_attachments::attachments(&mut tx, company_id).await?;
    let partner_attachments = partner_attachments::attachments(&mut tx, company_id).await?;
    let service_attachments = service_attachments::attachments(&mut tx, company_id).await?;
    let mut files = files;
    files.push(contract_attachments::csv(&attachments)?);
    files.push(partner_attachments::csv(&partner_attachments)?);
    files.push(service_attachments::csv(&service_attachments)?);
    let documents = documents::documents(&mut tx, company_id).await?;
    files.extend(documents::csvs(&documents)?);
    files.extend(statements::csvs(&mut tx, company_id).await?);
    tx.commit().await?;
    let mut stored = contract_attachments::files(&attachments);
    stored.extend(partner_attachments::files(&partner_attachments));
    stored.extend(service_attachments::files(&service_attachments));
    stored.extend(documents::files(&documents));
    stored.sort();
    for (path, key) in stored {
        files.push(ExportEntry::stored(path, key).map_err(corrupt)?);
    }
    Ok(files)
}

/// The rows of the company that one change record may stand for by the thousand: the lines of its
/// statements, the owners and the tickets its harvest closings keep, and the installments of its
/// bills.
pub async fn count_export_rows(pool: &PgPool, company_id: Uuid) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM finance.bank_statement_lines WHERE company_id = $1)
              + (SELECT count(*)
                 FROM finance.harvest_closings c
                 JOIN finance.harvest_closing_owners o ON o.closing_id = c.id
                 WHERE c.company_id = $1)
              + (SELECT count(*)
                 FROM finance.harvest_closings c
                 JOIN finance.harvest_closing_tickets t ON t.closing_id = c.id
                 WHERE c.company_id = $1)
              + (SELECT count(*)
                 FROM finance.harvest_closings c
                 JOIN finance.harvest_closing_refused_tickets t ON t.closing_id = c.id
                 WHERE c.company_id = $1)
              + (SELECT count(*)
                 FROM finance.titles t
                 JOIN finance.installments i ON i.title_id = t.id
                 WHERE t.company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?)
}

pub async fn export_company_page(
    pool: &PgPool,
    company_id: Uuid,
    kind: Option<CompanyKind>,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match page {
        ONLY_PAGE => {
            let farm = kind == Some(CompanyKind::Farm);
            Ok((export_files(pool, company_id, farm).await?, false))
        }
        0 => Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        })),
        _ => Ok((Vec::new(), false)),
    }
}

trait Cursor: Copy {
    fn bind<'q, R>(
        self,
        query: QueryAs<'q, Postgres, R, PgArguments>,
    ) -> QueryAs<'q, Postgres, R, PgArguments>;
}

impl Cursor for Uuid {
    fn bind<'q, R>(
        self,
        query: QueryAs<'q, Postgres, R, PgArguments>,
    ) -> QueryAs<'q, Postgres, R, PgArguments> {
        query.bind(self)
    }
}

impl Cursor for (Uuid, Uuid) {
    fn bind<'q, R>(
        self,
        query: QueryAs<'q, Postgres, R, PgArguments>,
    ) -> QueryAs<'q, Postgres, R, PgArguments> {
        query.bind(self.0).bind(self.1)
    }
}

impl Cursor for (Uuid, Uuid, i16) {
    fn bind<'q, R>(
        self,
        query: QueryAs<'q, Postgres, R, PgArguments>,
    ) -> QueryAs<'q, Postgres, R, PgArguments> {
        query.bind(self.0).bind(self.1).bind(self.2)
    }
}

impl Cursor for (Uuid, i16) {
    fn bind<'q, R>(
        self,
        query: QueryAs<'q, Postgres, R, PgArguments>,
    ) -> QueryAs<'q, Postgres, R, PgArguments> {
        query.bind(self.0).bind(self.1)
    }
}

async fn each_row<R, C>(
    conn: &mut PgConnection,
    sql: &'static str,
    company_id: Uuid,
    start: C,
    cursor: impl Fn(&R) -> C,
    mut write: impl FnMut(R) -> Result<(), RepositoryError>,
) -> Result<(), RepositoryError>
where
    R: for<'r> FromRow<'r, PgRow> + Send + Unpin,
    C: Cursor,
{
    let mut after = start;
    loop {
        let rows: Vec<R> = after
            .bind(sqlx::query_as(sql).bind(company_id))
            .bind(PAGE_ROWS)
            .fetch_all(&mut *conn)
            .await?;
        let last_page = rows.len() < PAGE_ROWS as usize;
        if let Some(row) = rows.last() {
            after = cursor(row);
        }
        for row in rows {
            write(row)?;
        }
        if last_page {
            return Ok(());
        }
    }
}

fn kilograms(grams: i64) -> CsvField<'static> {
    CsvField::quantity(grams, 3)
}

fn removal(deleted_at: Option<DateTime<Utc>>) -> CsvField<'static> {
    deleted_at.map(CsvField::date_time).unwrap_or_default()
}

#[derive(FromRow)]
struct AccountRow {
    id: Uuid,
    name: String,
    kind: String,
    bank_code: Option<String>,
    branch: Option<String>,
    number: Option<String>,
    opening_balance: i64,
    opening_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    restored_at: Option<DateTime<Utc>>,
}

async fn accounts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Tipo",
        "Código do banco",
        "Agência",
        "Número da conta",
        "Saldo inicial",
        "Data do saldo inicial",
        "Criada em",
        "Removida em",
        "Restaurada em",
    ]);
    each_row(
        conn,
        "SELECT a.id, a.name, a.kind, b.bank_code, b.branch, b.number, a.opening_balance,
                a.opening_on, a.created_at, a.deleted_at, a.restored_at
         FROM finance.accounts a
         LEFT JOIN finance.bank_accounts b ON b.account_id = a.id
         WHERE a.company_id = $1 AND a.id > $2
         ORDER BY a.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &AccountRow| row.id,
        |row: AccountRow| {
            let kind: AccountKind = row.kind.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.name),
                CsvField::text(labels::account_kind(kind)),
                row.bank_code.map(CsvField::text).unwrap_or_default(),
                row.branch.map(CsvField::text).unwrap_or_default(),
                row.number.map(CsvField::text).unwrap_or_default(),
                CsvField::money(row.opening_balance),
                CsvField::date(row.opening_on),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                row.restored_at.map(CsvField::date_time).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(ACCOUNTS).map_err(corrupt)
}

#[derive(FromRow)]
struct CardRow {
    id: Uuid,
    kind: String,
    name: String,
    brand: String,
    last_digits: String,
    bank_account_id: Uuid,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    account_id: Option<Uuid>,
    controlled_from: Option<NaiveDate>,
    limit_amount: Option<i64>,
}

async fn cards(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Tipo",
        "Bandeira",
        "Últimos dígitos",
        "Id da conta do banco",
        "Criado em",
        "Removido em",
        "Id da conta do cartão",
        "Controlado desde",
        "Limite",
    ]);
    each_row(
        conn,
        "SELECT c.id, c.kind, COALESCE(c.name, a.name) AS name, c.brand, c.last_digits,
                c.bank_account_id, c.created_at, c.deleted_at, k.account_id, k.controlled_from,
                k.limit_amount
         FROM finance.cards c
         LEFT JOIN finance.credit_cards k ON k.card_id = c.id
         LEFT JOIN finance.accounts a ON a.id = k.account_id
         WHERE c.company_id = $1 AND c.id > $2
         ORDER BY c.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &CardRow| row.id,
        |row: CardRow| {
            let kind: CardKind = row.kind.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.name),
                CsvField::text(labels::card_kind(kind)),
                CsvField::text(row.brand),
                CsvField::text(row.last_digits),
                CsvField::uuid(row.bank_account_id),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                row.account_id.map(CsvField::uuid).unwrap_or_default(),
                row.controlled_from.map(CsvField::date).unwrap_or_default(),
                row.limit_amount.map(CsvField::money).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CARDS).map_err(corrupt)
}

#[derive(FromRow)]
struct TransactionRow {
    id: Uuid,
    account_id: Uuid,
    direction: String,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    origin: String,
    origin_id: Option<Uuid>,
    category_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    paid_for: Option<String>,
    reversal_reason: Option<String>,
}

/// The payment made for another company is labelled as in the statement (ADR 0025, AC-20), with the
/// name it had at the payment.
async fn transactions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da conta",
        "Sentido",
        "Valor",
        "Data",
        "Descrição",
        "Origem",
        "Id da origem",
        "Id da categoria",
        "Id do plantio",
        "Criado em",
        "Removido em",
        "Pagamento para outra companhia",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT t.id, t.account_id, t.direction, t.amount, t.occurred_on, t.description, t.origin,
                t.origin_id, t.category_id, t.planting_id, t.created_at, t.deleted_at,
                p.expense_company_name AS paid_for, t.reversal_reason
         FROM finance.transactions t
         LEFT JOIN finance.intercompany_payments p
           ON t.origin = 'intercompany' AND t.direction = 'out' AND p.id = t.origin_id
          AND p.account_company_id = t.company_id
         WHERE t.company_id = $1 AND t.id > $2
         ORDER BY t.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &TransactionRow| row.id,
        |row: TransactionRow| {
            let direction: CashDirection = row.direction.parse().map_err(corrupt)?;
            let origin = TransactionOrigin::new(&row.origin, row.origin_id, row.category_id)
                .map_err(corrupt)?;
            let paid_for = row
                .paid_for
                .map(|company| format!("Pagamento da {company}: {}", row.description));
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.account_id),
                CsvField::text(labels::direction(direction)),
                CsvField::money(row.amount),
                CsvField::date(row.occurred_on),
                CsvField::text(row.description),
                CsvField::text(labels::transaction_origin(origin, direction)),
                origin.origin_id().map(CsvField::uuid).unwrap_or_default(),
                origin.category_id().map(CsvField::uuid).unwrap_or_default(),
                row.planting_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                paid_for.map(CsvField::text).unwrap_or_default(),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(TRANSACTIONS).map_err(corrupt)
}

#[derive(FromRow)]
struct CategoryRow {
    id: Uuid,
    name: String,
    kind: String,
    system_key: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn categories(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Tipo",
        "Categoria do sistema",
        "Criada em",
        "Removida em",
    ]);
    each_row(
        conn,
        "SELECT id, name, kind, system_key, created_at, deleted_at
         FROM finance.categories
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &CategoryRow| row.id,
        |row: CategoryRow| {
            let kind: CategoryKind = row.kind.parse().map_err(corrupt)?;
            let system = row
                .system_key
                .as_deref()
                .map(str::parse::<SystemCategory>)
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.name),
                CsvField::text(labels::category_kind(kind)),
                system
                    .map(|key| CsvField::text(key.name()))
                    .unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CATEGORIES).map_err(corrupt)
}

#[derive(FromRow)]
struct TitleRow {
    id: Uuid,
    kind: String,
    partner_id: Option<Uuid>,
    description: String,
    category_id: Uuid,
    origin: String,
    origin_id: Option<Uuid>,
    planting_id: Option<Uuid>,
    purchase_request_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    other_company: Option<String>,
    machine_id: Option<Uuid>,
}

async fn titles(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Tipo",
        "Id do parceiro",
        "Descrição",
        "Id da categoria",
        "Origem",
        "Id da origem",
        "Id do plantio",
        "Id do pedido de compra",
        "Criado em",
        "Removido em",
        "Companhia",
        "Id da máquina",
    ]);
    each_row(
        conn,
        "SELECT t.id, t.kind, t.partner_id, t.description, t.category_id, t.origin, t.origin_id,
                t.planting_id, t.purchase_request_id, t.created_at, t.deleted_at,
                CASE WHEN p.expense_company_id = t.company_id THEN p.account_company_name
                     WHEN p.account_company_id = t.company_id THEN p.expense_company_name
                END AS other_company, t.machine_id
         FROM finance.titles t
         LEFT JOIN finance.intercompany_refunds r
           ON t.origin IN ('intercompany_refund_receivable', 'intercompany_refund_payable')
          AND r.id = t.origin_id
         LEFT JOIN finance.intercompany_payments p
           ON p.id = CASE WHEN t.origin IN ('intercompany_receivable', 'intercompany_payable')
                          THEN t.origin_id ELSE r.payment_id END
         WHERE t.company_id = $1 AND t.id > $2
         ORDER BY t.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &TitleRow| row.id,
        |row: TitleRow| {
            let kind: TitleKind = row.kind.parse().map_err(corrupt)?;
            let origin: TitleOriginKind = row.origin.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(labels::title_kind(kind)),
                row.partner_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(row.description),
                CsvField::uuid(row.category_id),
                CsvField::text(labels::title_origin(origin)),
                row.origin_id.map(CsvField::uuid).unwrap_or_default(),
                row.planting_id.map(CsvField::uuid).unwrap_or_default(),
                row.purchase_request_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                row.other_company.map(CsvField::text).unwrap_or_default(),
                row.machine_id.map(CsvField::uuid).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(TITLES).map_err(corrupt)
}

#[derive(FromRow)]
struct InstallmentRow {
    title_id: Uuid,
    number: i16,
    due_on: NaiveDate,
    amount: i64,
    settled: i64,
    reversed: i64,
}

async fn installments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do título",
        "Número",
        "Vencimento",
        "Valor",
        "Valor baixado",
        "Valor estornado",
    ]);
    each_row(
        conn,
        "SELECT i.title_id, i.number, i.due_on, i.amount, i.settled - r.amount AS settled,
                r.amount AS reversed
         FROM finance.installments i
         CROSS JOIN LATERAL (
           SELECT COALESCE(SUM(s.amount), 0)::bigint AS amount
           FROM finance.settlements s
           JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
           WHERE s.company_id = $1 AND s.title_id = i.title_id
             AND s.installment_number = i.number AND s.deleted_at IS NULL
             AND o.purpose = 'reversal' AND o.deleted_at IS NULL) r
         JOIN finance.titles t ON t.id = i.title_id
         WHERE t.company_id = $1 AND (i.title_id, i.number) > ($2, $3)
         ORDER BY i.title_id, i.number
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &InstallmentRow| (row.title_id, row.number),
        |row: InstallmentRow| {
            csv.row([
                CsvField::uuid(row.title_id),
                CsvField::integer(i64::from(row.number)),
                CsvField::date(row.due_on),
                CsvField::money(row.amount),
                CsvField::money(row.settled),
                CsvField::money(row.reversed),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(INSTALLMENTS).map_err(corrupt)
}

/// Every purpose `finance.assert_offsets_checks_known()` accepts in `offsets_purpose_check`; an
/// unknown stored text fails the export instead of being labelled as another purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportPurpose {
    Barter,
    Encontro,
    NotCharged,
    CreditorForgave,
    IntercompanyNotCharged,
    IntercompanyOffset,
    Reversal,
    TransactionLink,
    Ledger,
    PaidByOther,
    IntercompanyRefund,
    CreditUse,
    ContractAdvance,
}

impl ExportPurpose {
    fn parse(text: &str) -> Result<Self, RepositoryError> {
        Ok(match text {
            "barter" => Self::Barter,
            "encontro" => Self::Encontro,
            "not_charged" => Self::NotCharged,
            "creditor_forgave" => Self::CreditorForgave,
            "intercompany_not_charged" => Self::IntercompanyNotCharged,
            "intercompany_offset" => Self::IntercompanyOffset,
            "reversal" => Self::Reversal,
            "transaction_link" => Self::TransactionLink,
            "ledger" => Self::Ledger,
            "paid_by_other" => Self::PaidByOther,
            "intercompany_refund" => Self::IntercompanyRefund,
            "credit_use" => Self::CreditUse,
            "contract_advance" => Self::ContractAdvance,
            other => {
                return Err(corrupt(DomainError::Invalid {
                    field: "purpose",
                    message: format!("Finalidade da compensação desconhecida: {other}"),
                }));
            }
        })
    }

    /// `compensacoes.csv`'s "Finalidade".
    fn label(self) -> &'static str {
        match self {
            Self::Barter => "Compensação na troca",
            Self::Encontro => "Encontro de contas",
            Self::NotCharged => "Não cobrado",
            Self::CreditorForgave => "Perdoado pelo credor",
            Self::IntercompanyNotCharged => "Não cobrado entre companhias",
            Self::IntercompanyOffset => "Encontro entre companhias",
            Self::Reversal => "Estorno",
            Self::TransactionLink => "Lançamento",
            Self::Ledger => "Conta corrente de sócios",
            Self::PaidByOther => "Pago com cartão de outra pessoa",
            Self::IntercompanyRefund => "Reembolso entre companhias",
            Self::CreditUse => "Crédito do cliente usado",
            Self::ContractAdvance => "Adiantamento de contrato",
        }
    }

    /// `baixas.csv`'s "Tipo" of a settlement of this purpose on a title of `title_kind`.
    fn settlement_label(self, title_kind: &str) -> &'static str {
        match self {
            Self::TransactionLink if title_kind == "payable" => "Pago por lançamento",
            Self::TransactionLink => "Recebido por lançamento",
            other => other.label(),
        }
    }
}

fn settlement_type(
    kind: &str,
    purpose: Option<&str>,
    title_kind: &str,
) -> Result<&'static str, RepositoryError> {
    if kind != "offset" {
        return Ok("Pagamento");
    }
    let purpose = purpose.ok_or_else(|| {
        corrupt(DomainError::Invalid {
            field: "offset_id",
            message: "Baixa por compensação sem compensação.".to_string(),
        })
    })?;
    Ok(ExportPurpose::parse(purpose)?.settlement_label(title_kind))
}

#[derive(FromRow)]
struct SettlementRow {
    id: Uuid,
    kind: String,
    offset_id: Option<Uuid>,
    purpose: Option<String>,
    title_kind: String,
    card_id: Option<Uuid>,
    title_id: Uuid,
    installment_number: i16,
    account_id: Option<Uuid>,
    amount: i64,
    interest: i64,
    discount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    other_account: Option<String>,
    reversal_reason: Option<String>,
    no_money_moved: bool,
    adjustment_reason: Option<String>,
    credited: bool,
}

async fn settlements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do título",
        "Número da parcela",
        "Id da conta",
        "Valor",
        "Juros e multa",
        "Desconto",
        "Data da baixa",
        "Criada em",
        "Estornada em",
        "Tipo",
        "Id da compensação",
        "Id do cartão",
        "Conta de outra companhia",
        "Motivo do estorno",
        "Motivo dos juros ou desconto",
    ]);
    each_row(
        conn,
        "SELECT s.id, s.title_id, s.installment_number, s.account_id, s.amount, s.interest,
                s.discount, s.settled_on, s.created_at, s.deleted_at, s.kind, s.offset_id,
                o.purpose, t.kind AS title_kind,
                (SELECT COALESCE(m.card_id, e.card_id) FROM finance.transactions x
                 LEFT JOIN finance.transaction_cards m
                   ON m.transaction_id = x.id AND m.account_id = x.account_id
                 LEFT JOIN finance.card_entries e ON e.transaction_id = x.id
                 WHERE x.company_id = s.company_id AND x.origin = 'settlement'
                   AND x.origin_id = s.id) AS card_id,
                p.account_name || ' (' || p.account_company_name || ')' AS other_account,
                s.reversal_reason, s.no_money_moved, s.adjustment_reason,
                EXISTS (SELECT 1 FROM finance.partner_credits c
                        WHERE c.settlement_id = s.id AND c.company_id = s.company_id) AS credited
         FROM finance.settlements s
         JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
         LEFT JOIN finance.offsets o ON o.id = s.offset_id AND o.company_id = s.company_id
         LEFT JOIN finance.intercompany_payments p
           ON p.id = s.intercompany_payment_id AND p.expense_company_id = s.company_id
         WHERE s.company_id = $1 AND s.id > $2
         ORDER BY s.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &SettlementRow| row.id,
        |row: SettlementRow| {
            let reversal_reason = row
                .reversal_reason
                .map(|reason| told_reversal(reason, row.no_money_moved));
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.title_id),
                CsvField::integer(i64::from(row.installment_number)),
                row.account_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::money(row.amount),
                CsvField::money(row.interest),
                CsvField::money(row.discount),
                CsvField::date(row.settled_on),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                CsvField::text(if row.credited {
                    KEPT_AS_CREDIT
                } else {
                    settlement_type(&row.kind, row.purpose.as_deref(), &row.title_kind)?
                }),
                row.offset_id.map(CsvField::uuid).unwrap_or_default(),
                row.card_id.map(CsvField::uuid).unwrap_or_default(),
                row.other_account.map(CsvField::text).unwrap_or_default(),
                reversal_reason.map(CsvField::text).unwrap_or_default(),
                row.adjustment_reason
                    .map(CsvField::text)
                    .unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(SETTLEMENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct ContractRow {
    id: Uuid,
    kind: String,
    number: Option<String>,
    partner_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: Option<i64>,
    agreed_value: Option<i64>,
    pricing: String,
    price_per_sack: Option<i64>,
    premium: Option<i64>,
    payment_modality: String,
    payment_term_days: Option<i32>,
    payment_due_on: Option<NaiveDate>,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    tolerated_at: Option<DateTime<Utc>>,
    tolerated_by: Option<Uuid>,
    tolerated_missing: Option<i64>,
    tolerance_hundredths: Option<i32>,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
    removed_by: Option<Uuid>,
    removal_reason: Option<String>,
}

async fn contracts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Tipo",
        "Número",
        "Id do parceiro",
        "Id do produto",
        "Id da safra",
        "Quantidade (kg)",
        "Tipo de preço",
        "Preço por saca",
        "Adicional por saca",
        "Modalidade de pagamento",
        "Prazo (dias)",
        "Data de pagamento",
        "Entrega de",
        "Entrega até",
        "Observações",
        "Encerrado em",
        "Criado em",
        "Removido em",
        "Contrato por",
        "Valor do contrato",
        "Preço de cada carga",
        "Diferença tolerada em",
        "Id de quem tolerou",
        "Falta tolerada (kg ou R$)",
        "Tolerância (%)",
        "Reaberto em",
        "Id de quem reabriu",
        "Motivo da reabertura",
        "Id de quem removeu",
        "Motivo da remoção",
    ]);
    each_row(
        conn,
        "SELECT id, kind, number, partner_id, product_id, harvest_id, quantity, agreed_value, pricing,
                price_per_sack, premium, payment_modality, payment_term_days, payment_due_on,
                delivery_from, delivery_until, notes, closed_at, created_at, deleted_at,
                tolerated_at, tolerated_by, tolerated_missing,
                tolerance_hundredths, reopened_at, reopened_by, reopen_reason, removed_by,
                removal_reason
         FROM finance.contracts
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &ContractRow| row.id,
        |row: ContractRow| {
            let kind: ContractKind = row.kind.parse().map_err(corrupt)?;
            let pricing = Pricing::new(&row.pricing, row.price_per_sack).map_err(corrupt)?;
            let modality: PaymentModality = row.payment_modality.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(labels::contract_kind(kind)),
                row.number.map(CsvField::text).unwrap_or_default(),
                CsvField::uuid(row.partner_id),
                CsvField::uuid(row.product_id),
                CsvField::uuid(row.harvest_id),
                row.quantity.map(kilograms).unwrap_or_default(),
                CsvField::text(labels::pricing(pricing)),
                pricing
                    .price_per_sack()
                    .map(CsvField::money)
                    .unwrap_or_default(),
                row.premium.map(CsvField::money).unwrap_or_default(),
                CsvField::text(labels::payment_modality(modality)),
                row.payment_term_days
                    .map(|days| CsvField::integer(i64::from(days)))
                    .unwrap_or_default(),
                row.payment_due_on.map(CsvField::date).unwrap_or_default(),
                CsvField::date(row.delivery_from),
                CsvField::date(row.delivery_until),
                row.notes.map(CsvField::text).unwrap_or_default(),
                row.closed_at.map(CsvField::date_time).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                CsvField::text(labels::contract_measure(row.agreed_value)),
                row.agreed_value.map(CsvField::money).unwrap_or_default(),
                row.agreed_value
                    .map(|_| CsvField::text(labels::load_price(pricing)))
                    .unwrap_or_default(),
                row.tolerated_at
                    .map(CsvField::date_time)
                    .unwrap_or_default(),
                row.tolerated_by.map(CsvField::uuid).unwrap_or_default(),
                row.tolerated_missing
                    .map(|missing| match row.agreed_value {
                        Some(_) => CsvField::money(missing),
                        None => kilograms(missing),
                    })
                    .unwrap_or_default(),
                row.tolerance_hundredths
                    .map(percentage)
                    .unwrap_or_default(),
                row.reopened_at.map(CsvField::date_time).unwrap_or_default(),
                row.reopened_by.map(CsvField::uuid).unwrap_or_default(),
                row.reopen_reason
                    .map(CsvField::text)
                    .unwrap_or_default(),
                match (row.removed_by, &row.removal_reason) {
                    (Some(by), _) => CsvField::uuid(by),
                    (None, Some(_)) => CsvField::text("Integração"),
                    (None, None) => CsvField::default(),
                },
                row.removal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CONTRACTS).map_err(corrupt)
}

#[derive(FromRow)]
struct FixationRow {
    id: Uuid,
    contract_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    fixed_on: NaiveDate,
    created_at: DateTime<Utc>,
}

async fn fixations(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Quantidade (kg)",
        "Preço por saca",
        "Data da fixação",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, contract_id, quantity, price_per_sack, fixed_on, created_at
         FROM finance.fixations
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &FixationRow| row.id,
        |row: FixationRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.contract_id),
                kilograms(row.quantity),
                CsvField::money(row.price_per_sack),
                CsvField::date(row.fixed_on),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(FIXATIONS).map_err(corrupt)
}

#[derive(FromRow)]
struct LinkRow {
    id: Uuid,
    sale_contract_id: Uuid,
    purchase_contract_id: Uuid,
    quantity: i64,
    created_at: DateTime<Utc>,
}

async fn links(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato de venda",
        "Id do contrato de compra",
        "Quantidade (kg)",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, sale_contract_id, purchase_contract_id, quantity, created_at
         FROM finance.contract_links
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &LinkRow| row.id,
        |row: LinkRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.sale_contract_id),
                CsvField::uuid(row.purchase_contract_id),
                kilograms(row.quantity),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(LINKS).map_err(corrupt)
}

#[derive(FromRow)]
struct PurchaseRow {
    id: Uuid,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    purchased_on: NaiveDate,
    purchased_at: Option<DateTime<Utc>>,
    harvest_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    board_price: Option<i64>,
    premium: Option<i64>,
    contract_id: Option<Uuid>,
    status: String,
    stock_movement_id: Option<Uuid>,
    rejection_code: Option<String>,
    created_at: DateTime<Utc>,
    competence: NaiveDate,
    competence_source: String,
    competence_pending: Option<NaiveDate>,
    producer_note: Option<String>,
    withholding_reason: Option<String>,
    note_number: Option<String>,
}

async fn purchases(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do produtor",
        "Id do produto",
        "Quantidade (kg)",
        "Data da compra",
        "Id da safra",
        "Id da lousa",
        "Preço da lousa por saca",
        "Adicional por saca",
        "Id do contrato",
        "Situação",
        "Id do movimento do estoque",
        "Motivo da recusa",
        "Criada em",
        "Competência",
        "Origem da competência",
        "Competência pendente",
        "Hora da compra",
        "Nota do produtor",
        "Motivo do imposto tirado",
        "Número da nota de origem",
    ]);
    each_row(
        conn,
        "SELECT p.id, p.producer_id, p.product_id, p.quantity, p.purchased_on, p.purchased_at,
                p.harvest_id, COALESCE(s.board_price_id, r.board_price_id) AS board_price_id,
                COALESCE(s.board_price, r.board_price) AS board_price,
                COALESCE(s.premium,
                         (SELECT i.price_per_sack - r.board_price FROM finance.purchase_items i
                          WHERE i.purchase_id = p.id AND i.line = 1)) AS premium,
                p.contract_id, p.status,
                p.stock_movement_id, p.rejection_code, p.created_at,
                COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
                  AS competence,
                COALESCE(p.competence_source, 'purchased_on') AS competence_source,
                p.competence_pending, p.producer_note, p.withholding_reason,
                n.number AS note_number
         FROM finance.purchases p
         LEFT JOIN finance.purchase_spot_prices s ON s.purchase_id = p.id
         LEFT JOIN finance.purchase_lousa_references r ON r.purchase_id = p.id
         LEFT JOIN finance.purchase_fiscal_notes n ON n.purchase_id = p.id
         WHERE p.company_id = $1 AND p.id > $2
         ORDER BY p.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &PurchaseRow| row.id,
        |row: PurchaseRow| {
            let status: CommercialStatus = row.status.parse().map_err(corrupt)?;
            let source: CompetenceSource = row.competence_source.parse().map_err(corrupt)?;
            let note = row
                .producer_note
                .map(|note| note.parse::<ProducerNote>())
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.producer_id),
                CsvField::uuid(row.product_id),
                kilograms(row.quantity),
                CsvField::date(row.purchased_on),
                row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
                row.board_price_id.map(CsvField::uuid).unwrap_or_default(),
                row.board_price.map(CsvField::money).unwrap_or_default(),
                row.premium.map(CsvField::money).unwrap_or_default(),
                row.contract_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(labels::purchase_status(status)),
                row.stock_movement_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.rejection_code
                    .as_deref()
                    .map(|code| CsvField::text(labels::rejection(code)))
                    .unwrap_or_default(),
                CsvField::date_time(row.created_at),
                CsvField::text(format_month(row.competence)),
                CsvField::text(source.label()),
                row.competence_pending
                    .map(|month| CsvField::text(format_month(month)))
                    .unwrap_or_default(),
                row.purchased_at
                    .map(|moment| CsvField::text(format_time(moment)))
                    .unwrap_or_default(),
                note.map(|note| CsvField::text(labels::producer_note(note)))
                    .unwrap_or_default(),
                row.withholding_reason
                    .as_deref()
                    .map(CsvField::text)
                    .unwrap_or_default(),
                row.note_number
                    .as_deref()
                    .map(CsvField::text)
                    .unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PURCHASES).map_err(corrupt)
}

#[derive(FromRow)]
struct PurchaseItemRow {
    purchase_id: Uuid,
    line: i16,
    quantity: i64,
    price_per_sack: Option<i64>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
}

async fn purchase_items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da compra",
        "Linha",
        "Quantidade (kg)",
        "Preço por saca",
        "Id da lousa",
        "Valor",
    ]);
    each_row(
        conn,
        "SELECT i.purchase_id, part.line, part.quantity, part.price_per_sack, part.board_price_id,
                part.value
         FROM finance.purchase_items i
         JOIN finance.purchases p ON p.id = i.purchase_id
         LEFT JOIN finance.purchase_over_contracts o ON o.purchase_id = i.purchase_id
         CROSS JOIN LATERAL (VALUES
           (i.line, i.quantity - COALESCE(o.quantity, 0),
            COALESCE(o.contract_price_per_sack, i.price_per_sack), i.board_price_id,
            i.value - COALESCE(o.value, 0)),
           (2::smallint, o.quantity, o.price_per_sack, NULL, o.value)
         ) AS part (line, quantity, price_per_sack, board_price_id, value)
         WHERE p.company_id = $1 AND (i.purchase_id, part.line) > ($2, $3) AND part.quantity > 0
         ORDER BY i.purchase_id, part.line
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &PurchaseItemRow| (row.purchase_id, row.line),
        |row: PurchaseItemRow| {
            csv.row([
                CsvField::uuid(row.purchase_id),
                CsvField::integer(i64::from(row.line)),
                kilograms(row.quantity),
                row.price_per_sack.map(CsvField::money).unwrap_or_default(),
                row.board_price_id.map(CsvField::uuid).unwrap_or_default(),
                row.value.map(CsvField::money).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PURCHASE_ITEMS).map_err(corrupt)
}

#[derive(FromRow)]
struct SaleRow {
    id: Uuid,
    movement_id: Uuid,
    movement_kind: String,
    ticket_id: Option<Uuid>,
    buyer_id: Option<Uuid>,
    product_id: Uuid,
    quantity: i64,
    sold_on: NaiveDate,
    occurred_at: DateTime<Utc>,
    harvest_id: Option<Uuid>,
    price_per_sack: Option<i64>,
    contract_id: Option<Uuid>,
    status: String,
    created_at: DateTime<Utc>,
}

async fn sales(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do movimento",
        "Tipo do movimento",
        "Id do ticket",
        "Id do comprador",
        "Id do produto",
        "Quantidade (kg)",
        "Data da venda",
        "Aconteceu em",
        "Id da safra",
        "Preço por saca",
        "Id do contrato",
        "Situação",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, movement_id, movement_kind, ticket_id, buyer_id, product_id, quantity,
                sold_on, occurred_at, harvest_id, price_per_sack, contract_id, status, created_at
         FROM finance.sales
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &SaleRow| row.id,
        |row: SaleRow| {
            let kind: MovementKind = row.movement_kind.parse().map_err(corrupt)?;
            let status: CommercialStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.movement_id),
                CsvField::text(labels::movement_kind(kind)),
                row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
                row.buyer_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::uuid(row.product_id),
                kilograms(row.quantity),
                CsvField::date(row.sold_on),
                CsvField::date_time_seconds(row.occurred_at),
                row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
                row.price_per_sack.map(CsvField::money).unwrap_or_default(),
                row.contract_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(labels::sale_status(status)),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(SALES).map_err(corrupt)
}

#[derive(FromRow)]
struct SaleItemRow {
    sale_id: Uuid,
    line: i16,
    quantity: i64,
    price_per_sack: Option<i64>,
    fixation_id: Option<Uuid>,
    board_price_id: Option<Uuid>,
    value: Option<i64>,
    allocation_id: Option<Uuid>,
}

async fn sale_items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da venda",
        "Linha",
        "Quantidade (kg)",
        "Preço por saca",
        "Id da fixação",
        "Id da lousa",
        "Valor",
        "Id da alocação",
    ]);
    each_row(
        conn,
        "SELECT i.sale_id, i.line, i.quantity, i.price_per_sack, i.fixation_id, i.board_price_id,
                i.value, i.allocation_id
         FROM finance.sale_items i
         JOIN finance.sales s ON s.id = i.sale_id
         WHERE s.company_id = $1 AND (i.sale_id, i.line) > ($2, $3)
         ORDER BY i.sale_id, i.line
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &SaleItemRow| (row.sale_id, row.line),
        |row: SaleItemRow| {
            csv.row([
                CsvField::uuid(row.sale_id),
                CsvField::integer(i64::from(row.line)),
                kilograms(row.quantity),
                row.price_per_sack.map(CsvField::money).unwrap_or_default(),
                row.fixation_id.map(CsvField::uuid).unwrap_or_default(),
                row.board_price_id.map(CsvField::uuid).unwrap_or_default(),
                row.value.map(CsvField::money).unwrap_or_default(),
                row.allocation_id.map(CsvField::uuid).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(SALE_ITEMS).map_err(corrupt)
}

#[derive(FromRow)]
struct WithdrawalRow {
    id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    withdrawn_on: NaiveDate,
    harvest_id: Option<Uuid>,
    fee_per_sack: Option<i64>,
    value: Option<i64>,
    status: String,
    created_at: DateTime<Utc>,
    partner_contract_id: Option<Uuid>,
    partner_contract_linked_at: Option<DateTime<Utc>>,
    partner_contract_linked_by: Option<Uuid>,
    waived_by_service_contract_id: Option<Uuid>,
    waived_quantity: i64,
    fee_exemption: Option<String>,
    covered_quantity: Option<i64>,
}

async fn withdrawals(
    conn: &mut PgConnection,
    company_id: Uuid,
    farm: bool,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do movimento",
        "Id do ticket",
        "Id do produtor",
        "Id do produto",
        "Quantidade (kg)",
        "Data da retirada",
        "Id da safra",
        "Taxa por saca",
        "Valor da taxa",
        "Situação",
        "Criada em",
        "Id do contrato de sócio",
        "Ligada ao contrato de sócio em",
        "Ligada ao contrato de sócio por",
        "Isenta pelo contrato de serviço",
        "Quantidade isenta (kg)",
        "Quantidade cobrada (kg)",
        "Isenção da taxa",
        "Quantidade coberta pelo saldo (kg)",
    ]);
    each_row(
        conn,
        "SELECT w.id, w.movement_id, w.ticket_id, w.producer_id, w.product_id, w.quantity,
                w.withdrawn_on, w.harvest_id, c.fee_per_sack, c.value, w.status, w.created_at,
                w.partner_contract_id, w.partner_contract_linked_at, w.partner_contract_linked_by,
                w.waived_by_service_contract_id, w.waived_quantity, w.fee_exemption,
                w.covered_quantity
         FROM finance.withdrawals w
         LEFT JOIN finance.withdrawal_charges c ON c.withdrawal_id = w.id
         WHERE w.company_id = $1 AND w.id > $2
         ORDER BY w.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &WithdrawalRow| row.id,
        |row: WithdrawalRow| {
            let status: CommercialStatus = row.status.parse().map_err(corrupt)?;
            let exemption = row
                .fee_exemption
                .as_deref()
                .map(str::parse::<FeeExemption>)
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.movement_id),
                row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::uuid(row.producer_id),
                CsvField::uuid(row.product_id),
                kilograms(row.quantity),
                CsvField::date(row.withdrawn_on),
                row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
                row.fee_per_sack.map(CsvField::money).unwrap_or_default(),
                row.value.map(CsvField::money).unwrap_or_default(),
                CsvField::text(labels::withdrawal_status(status, farm)),
                CsvField::date_time(row.created_at),
                row.partner_contract_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.partner_contract_linked_at
                    .map(CsvField::date_time)
                    .unwrap_or_default(),
                row.partner_contract_linked_by
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.waived_by_service_contract_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                kilograms(row.waived_quantity),
                kilograms(
                    row.covered_quantity
                        .unwrap_or(row.quantity)
                        .saturating_sub(row.waived_quantity),
                ),
                exemption
                    .map(|exemption| CsvField::text(labels::fee_exemption(exemption)))
                    .unwrap_or_default(),
                row.covered_quantity.map(kilograms).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(WITHDRAWALS).map_err(corrupt)
}

#[derive(FromRow)]
struct InputPurchaseRow {
    id: Uuid,
    supplier_id: Uuid,
    invoice_number: Option<String>,
    purchased_on: NaiveDate,
    category_id: Uuid,
    status: String,
    purchase_request_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    freight_value: Option<i64>,
    freight_id: Option<Uuid>,
    undone_at: Option<DateTime<Utc>>,
    undone_by: Option<Uuid>,
    undo_reason: Option<String>,
    awaits_delivery: bool,
    note_number: Option<String>,
}

async fn input_purchases(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do fornecedor",
        "Nota",
        "Data da compra",
        "Id da categoria",
        "Situação",
        "Id do pedido de compra",
        "Criada em",
        "Frete",
        "Id do frete",
        "Estornada em",
        "Estornada por",
        "Motivo do estorno",
        "Entrada no estoque",
        "Número da nota de origem",
    ]);
    each_row(
        conn,
        "SELECT p.id, p.supplier_id, p.invoice_number, p.purchased_on, p.category_id, p.status,
                p.purchase_request_id, p.created_at, p.freight_value, p.freight_id, p.undone_at,
                p.undone_by, p.undo_reason, p.awaits_delivery, n.number AS note_number
         FROM finance.input_purchases p
         LEFT JOIN finance.input_purchase_fiscal_notes n ON n.input_purchase_id = p.id
         WHERE p.company_id = $1 AND p.id > $2
         ORDER BY p.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &InputPurchaseRow| row.id,
        |row: InputPurchaseRow| {
            let status: InputPurchaseStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.supplier_id),
                row.invoice_number.map(CsvField::text).unwrap_or_default(),
                CsvField::date(row.purchased_on),
                CsvField::uuid(row.category_id),
                CsvField::text(labels::input_purchase_status(status)),
                row.purchase_request_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                CsvField::date_time(row.created_at),
                row.freight_value.map(CsvField::money).unwrap_or_default(),
                row.freight_id.map(CsvField::uuid).unwrap_or_default(),
                removal(row.undone_at),
                row.undone_by.map(CsvField::uuid).unwrap_or_default(),
                row.undo_reason.map(CsvField::text).unwrap_or_default(),
                CsvField::text(if row.awaits_delivery {
                    "Na chegada"
                } else {
                    "Na compra"
                }),
                row.note_number.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(INPUT_PURCHASES).map_err(corrupt)
}

#[derive(FromRow)]
struct EmployeePaymentRow {
    id: Uuid,
    employee_id: Uuid,
    kind: String,
    reference_month: NaiveDate,
    amount: i64,
    half_days: Option<i16>,
    due_on: NaiveDate,
    category_id: Uuid,
    notes: Option<String>,
    status: String,
    automatic: bool,
    origin_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    gross_amount: Option<i64>,
    deducted_from: Option<Uuid>,
    deducted_amount: Option<i64>,
    salary_lines: Json<Vec<SalaryLineRow>>,
}

/// `INSS [7,50%]: -250,00 | Hora extra: 100,00 (domingo)`.
fn salary_lines_text(lines: &[SalaryLineRow]) -> String {
    lines
        .iter()
        .map(|line| {
            let sign = if line.kind == "deduct" { "-" } else { "" };
            let amount = hundredths(line.amount.unsigned_abs());
            let notes = line
                .notes
                .as_ref()
                .map(|notes| format!(" ({notes})"))
                .unwrap_or_default();
            let rate = line
                .rate
                .map(|rate| format!(" [{}%]", hundredths(rate.unsigned_abs().into())))
                .unwrap_or_default();
            format!("{}{rate}: {sign}{amount}{notes}", line.name)
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

async fn employee_payments(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Tipo",
        "Mês de referência",
        "Valor",
        "Dias",
        "Vencimento",
        "Id da categoria",
        "Observações",
        "Situação",
        "Criado em",
        "Lançado automaticamente",
        "Id do lançamento",
        "Valor bruto",
        "Descontado do salário",
        "Id do salário do desconto",
        "Acréscimos e descontos",
    ]);
    each_row(
        conn,
        "SELECT id, employee_id, kind, reference_month, amount, half_days, due_on, category_id,
                notes, status, (origin = 'scheduled_salary') AS automatic, origin_id, created_at,
                gross_amount, deducted_from, deducted_amount, salary_lines
         FROM finance.employee_payments
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &EmployeePaymentRow| row.id,
        |row: EmployeePaymentRow| {
            let kind: EmployeePaymentKind = row.kind.parse().map_err(corrupt)?;
            let status: EmployeePaymentStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.employee_id),
                CsvField::text(labels::employee_payment_kind(kind)),
                CsvField::text(format_month(row.reference_month)),
                CsvField::money(row.amount),
                row.half_days
                    .map(|half_days| CsvField::decimal(days_of(i64::from(half_days))))
                    .unwrap_or_default(),
                CsvField::date(row.due_on),
                CsvField::uuid(row.category_id),
                row.notes.map(CsvField::text).unwrap_or_default(),
                CsvField::text(labels::employee_payment_status(status)),
                CsvField::date_time(row.created_at),
                CsvField::boolean(row.automatic),
                row.origin_id.map(CsvField::uuid).unwrap_or_default(),
                row.gross_amount.map(CsvField::money).unwrap_or_default(),
                row.deducted_amount.map(CsvField::money).unwrap_or_default(),
                row.deducted_from.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(salary_lines_text(&row.salary_lines)),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(EMPLOYEE_PAYMENTS).map_err(corrupt)
}

#[derive(FromRow)]
struct InputPurchaseItemRow {
    input_purchase_id: Uuid,
    line: i16,
    product_id: Uuid,
    quantity: i64,
    cost: i64,
    package_grams: Option<i64>,
}

async fn input_purchase_items(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da compra de insumos",
        "Linha",
        "Id do produto",
        "Quantidade (g, mL ou un)",
        "Custo",
        "Quilos por embalagem",
    ]);
    each_row(
        conn,
        "SELECT i.input_purchase_id, i.line, i.product_id, i.quantity, i.cost, i.package_grams
         FROM finance.input_purchase_items i
         JOIN finance.input_purchases p ON p.id = i.input_purchase_id
         WHERE p.company_id = $1 AND (i.input_purchase_id, i.line) > ($2, $3)
         ORDER BY i.input_purchase_id, i.line
         LIMIT $4",
        company_id,
        FIRST_LINE,
        |row: &InputPurchaseItemRow| (row.input_purchase_id, row.line),
        |row: InputPurchaseItemRow| {
            csv.row([
                CsvField::uuid(row.input_purchase_id),
                CsvField::integer(i64::from(row.line)),
                CsvField::uuid(row.product_id),
                CsvField::integer(row.quantity),
                CsvField::money(row.cost),
                row.package_grams
                    .map(|grams| CsvField::quantity(grams, 3))
                    .unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(INPUT_PURCHASE_ITEMS).map_err(corrupt)
}

#[derive(FromRow)]
struct BoardPriceRow {
    id: Uuid,
    product_id: Uuid,
    effective_at: DateTime<Utc>,
    price_per_sack: i64,
    created_at: DateTime<Utc>,
}

async fn board_prices(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do produto",
        "Vale desde",
        "Preço por saca",
        "Criada em",
    ]);
    each_row(
        conn,
        "SELECT id, product_id, effective_at, price_per_sack, created_at
         FROM finance.board_prices
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &BoardPriceRow| row.id,
        |row: BoardPriceRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.product_id),
                CsvField::date_time_seconds(row.effective_at),
                CsvField::money(row.price_per_sack),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(BOARD_PRICES).map_err(corrupt)
}

#[derive(FromRow)]
struct FreightRow {
    id: Uuid,
    ticket_id: Option<Uuid>,
    carrier_id: Uuid,
    terms: String,
    company_pays: bool,
    method: Option<String>,
    rate: Option<i64>,
    measure: Option<Decimal>,
    value: Option<i64>,
    due_on: Option<NaiveDate>,
    informed_value: Option<i64>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn freights(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do ticket",
        "Id da transportadora",
        "Condição do frete",
        "A companhia paga",
        "Forma de cobrança",
        "Tarifa",
        "Medida",
        "Valor do frete",
        "Vencimento",
        "Valor informado pela transportadora",
        "Criado em",
        "Removido em",
    ]);
    each_row(
        conn,
        "SELECT f.id, f.ticket_id, f.carrier_id, f.terms, f.company_pays, p.method, p.rate,
                p.measure, p.value, p.due_on, f.informed_value, f.created_at, f.deleted_at
         FROM finance.freights f
         LEFT JOIN finance.freight_payments p ON p.freight_id = f.id
         WHERE f.company_id = $1 AND f.id > $2
         ORDER BY f.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &FreightRow| row.id,
        |row: FreightRow| {
            let terms: FreightTerms = row.terms.parse().map_err(corrupt)?;
            let method = row
                .method
                .as_deref()
                .map(str::parse::<FreightMethod>)
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.id),
                row.ticket_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::uuid(row.carrier_id),
                CsvField::text(labels::freight_terms(terms)),
                CsvField::boolean(row.company_pays),
                method
                    .map(|method| CsvField::text(labels::freight_method(method)))
                    .unwrap_or_default(),
                row.rate.map(CsvField::money).unwrap_or_default(),
                row.measure.map(CsvField::decimal).unwrap_or_default(),
                row.value.map(CsvField::money).unwrap_or_default(),
                row.due_on.map(CsvField::date).unwrap_or_default(),
                row.informed_value.map(CsvField::money).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(FREIGHTS).map_err(corrupt)
}

#[derive(FromRow)]
struct SettingsRow {
    company_id: Uuid,
    withdrawal_markup_per_sack: i64,
    drying_cleaning_fee_per_sack: Option<i64>,
    buyer_payment_business_days: Option<i32>,
    producer_payment_business_days: Option<i32>,
    shortfall_charge_term_business_days: Option<i32>,
    shareholder_withdrawals_fee_free: bool,
}

async fn settings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let row: Option<SettingsRow> = sqlx::query_as(
        "SELECT company_id, withdrawal_markup_per_sack, drying_cleaning_fee_per_sack,
                buyer_payment_business_days, producer_payment_business_days,
                shortfall_charge_term_business_days, shareholder_withdrawals_fee_free
         FROM finance.settings
         WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;

    let settings = match row {
        Some(row) => {
            let mut settings = Settings::restore(
                row.company_id,
                row.withdrawal_markup_per_sack,
                row.drying_cleaning_fee_per_sack,
            )
            .map_err(corrupt)?;
            settings
                .set_buyer_payment_days(row.buyer_payment_business_days)
                .map_err(corrupt)?;
            settings
                .set_producer_payment_days(row.producer_payment_business_days)
                .map_err(corrupt)?;
            settings
                .set_shortfall_charge_term(row.shortfall_charge_term_business_days)
                .map_err(corrupt)?;
            settings.set_shareholder_withdrawals_fee_free(row.shareholder_withdrawals_fee_free);
            settings
        }
        None => Settings::defaults(company_id),
    };

    let mut csv = CsvWriter::new([
        "Id da companhia",
        "Acréscimo na compra para retirada (por saca)",
        "Taxa de secagem e limpeza (por saca)",
        "Prazo do comprador (dias úteis)",
        "Prazo do produtor (dias úteis)",
        "Prazo da cobrança de isenção (dias úteis)",
        "Retiradas de sócios sem taxa",
    ]);
    let days = |days: Option<i32>| {
        days.map(|days| CsvField::integer(i64::from(days)))
            .unwrap_or_default()
    };
    csv.row([
        CsvField::uuid(settings.company_id()),
        CsvField::money(settings.withdrawal_markup_per_sack()),
        settings
            .drying_cleaning_fee_per_sack()
            .map(CsvField::money)
            .unwrap_or_default(),
        days(settings.buyer_payment_business_days()),
        days(settings.producer_payment_business_days()),
        days(settings.shortfall_charge_term_business_days()),
        CsvField::boolean(settings.shareholder_withdrawals_fee_free()),
    ]);
    csv.finish(SETTINGS).map_err(corrupt)
}

async fn shareholders(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT partner_id FROM finance.settings_shareholders
         WHERE company_id = $1
         ORDER BY partner_id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id do sócio"]);
    for id in ids {
        csv.row([CsvField::uuid(id)]);
    }
    csv.finish(SHAREHOLDERS).map_err(corrupt)
}

#[derive(FromRow)]
struct HarvestClosingRow {
    id: Uuid,
    harvest_id: Uuid,
    product_id: Uuid,
    bought: i64,
    bought_unpriced: i64,
    average_purchase_price: Option<i64>,
    sold: i64,
    sold_unpriced: i64,
    average_sale_price: Option<i64>,
    gain_per_sack: Option<i64>,
    gross_result: Option<i64>,
    to_deliver: i64,
    to_receive: i64,
    company_stock: i64,
    uncovered: i64,
    carried_surplus_quantity: i64,
    carried_surplus_value: i64,
    surplus_quantity: i64,
    surplus_price_per_sack: Option<i64>,
    surplus_value: i64,
    surplus_status: Option<String>,
    surplus_movement_id: Option<Uuid>,
    surplus_rejection_code: Option<String>,
    partial: bool,
    closed_at: DateTime<Utc>,
    closed_by: Uuid,
    reopened_at: Option<DateTime<Utc>>,
    reopened_by: Option<Uuid>,
    reopen_reason: Option<String>,
    missing_quantity: Option<i64>,
}

async fn harvest_closings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do fechamento",
        "Id da safra",
        "Id do produto",
        "Comprado (kg)",
        "Comprado sem preço (kg)",
        "Preço médio de compra por saca",
        "Vendido (kg)",
        "Vendido sem preço (kg)",
        "Preço médio de venda por saca",
        "Ganho por saca",
        "Resultado bruto",
        "A entregar (kg)",
        "A receber (kg)",
        "Estoque da companhia (kg)",
        "Falta para cobrir as vendas (kg)",
        "Sobra já lançada (kg)",
        "Valor da sobra já lançada",
        "Sobra técnica (kg)",
        "Preço da sobra por saca",
        "Valor da sobra",
        "Situação da sobra",
        "Id do movimento da sobra",
        "Código da recusa da sobra",
        "Parcial",
        "Fechado em",
        "Fechado por",
        "Reaberto em",
        "Reaberto por",
        "Motivo da reabertura",
        "Falta entrada (kg)",
    ]);
    each_row(
        conn,
        "SELECT c.id, c.harvest_id, p.product_id, p.bought, p.bought_unpriced,
                p.average_purchase_price, p.sold, p.sold_unpriced, p.average_sale_price,
                p.gain_per_sack, p.gross_result, p.to_deliver, p.to_receive, p.company_stock,
                p.uncovered, p.carried_surplus_quantity, p.carried_surplus_value,
                p.surplus_quantity, p.surplus_price_per_sack, p.surplus_value, p.surplus_status,
                p.surplus_movement_id, p.surplus_rejection_code, c.partial, c.closed_at,
                c.closed_by, c.reopened_at, c.reopened_by, c.reopen_reason, p.missing_quantity
         FROM finance.harvest_closing_products p
         JOIN finance.harvest_closings c ON c.id = p.closing_id
         WHERE c.company_id = $1 AND (p.closing_id, p.product_id) > ($2, $3)
         ORDER BY p.closing_id, p.product_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &HarvestClosingRow| (row.id, row.product_id),
        |row: HarvestClosingRow| {
            let status = row
                .surplus_status
                .as_deref()
                .map(|status| {
                    labels::surplus_status(status).ok_or_else(|| {
                        RepositoryError::Unexpected(
                            format!("unknown surplus status {status}").into(),
                        )
                    })
                })
                .transpose()?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.harvest_id),
                CsvField::uuid(row.product_id),
                kilograms(row.bought),
                kilograms(row.bought_unpriced),
                row.average_purchase_price
                    .map(CsvField::money)
                    .unwrap_or_default(),
                kilograms(row.sold),
                kilograms(row.sold_unpriced),
                row.average_sale_price
                    .map(CsvField::money)
                    .unwrap_or_default(),
                row.gain_per_sack.map(CsvField::money).unwrap_or_default(),
                row.gross_result.map(CsvField::money).unwrap_or_default(),
                kilograms(row.to_deliver),
                kilograms(row.to_receive),
                kilograms(row.company_stock),
                kilograms(row.uncovered),
                kilograms(row.carried_surplus_quantity),
                CsvField::money(row.carried_surplus_value),
                kilograms(row.surplus_quantity),
                row.surplus_price_per_sack
                    .map(CsvField::money)
                    .unwrap_or_default(),
                CsvField::money(row.surplus_value),
                status.map(CsvField::text).unwrap_or_default(),
                row.surplus_movement_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                row.surplus_rejection_code
                    .map(CsvField::text)
                    .unwrap_or_default(),
                CsvField::boolean(row.partial),
                CsvField::date_time(row.closed_at),
                CsvField::uuid(row.closed_by),
                row.reopened_at.map(CsvField::date_time).unwrap_or_default(),
                row.reopened_by.map(CsvField::uuid).unwrap_or_default(),
                row.reopen_reason.map(CsvField::text).unwrap_or_default(),
                row.missing_quantity.map(kilograms).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(HARVEST_CLOSINGS).map_err(corrupt)
}

#[derive(FromRow)]
struct HarvestClosingOwnerRow {
    closing_id: Uuid,
    product_id: Uuid,
    owner_id: Option<Uuid>,
    quantity: i64,
    owner_group: String,
}

async fn harvest_closing_owners(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<HarvestClosingOwnerRow> = sqlx::query_as(
        "SELECT o.closing_id, o.product_id, o.owner_id, o.quantity, o.owner_group
         FROM finance.harvest_closing_owners o
         JOIN finance.harvest_closings c ON c.id = o.closing_id
         WHERE c.company_id = $1
         ORDER BY o.closing_id, o.product_id, o.owner_id NULLS FIRST",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do fechamento",
        "Id do produto",
        "Id do dono",
        "Quantidade (kg)",
        "Grupo",
    ]);
    for row in rows {
        let group: OwnerGroup = row.owner_group.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.closing_id),
            CsvField::uuid(row.product_id),
            row.owner_id.map(CsvField::uuid).unwrap_or_default(),
            kilograms(row.quantity),
            CsvField::text(labels::owner_group(group)),
        ]);
    }
    csv.finish(HARVEST_CLOSING_OWNERS).map_err(corrupt)
}

#[derive(FromRow)]
struct HarvestClosingTicketRow {
    closing_id: Uuid,
    ticket_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    second_weighing_at: DateTime<Utc>,
    customer_id: Option<Uuid>,
    left_out: Option<bool>,
}

async fn harvest_closing_tickets(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id do fechamento",
        "Id do ticket",
        "Id do produto",
        "Quantidade (kg)",
        "Data da 2ª pesagem",
        "Id do comprador",
        "Continua recusada",
    ]);
    each_row(
        conn,
        "SELECT t.closing_id, t.ticket_id, t.product_id, t.quantity, t.second_weighing_at,
                t.customer_id, t.left_out
         FROM (SELECT closing_id, ticket_id, product_id, quantity, second_weighing_at,
                      customer_id, NULL::boolean AS left_out
               FROM finance.harvest_closing_tickets
               UNION ALL
               SELECT closing_id, ticket_id, product_id, quantity, second_weighing_at,
                      customer_id, left_out
               FROM finance.harvest_closing_refused_tickets) t
         JOIN finance.harvest_closings c ON c.id = t.closing_id
         WHERE c.company_id = $1 AND (t.closing_id, t.ticket_id) > ($2, $3)
         ORDER BY t.closing_id, t.ticket_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &HarvestClosingTicketRow| (row.closing_id, row.ticket_id),
        |row: HarvestClosingTicketRow| {
            csv.row([
                CsvField::uuid(row.closing_id),
                CsvField::uuid(row.ticket_id),
                CsvField::uuid(row.product_id),
                kilograms(row.quantity),
                CsvField::date_time(row.second_weighing_at),
                row.customer_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(match row.left_out {
                    None => "Não",
                    Some(false) => "Falta entrada",
                    Some(true) => "Deixada de fora",
                }),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(HARVEST_CLOSING_TICKETS).map_err(corrupt)
}

fn percentage(hundredths: i32) -> CsvField<'static> {
    CsvField::quantity(i64::from(hundredths), 2)
}

#[derive(FromRow)]
struct WithholdingTaxRow {
    id: Uuid,
    name: String,
    rate: i32,
    withheld_by_default: bool,
    active: bool,
    payee_id: Uuid,
    due_day: i16,
    due_day_adjustment: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

fn due_day_adjustment_label(adjustment: &str) -> Result<&'static str, RepositoryError> {
    match adjustment.parse().map_err(corrupt)? {
        DueDayAdjustment::PreviousBusinessDay => Ok("Antecipa para o dia útil anterior"),
        DueDayAdjustment::None => Ok("Mantém o dia"),
    }
}

async fn withholding_taxes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Percentual",
        "Retido por padrão",
        "Ativo",
        "Id do favorecido",
        "Dia de vencimento",
        "Ajuste do vencimento",
        "Criado em",
        "Removido em",
    ]);
    each_row(
        conn,
        "SELECT id, name, rate, withheld_by_default, active, payee_id, due_day,
                due_day_adjustment, created_at, deleted_at
         FROM finance.withholding_taxes
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &WithholdingTaxRow| row.id,
        |row: WithholdingTaxRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.name),
                percentage(row.rate),
                CsvField::boolean(row.withheld_by_default),
                CsvField::boolean(row.active),
                CsvField::uuid(row.payee_id),
                CsvField::integer(i64::from(row.due_day)),
                CsvField::text(due_day_adjustment_label(&row.due_day_adjustment)?),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(WITHHOLDING_TAXES).map_err(corrupt)
}

#[derive(FromRow)]
struct ProducerWithholdingRow {
    producer_id: Uuid,
    tax_id: Uuid,
    withheld: bool,
}

async fn producer_withholdings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id do produtor", "Id do imposto", "Retido"]);
    each_row(
        conn,
        "SELECT producer_id, tax_id, withheld
         FROM finance.producer_withholdings
         WHERE company_id = $1 AND (producer_id, tax_id) > ($2, $3)
         ORDER BY producer_id, tax_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &ProducerWithholdingRow| (row.producer_id, row.tax_id),
        |row: ProducerWithholdingRow| {
            csv.row([
                CsvField::uuid(row.producer_id),
                CsvField::uuid(row.tax_id),
                CsvField::boolean(row.withheld),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PRODUCER_WITHHOLDINGS).map_err(corrupt)
}

#[derive(FromRow)]
struct PurchaseWithholdingRow {
    purchase_id: Uuid,
    tax_id: Uuid,
    name: String,
    rate: i32,
    amount: Option<i64>,
    status: String,
    guide_title_id: Option<Uuid>,
}

async fn purchase_withholdings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da compra",
        "Id do imposto",
        "Nome do imposto",
        "Percentual",
        "Valor retido",
        "Situação",
        "Id do título da guia",
    ]);
    each_row(
        conn,
        "SELECT w.purchase_id, w.tax_id, w.name, w.rate, w.amount, w.status, w.guide_title_id
         FROM finance.purchase_withholdings w
         JOIN finance.purchases p ON p.id = w.purchase_id
         WHERE p.company_id = $1 AND (w.purchase_id, w.tax_id) > ($2, $3)
         ORDER BY w.purchase_id, w.tax_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &PurchaseWithholdingRow| (row.purchase_id, row.tax_id),
        |row: PurchaseWithholdingRow| {
            let status: WithholdingStatus = row.status.parse().map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.purchase_id),
                CsvField::uuid(row.tax_id),
                CsvField::text(row.name),
                percentage(row.rate),
                row.amount.map(CsvField::money).unwrap_or_default(),
                CsvField::text(labels::withholding_status(status)),
                row.guide_title_id.map(CsvField::uuid).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PURCHASE_WITHHOLDINGS).map_err(corrupt)
}

#[derive(FromRow)]
struct PurchaseWithholdingPartRow {
    purchase_id: Uuid,
    tax_id: Uuid,
    guide_title_id: Uuid,
    amount: i64,
}

async fn purchase_withholding_parts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id da compra",
        "Id do imposto",
        "Id do título da guia",
        "Valor retido nesta guia",
    ]);
    each_row(
        conn,
        "SELECT h.purchase_id, h.tax_id, h.guide_title_id, h.amount
         FROM finance.purchase_withholding_parts h
         JOIN finance.purchases p ON p.id = h.purchase_id
         WHERE p.company_id = $1 AND (h.purchase_id, h.guide_title_id) > ($2, $3)
         ORDER BY h.purchase_id, h.guide_title_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &PurchaseWithholdingPartRow| (row.purchase_id, row.guide_title_id),
        |row: PurchaseWithholdingPartRow| {
            csv.row([
                CsvField::uuid(row.purchase_id),
                CsvField::uuid(row.tax_id),
                CsvField::uuid(row.guide_title_id),
                CsvField::money(row.amount),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PURCHASE_WITHHOLDING_PARTS).map_err(corrupt)
}

#[derive(FromRow)]
struct MonthlyWithholdingRow {
    id: Uuid,
    tax_id: Uuid,
    month: NaiveDate,
    payee_id: Uuid,
    due_on: NaiveDate,
}

async fn monthly_withholdings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do imposto",
        "Mês",
        "Id do favorecido",
        "Vencimento",
    ]);
    each_row(
        conn,
        "SELECT id, tax_id, month, payee_id, due_on
         FROM finance.monthly_withholdings
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &MonthlyWithholdingRow| row.id,
        |row: MonthlyWithholdingRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.tax_id),
                CsvField::text(format_month(row.month)),
                CsvField::uuid(row.payee_id),
                CsvField::date(row.due_on),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(MONTHLY_WITHHOLDINGS).map_err(corrupt)
}

fn rate(
    kind: &str,
    value: i64,
) -> Result<(CommissionRateKind, CsvField<'static>), RepositoryError> {
    let kind: CommissionRateKind = kind.parse().map_err(corrupt)?;
    let field = match kind {
        CommissionRateKind::Percentage => CsvField::quantity(value, 2),
        CommissionRateKind::PerSack | CommissionRateKind::Fixed => CsvField::money(value),
    };
    Ok((kind, field))
}

#[derive(FromRow)]
struct BrokerageRow {
    id: Uuid,
    contract_id: Uuid,
    broker_id: Uuid,
    rate_kind: String,
    rate_value: i64,
    due_on: Option<NaiveDate>,
    ended_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    on_net: bool,
    leftover: Option<String>,
}

async fn brokerages(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Id do corretor",
        "Tipo de comissão",
        "Comissão",
        "Data de pagamento",
        "Encerrada em",
        "Criada em",
        "Percentual sobre",
        "O que faltava pagar",
    ]);
    each_row(
        conn,
        "SELECT id, contract_id, broker_id, rate_kind, rate_value, due_on, ended_at, created_at,
                on_net, leftover
         FROM finance.brokerages
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &BrokerageRow| row.id,
        |row: BrokerageRow| {
            let (kind, value) = rate(&row.rate_kind, row.rate_value)?;
            let leftover = match &row.leftover {
                Some(leftover) => labels::broker_leftover(leftover.parse().map_err(corrupt)?),
                None => "",
            };
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.contract_id),
                CsvField::uuid(row.broker_id),
                CsvField::text(labels::commission_rate_kind(kind)),
                value,
                row.due_on.map(CsvField::date).unwrap_or_default(),
                row.ended_at.map(CsvField::date_time).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                CsvField::text(match (row.rate_kind.as_str(), row.on_net) {
                    ("percentage", true) => "Valor líquido",
                    ("percentage", false) => "Valor bruto",
                    _ => "",
                }),
                CsvField::text(leftover),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(BROKERAGES).map_err(corrupt)
}

#[derive(FromRow)]
struct CommissionRow {
    id: Uuid,
    brokerage_id: Uuid,
    origin: String,
    origin_id: Option<Uuid>,
    earned_on: NaiveDate,
    rate_kind: String,
    rate_value: i64,
    value: Option<i64>,
    status: String,
    reversed_on: Option<NaiveDate>,
    reversal_reason: Option<String>,
}

async fn commissions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id da corretagem",
        "Origem",
        "Id da origem",
        "Ganha em",
        "Tipo de comissão",
        "Comissão",
        "Valor",
        "Situação",
        "Estornada em",
        "Motivo do estorno",
    ]);
    each_row(
        conn,
        "SELECT c.id, c.brokerage_id, c.origin, c.origin_id, c.earned_on, c.rate_kind,
                c.rate_value, c.value, c.status, r.reversed_on, r.reason AS reversal_reason
         FROM finance.commissions c
         LEFT JOIN finance.commission_reversals r
           ON r.commission_id = c.id AND r.company_id = c.company_id
         WHERE c.company_id = $1 AND c.id > $2
         ORDER BY c.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &CommissionRow| row.id,
        |row: CommissionRow| {
            let origin: CommissionOriginKind = row.origin.parse().map_err(corrupt)?;
            let status: CommissionStatus = row.status.parse().map_err(corrupt)?;
            let (kind, rate_value) = rate(&row.rate_kind, row.rate_value)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::uuid(row.brokerage_id),
                CsvField::text(labels::commission_origin(origin)),
                row.origin_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date(row.earned_on),
                CsvField::text(labels::commission_rate_kind(kind)),
                rate_value,
                row.value.map(CsvField::money).unwrap_or_default(),
                CsvField::text(labels::commission_status(status)),
                row.reversed_on.map(CsvField::date).unwrap_or_default(),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(COMMISSIONS).map_err(corrupt)
}

#[derive(FromRow)]
struct QualityItemRow {
    owner_id: Uuid,
    position: i16,
    name: String,
    limit_kind: String,
    max_value: Option<Decimal>,
    unit: Option<String>,
    allowed: Option<bool>,
    text: Option<String>,
}

#[derive(Clone, Copy)]
enum QualityTable {
    Standards,
    Contracts,
}

async fn quality_items(
    conn: &mut PgConnection,
    company_id: Uuid,
    table: QualityTable,
) -> Result<ExportEntry, RepositoryError> {
    let (owner, sql, path) = match table {
        QualityTable::Standards => (
            "Id do produto",
            "SELECT product_id AS owner_id, position, name, limit_kind, max_value, unit, allowed,
                    text
             FROM finance.quality_standard_items
             WHERE company_id = $1 AND (product_id, position) > ($2, $3)
             ORDER BY product_id, position
             LIMIT $4",
            QUALITY_STANDARDS,
        ),
        QualityTable::Contracts => (
            "Id do contrato",
            "SELECT contract_id AS owner_id, position, name, limit_kind, max_value, unit, allowed,
                    text
             FROM finance.contract_quality_items
             WHERE company_id = $1 AND (contract_id, position) > ($2, $3)
             ORDER BY contract_id, position
             LIMIT $4",
            CONTRACT_QUALITY_ITEMS,
        ),
    };
    let mut csv = CsvWriter::new([
        owner,
        "Posição",
        "Item",
        "Tipo",
        "Valor máximo",
        "Unidade",
        "Permitido",
        "Texto",
    ]);
    each_row(
        conn,
        sql,
        company_id,
        FIRST_LINE,
        |row: &QualityItemRow| (row.owner_id, row.position),
        |row: QualityItemRow| {
            let kind: QualityLimitKind = row.limit_kind.parse().map_err(corrupt)?;
            let unit = row
                .unit
                .as_deref()
                .map(str::parse::<QualityUnit>)
                .transpose()
                .map_err(corrupt)?;
            csv.row([
                CsvField::uuid(row.owner_id),
                CsvField::integer(i64::from(row.position)),
                CsvField::text(row.name),
                CsvField::text(labels::quality_limit_kind(kind)),
                row.max_value.map(CsvField::decimal).unwrap_or_default(),
                unit.map(|unit| CsvField::text(labels::quality_unit(unit)))
                    .unwrap_or_default(),
                row.allowed.map(CsvField::boolean).unwrap_or_default(),
                row.text.map(CsvField::text).unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(path).map_err(corrupt)
}

#[derive(FromRow)]
struct BarterPurchaseRow {
    input_purchase_id: Uuid,
    contract_id: Uuid,
    created_at: DateTime<Utc>,
}

async fn barter_purchases(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id do contrato", "Id da compra de insumos", "Criada em"]);
    each_row(
        conn,
        "SELECT input_purchase_id, contract_id, created_at
         FROM finance.barter_purchases
         WHERE company_id = $1 AND input_purchase_id > $2
         ORDER BY input_purchase_id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &BarterPurchaseRow| row.input_purchase_id,
        |row: BarterPurchaseRow| {
            csv.row([
                CsvField::uuid(row.contract_id),
                CsvField::uuid(row.input_purchase_id),
                CsvField::date_time(row.created_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(BARTER_PURCHASES).map_err(corrupt)
}

#[derive(FromRow)]
struct ContractBuyerRow {
    contract_id: Uuid,
    partner_id: Uuid,
    added_at: DateTime<Utc>,
}

async fn contract_buyers(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new(["Id do contrato", "Id do comprador", "Adicionado em"]);
    each_row(
        conn,
        "SELECT contract_id, partner_id, added_at
         FROM finance.contract_buyers
         WHERE company_id = $1 AND (contract_id, partner_id) > ($2, $3)
         ORDER BY contract_id, partner_id
         LIMIT $4",
        company_id,
        (Uuid::nil(), Uuid::nil()),
        |row: &ContractBuyerRow| (row.contract_id, row.partner_id),
        |row: ContractBuyerRow| {
            csv.row([
                CsvField::uuid(row.contract_id),
                CsvField::uuid(row.partner_id),
                CsvField::date_time(row.added_at),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(CONTRACT_BUYERS).map_err(corrupt)
}

#[derive(FromRow)]
struct PartnerContractRow {
    id: Uuid,
    number: String,
    seller_id: Uuid,
    buyer_id: Uuid,
    product_id: Uuid,
    harvest_id: Uuid,
    quantity: i64,
    price_per_sack: i64,
    delivery_from: NaiveDate,
    delivery_until: NaiveDate,
    notes: Option<String>,
    closed_at: Option<DateTime<Utc>>,
    closed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
    removed_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    created_by: Uuid,
}

async fn partner_contracts(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Número",
        "Id do vendedor",
        "Id do comprador",
        "Id do produto",
        "Id da safra",
        "Quantidade (kg)",
        "Preço por saca",
        "Entrega de",
        "Entrega até",
        "Observações",
        "Encerrado em",
        "Encerrado por",
        "Removido em",
        "Removido por",
        "Criado em",
        "Criado por",
    ]);
    each_row(
        conn,
        "SELECT id, number, seller_id, buyer_id, product_id, harvest_id, quantity, price_per_sack,
                delivery_from, delivery_until, notes, closed_at, closed_by, removed_at, removed_by,
                created_at, created_by
         FROM finance.partner_contracts
         WHERE company_id = $1 AND id > $2
         ORDER BY id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &PartnerContractRow| row.id,
        |row: PartnerContractRow| {
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.number),
                CsvField::uuid(row.seller_id),
                CsvField::uuid(row.buyer_id),
                CsvField::uuid(row.product_id),
                CsvField::uuid(row.harvest_id),
                kilograms(row.quantity),
                CsvField::money(row.price_per_sack),
                CsvField::date(row.delivery_from),
                CsvField::date(row.delivery_until),
                row.notes.map(CsvField::text).unwrap_or_default(),
                row.closed_at.map(CsvField::date_time).unwrap_or_default(),
                row.closed_by.map(CsvField::uuid).unwrap_or_default(),
                removal(row.removed_at),
                row.removed_by.map(CsvField::uuid).unwrap_or_default(),
                CsvField::date_time(row.created_at),
                CsvField::uuid(row.created_by),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(PARTNER_CONTRACTS).map_err(corrupt)
}

#[derive(FromRow)]
struct OffsetRow {
    id: Uuid,
    contract_id: Option<Uuid>,
    sale_id: Option<Uuid>,
    amount: i64,
    settled_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    purpose: String,
    reason: Option<String>,
    created_by: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversal_reason: Option<String>,
    reason_code: Option<String>,
    payable_id: Option<Uuid>,
    payable_description: Option<String>,
    payable_installment: Option<i16>,
    payable_created_by_kind: Option<String>,
    payable_created_by: Option<Uuid>,
    payable_created_at: Option<DateTime<Utc>>,
    receivable_id: Option<Uuid>,
    receivable_description: Option<String>,
    receivable_installment: Option<i16>,
}

async fn offsets(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do contrato",
        "Id da venda",
        "Valor",
        "Data",
        "Criada em",
        "Estornada em",
        "Finalidade",
        "Motivo",
        "Criada por",
        "Estornada por",
        "Motivo do estorno",
        "Código do motivo",
        "Id da conta a pagar",
        "Conta a pagar",
        "Parcela a pagar",
        "Id da conta a receber",
        "Conta a receber",
        "Parcela a receber",
        "Conta a pagar lançada por",
        "Conta a pagar lançada em",
    ]);
    each_row(
        conn,
        "SELECT o.id, o.contract_id, o.sale_id, o.amount, o.settled_on, o.created_at,
                o.deleted_at, o.purpose, o.reason, o.created_by, o.reversed_by,
                o.reversal_reason, o.reason_code,
                p.title_id AS payable_id, p.description AS payable_description,
                p.installment_number AS payable_installment,
                p.created_by_kind AS payable_created_by_kind,
                p.created_by AS payable_created_by, p.created_at AS payable_created_at,
                r.title_id AS receivable_id, r.description AS receivable_description,
                r.installment_number AS receivable_installment
         FROM finance.offsets o
         LEFT JOIN LATERAL (
           SELECT s.title_id, s.installment_number, t.description, t.created_by_kind,
                  t.created_by, t.created_at
           FROM finance.settlements s
           JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
           WHERE o.purpose = 'encontro' AND s.offset_id = o.id AND s.company_id = o.company_id
             AND t.kind = 'payable') p ON true
         LEFT JOIN LATERAL (
           SELECT s.title_id, s.installment_number, t.description
           FROM finance.settlements s
           JOIN finance.titles t ON t.id = s.title_id AND t.company_id = s.company_id
           WHERE o.purpose = 'encontro' AND s.offset_id = o.id AND s.company_id = o.company_id
             AND t.kind = 'receivable') r ON true
         WHERE o.company_id = $1 AND o.id > $2
         ORDER BY o.id
         LIMIT $3",
        company_id,
        Uuid::nil(),
        |row: &OffsetRow| row.id,
        |row: OffsetRow| {
            csv.row([
                CsvField::uuid(row.id),
                row.contract_id.map(CsvField::uuid).unwrap_or_default(),
                row.sale_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::money(row.amount),
                CsvField::date(row.settled_on),
                CsvField::date_time(row.created_at),
                removal(row.deleted_at),
                CsvField::text(ExportPurpose::parse(&row.purpose)?.label()),
                row.reason.map(CsvField::text).unwrap_or_default(),
                row.created_by.map(CsvField::uuid).unwrap_or_default(),
                row.reversed_by.map(CsvField::uuid).unwrap_or_default(),
                row.reversal_reason.map(CsvField::text).unwrap_or_default(),
                row.reason_code.map(CsvField::text).unwrap_or_default(),
                row.payable_id.map(CsvField::uuid).unwrap_or_default(),
                row.payable_description
                    .map(CsvField::text)
                    .unwrap_or_default(),
                row.payable_installment
                    .map(|number| CsvField::integer(i64::from(number)))
                    .unwrap_or_default(),
                row.receivable_id.map(CsvField::uuid).unwrap_or_default(),
                row.receivable_description
                    .map(CsvField::text)
                    .unwrap_or_default(),
                row.receivable_installment
                    .map(|number| CsvField::integer(i64::from(number)))
                    .unwrap_or_default(),
                match (
                    row.payable_id,
                    row.payable_created_by_kind.as_deref(),
                    row.payable_created_by,
                ) {
                    (None, ..) => CsvField::empty(),
                    (_, None, _) => CsvField::text("Autor desconhecido"),
                    (_, Some("system"), _) => CsvField::text("Sistema"),
                    (_, Some("integration"), _) => CsvField::text("Integração"),
                    (_, Some(_), user) => user.map(CsvField::uuid).unwrap_or_default(),
                },
                row.payable_created_at
                    .map(CsvField::date_time)
                    .unwrap_or_default(),
            ]);
            Ok(())
        },
    )
    .await?;
    csv.finish(OFFSETS).map_err(corrupt)
}

/// The files of a grain merchant.
#[cfg(test)]
pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    export_files(pool, company_id, false).await
}

#[cfg(test)]
mod tests;
