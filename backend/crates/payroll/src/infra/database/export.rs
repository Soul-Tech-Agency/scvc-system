use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;

const FOLDER: &str = "folha";
const RATE_DECIMALS: u8 = 2;
const FAP_DECIMALS: u8 = 4;
const REFERENCE_DECIMALS: u8 = 2;

const EMPLOYER_TYPES: &[(&str, &str)] = &[
    ("rural_individual", "Produtor rural pessoa física"),
    ("company", "Empresa"),
];
const TAX_REGIMES: &[(&str, &str)] = &[
    ("rural_individual", "Pessoa física (produtor rural)"),
    ("simples", "Simples Nacional"),
    ("lucro_presumido", "Lucro Presumido"),
    ("lucro_real", "Lucro Real"),
];
const FGTS_ROUNDINGS: &[(&str, &str)] = &[("truncate", "Truncar"), ("half_up", "Arredondar")];
const INSS_SUBSTITUTIONS: &[(&str, &str)] = &[("funrural", "Funrural")];
const THIRD_PARTIES: &[(&str, &str)] = &[
    ("salario_educacao", "Salário-educação"),
    ("incra", "INCRA"),
    ("senai", "SENAI"),
    ("sesi", "SESI"),
    ("senac", "SENAC"),
    ("sesc", "SESC"),
    ("sebrae", "SEBRAE"),
    ("senar", "SENAR"),
    ("sest", "SEST"),
    ("senat", "SENAT"),
    ("dpc", "DPC"),
    ("fundo_aeroviario", "Fundo Aeroviário"),
    ("other", "Outra"),
];
const NATURES: &[(&str, &str)] = &[
    ("earning", "Provento"),
    ("deduction", "Desconto"),
    ("informative", "Informativa"),
];
const MANAGEMENT_CATEGORIES: &[(&str, &str)] = &[
    ("salary", "Salário"),
    ("overtime", "Horas extras"),
    ("dsr", "DSR"),
    ("vacation", "Férias"),
    ("vacation_third", "1/3 de férias"),
    ("advance", "Adiantamento"),
    ("bonus", "Gratificação"),
    ("employee_inss", "INSS do funcionário"),
    ("irrf", "IRRF"),
    ("thirteenth", "13º salário"),
    ("termination", "Rescisão"),
    ("night_premium", "Adicional noturno"),
    (
        "hazard_premium",
        "Adicional de insalubridade ou periculosidade",
    ),
    ("commission", "Comissão"),
    ("other", "Outros"),
];
const COST_CENTER_KINDS: &[(&str, &str)] = &[
    ("machine", "Máquina"),
    ("silo", "Silo"),
    ("field", "Talhão"),
    ("administrative", "Administrativo"),
];
const REVENUE_COMPONENTS: &[(&str, &str)] = &[
    ("employer_inss", "INSS patronal"),
    ("rat", "RAT"),
    ("third_parties", "Terceiros"),
    ("employee_inss", "INSS do funcionário"),
    ("irrf", "IRRF"),
    ("fgts", "FGTS"),
    ("funrural_production", "Funrural sobre a produção"),
    ("funrural_withheld", "Funrural retido"),
    ("other_tax", "Outro tributo"),
];
const RUN_TYPES: &[(&str, &str)] = &[
    ("monthly", "Mensal"),
    ("vacation", "Férias"),
    ("thirteenth_first", "13º (1ª parcela)"),
    ("thirteenth_second", "13º (2ª parcela)"),
    ("termination", "Rescisão"),
    ("advance", "Adiantamento"),
];
const VERSION_KINDS: &[(&str, &str)] = &[("recorded", "Lançamento"), ("reversal", "Estorno")];
const SOURCES: &[(&str, &str)] = &[
    ("manual", "Manual"),
    ("file_import", "Importada"),
    ("accountant_layout", "Layout do contador"),
    ("pdf_extraction", "Extraída do PDF"),
];
const GUIDE_KINDS: &[(&str, &str)] = &[
    ("fgts_digital", "FGTS Digital"),
    ("dctfweb_darf", "DARF previdenciário (DCTFWeb)"),
    ("darf_irrf", "DARF do IRRF"),
    ("other", "Outra"),
];
const GUIDE_PERIODS: &[(&str, &str)] = &[("monthly", "Mensal"), ("thirteenth", "13º salário")];
const TITLE_ROLES: &[(&str, &str)] = &[
    ("personnel", "Pessoal"),
    ("funrural_production", "Funrural sobre a produção"),
    ("funrural_withheld", "Funrural retido"),
    ("other_tax", "Outro tributo"),
];
const ALLOCATION_SCOPES: &[(&str, &str)] = &[("default", "Padrão"), ("month", "Mês")];
const ALLOCATION_ORIGINS: &[(&str, &str)] = &[
    ("user", "Informado"),
    ("employee_field", "Padrão do cadastro"),
    ("fallback", "Rateio pendente"),
    ("work_log", "Apontamentos"),
    ("machine_hours", "Horas de máquina"),
];
const OPENING_KINDS: &[(&str, &str)] = &[
    ("vacation_due", "Férias vencidas"),
    ("vacation_proportional", "Férias proporcionais"),
    ("thirteenth_proportional", "13º proporcional"),
];
const IMPORT_FORMATS: &[(&str, &str)] = &[
    ("csv", "CSV"),
    ("xlsx", "XLSX"),
    ("accountant_layout", "Layout do contador"),
    ("pdf", "PDF"),
];
const IMPORT_STATUSES: &[(&str, &str)] = &[("validated", "Validada"), ("failed", "Com problemas")];
const DOCUMENT_PURPOSES: &[(&str, &str)] = &[
    ("accountant_report", "PDF do contador"),
    ("import_file", "Arquivo de importação"),
];

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let has_data: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM payroll.charge_profiles WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.rubrics WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.cost_centers WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.revenue_codes WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.documents WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.runs WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.guides WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.allocations WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.provision_openings WHERE company_id = $1)
             OR EXISTS (SELECT 1 FROM payroll.import_mappings WHERE company_id = $1)",
    )
    .bind(company_id)
    .fetch_one(&mut *tx)
    .await?;
    if !has_data {
        tx.commit().await?;
        return Ok(Vec::new());
    }
    let mut files = vec![
        charge_profiles(&mut tx, company_id).await?,
        charge_profile_third_parties(&mut tx, company_id).await?,
        rubrics(&mut tx, company_id).await?,
        cost_centers(&mut tx, company_id).await?,
        revenue_codes(&mut tx, company_id).await?,
        runs(&mut tx, company_id).await?,
        run_versions(&mut tx, company_id).await?,
        run_employees(&mut tx, company_id).await?,
        run_rubric_lines(&mut tx, company_id).await?,
        run_documents(&mut tx, company_id).await?,
        guides(&mut tx, company_id).await?,
        guide_lines(&mut tx, company_id).await?,
        guide_titles(&mut tx, company_id).await?,
        allocations(&mut tx, company_id).await?,
        allocation_shares(&mut tx, company_id).await?,
        provision_openings(&mut tx, company_id).await?,
        import_mappings(&mut tx, company_id).await?,
        imports(&mut tx, company_id).await?,
    ];
    files.extend(documents(&mut tx, company_id).await?);
    tx.commit().await?;
    Ok(files)
}

fn path(name: &str) -> String {
    format!("{FOLDER}/{name}")
}

fn finish<const N: usize>(csv: CsvWriter<N>, name: &str) -> Result<ExportEntry, RepositoryError> {
    csv.finish(path(name)).map_err(corrupt)
}

fn label(value: &str, labels: &[(&str, &'static str)]) -> CsvField<'static> {
    labels
        .iter()
        .find(|(stored, _)| *stored == value)
        .map_or_else(
            || CsvField::text(value.to_string()),
            |(_, label)| CsvField::text(*label),
        )
}

fn optional_label(value: Option<&str>, labels: &[(&str, &'static str)]) -> CsvField<'static> {
    value.map(|value| label(value, labels)).unwrap_or_default()
}

fn optional_uuid(value: Option<Uuid>) -> CsvField<'static> {
    value.map(CsvField::uuid).unwrap_or_default()
}

fn optional_time(value: Option<DateTime<Utc>>) -> CsvField<'static> {
    value.map(CsvField::date_time).unwrap_or_default()
}

fn optional_date(value: Option<NaiveDate>) -> CsvField<'static> {
    value.map(CsvField::date).unwrap_or_default()
}

fn optional_money(value: Option<i64>) -> CsvField<'static> {
    value.map(CsvField::money).unwrap_or_default()
}

fn optional_text(value: Option<String>) -> CsvField<'static> {
    value.map(CsvField::text).unwrap_or_default()
}

fn rate(value: i32) -> CsvField<'static> {
    CsvField::quantity(i64::from(value), RATE_DECIMALS)
}

fn competence(value: NaiveDate) -> CsvField<'static> {
    CsvField::text(value.format("%m/%Y").to_string())
}

#[derive(sqlx::FromRow)]
struct ChargeProfileRow {
    id: Uuid,
    valid_from: NaiveDate,
    employer_type: String,
    tax_regime: String,
    fpas: String,
    employer_inss_rate: i32,
    rat_rate: i32,
    fap_factor: i32,
    fgts_rate: i32,
    fgts_rounding: String,
    inss_substitution: Option<String>,
    pending_confirmation: bool,
    confirmed_at: Option<DateTime<Utc>>,
    confirmed_by: Option<Uuid>,
    notes: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
    superseded_by: Option<Uuid>,
}

async fn charge_profiles(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ChargeProfileRow> = sqlx::query_as(
        "SELECT id, valid_from, employer_type, tax_regime, fpas, employer_inss_rate, rat_rate,
                fap_factor, fgts_rate, fgts_rounding, inss_substitution, pending_confirmation,
                confirmed_at, confirmed_by, notes, created_by, created_at, superseded_at,
                superseded_by
         FROM payroll.charge_profiles WHERE company_id = $1 ORDER BY valid_from, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Vigente a partir de",
        "Tipo de empregador",
        "Regime tributário",
        "FPAS",
        "INSS patronal (%)",
        "RAT (%)",
        "FAP",
        "FGTS (%)",
        "Arredondamento do FGTS",
        "Substituição do INSS",
        "Aguardando confirmação",
        "Confirmado em",
        "Confirmado por",
        "Observações",
        "Criado por",
        "Criado em",
        "Substituído em",
        "Substituído por",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::date(row.valid_from),
            label(&row.employer_type, EMPLOYER_TYPES),
            label(&row.tax_regime, TAX_REGIMES),
            CsvField::text(row.fpas),
            rate(row.employer_inss_rate),
            rate(row.rat_rate),
            CsvField::quantity(i64::from(row.fap_factor), FAP_DECIMALS),
            rate(row.fgts_rate),
            label(&row.fgts_rounding, FGTS_ROUNDINGS),
            optional_label(row.inss_substitution.as_deref(), INSS_SUBSTITUTIONS),
            CsvField::boolean(row.pending_confirmation),
            optional_time(row.confirmed_at),
            optional_uuid(row.confirmed_by),
            optional_text(row.notes),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_time(row.superseded_at),
            optional_uuid(row.superseded_by),
        ]);
    }
    finish(csv, "perfis_encargos.csv")
}

async fn charge_profile_third_parties(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, String, i32)> = sqlx::query_as(
        "SELECT profile_id, entity, rate FROM payroll.charge_profile_third_parties
         WHERE company_id = $1 ORDER BY profile_id, entity",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id do perfil", "Entidade", "Alíquota (%)"]);
    for (profile_id, entity, value) in rows {
        csv.row([
            CsvField::uuid(profile_id),
            label(&entity, THIRD_PARTIES),
            rate(value),
        ]);
    }
    finish(csv, "perfis_encargos_terceiros.csv")
}

#[derive(sqlx::FromRow)]
struct RubricRow {
    id: Uuid,
    code: String,
    description: String,
    nature: String,
    in_inss_base: bool,
    in_fgts_base: bool,
    in_irrf_base: bool,
    management_category: String,
    in_provision_average: bool,
    active: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn rubrics(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RubricRow> = sqlx::query_as(
        "SELECT id, code, description, nature, in_inss_base, in_fgts_base, in_irrf_base,
                management_category, in_provision_average, active, created_at, deleted_at
         FROM payroll.rubrics WHERE company_id = $1 ORDER BY code, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Código",
        "Descrição",
        "Natureza",
        "Base do INSS",
        "Base do FGTS",
        "Base do IRRF",
        "Categoria de gestão",
        "Entra na média das provisões",
        "Ativa",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.code),
            CsvField::text(row.description),
            label(&row.nature, NATURES),
            CsvField::boolean(row.in_inss_base),
            CsvField::boolean(row.in_fgts_base),
            CsvField::boolean(row.in_irrf_base),
            label(&row.management_category, MANAGEMENT_CATEGORIES),
            CsvField::boolean(row.in_provision_average),
            CsvField::boolean(row.active),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    finish(csv, "rubricas.csv")
}

#[derive(sqlx::FromRow)]
struct CostCenterRow {
    id: Uuid,
    kind: String,
    name: String,
    field_id: Option<Uuid>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn cost_centers(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<CostCenterRow> = sqlx::query_as(
        "SELECT id, kind, name, field_id, created_at, deleted_at
         FROM payroll.cost_centers WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Tipo",
        "Nome",
        "Id do talhão",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            label(&row.kind, COST_CENTER_KINDS),
            CsvField::text(row.name),
            optional_uuid(row.field_id),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    finish(csv, "centros_custo.csv")
}

#[derive(sqlx::FromRow)]
struct RevenueCodeRow {
    id: Uuid,
    code: String,
    description: String,
    component: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn revenue_codes(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RevenueCodeRow> = sqlx::query_as(
        "SELECT id, code, description, component, created_at, deleted_at
         FROM payroll.revenue_codes WHERE company_id = $1 ORDER BY code, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Código",
        "Descrição",
        "Componente",
        "Criado em",
        "Removido em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.code),
            CsvField::text(row.description),
            label(&row.component, REVENUE_COMPONENTS),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    finish(csv, "codigos_receita.csv")
}

#[derive(sqlx::FromRow)]
struct RunRow {
    id: Uuid,
    competence: NaiveDate,
    run_type: String,
    label: Option<String>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn runs(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunRow> = sqlx::query_as(
        "SELECT id, competence, run_type, label, created_by, created_at
         FROM payroll.runs WHERE company_id = $1 ORDER BY competence, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Competência",
        "Tipo",
        "Nome",
        "Criada por",
        "Criada em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            competence(row.competence),
            label(&row.run_type, RUN_TYPES),
            optional_text(row.label),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
        ]);
    }
    finish(csv, "folhas.csv")
}

#[derive(sqlx::FromRow)]
struct RunVersionRow {
    id: Uuid,
    run_id: Uuid,
    number: i32,
    kind: String,
    source: String,
    import_id: Option<Uuid>,
    reported_earnings: Option<i64>,
    reported_deductions: Option<i64>,
    reported_net: Option<i64>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn run_versions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunVersionRow> = sqlx::query_as(
        "SELECT id, run_id, number, kind, source, import_id, reported_earnings,
                reported_deductions, reported_net, created_by, created_at
         FROM payroll.run_versions WHERE company_id = $1 ORDER BY run_id, number",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da folha",
        "Versão",
        "Tipo",
        "Origem",
        "Id da importação",
        "Proventos informados",
        "Descontos informados",
        "Líquido informado",
        "Lançada por",
        "Lançada em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.run_id),
            CsvField::integer(i64::from(row.number)),
            label(&row.kind, VERSION_KINDS),
            label(&row.source, SOURCES),
            optional_uuid(row.import_id),
            optional_money(row.reported_earnings),
            optional_money(row.reported_deductions),
            optional_money(row.reported_net),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
        ]);
    }
    finish(csv, "folha_versoes.csv")
}

#[derive(sqlx::FromRow)]
struct RunEmployeeRow {
    id: Uuid,
    run_version_id: Uuid,
    employee_id: Uuid,
    partner_id: Uuid,
    job_title: String,
    base_salary: i64,
    monthly_hours: i32,
    inss_base: i64,
    fgts_base: i64,
    fgts_amount: i64,
    irrf_base: i64,
}

async fn run_employees(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunEmployeeRow> = sqlx::query_as(
        "SELECT id, run_version_id, employee_id, partner_id, job_title, base_salary,
                monthly_hours, inss_base, fgts_base, fgts_amount, irrf_base
         FROM payroll.run_employees WHERE company_id = $1 ORDER BY run_version_id, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da versão",
        "Id do funcionário",
        "Id do parceiro",
        "Cargo",
        "Salário base",
        "Horas mensais",
        "Base do INSS",
        "Base do FGTS",
        "Valor do FGTS",
        "Base do IRRF",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.run_version_id),
            CsvField::uuid(row.employee_id),
            CsvField::uuid(row.partner_id),
            CsvField::text(row.job_title),
            CsvField::money(row.base_salary),
            CsvField::integer(i64::from(row.monthly_hours)),
            CsvField::money(row.inss_base),
            CsvField::money(row.fgts_base),
            CsvField::money(row.fgts_amount),
            CsvField::money(row.irrf_base),
        ]);
    }
    finish(csv, "folha_funcionarios.csv")
}

#[derive(sqlx::FromRow)]
struct RunRubricLineRow {
    id: Uuid,
    run_employee_id: Uuid,
    rubric_id: Uuid,
    nature: String,
    reference: Option<i64>,
    amount: i64,
    position: i16,
}

async fn run_rubric_lines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunRubricLineRow> = sqlx::query_as(
        "SELECT id, run_employee_id, rubric_id, nature, reference, amount, position
         FROM payroll.run_rubric_lines WHERE company_id = $1
         ORDER BY run_employee_id, position, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário na folha",
        "Id da rubrica",
        "Natureza",
        "Referência",
        "Valor",
        "Posição",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.run_employee_id),
            CsvField::uuid(row.rubric_id),
            label(&row.nature, NATURES),
            row.reference
                .map(|value| CsvField::quantity(value, REFERENCE_DECIMALS))
                .unwrap_or_default(),
            CsvField::money(row.amount),
            CsvField::integer(i64::from(row.position)),
        ]);
    }
    finish(csv, "folha_rubricas.csv")
}

#[derive(sqlx::FromRow)]
struct RunDocumentRow {
    id: Uuid,
    run_id: Uuid,
    document_id: Uuid,
    attached_by: Uuid,
    attached_at: DateTime<Utc>,
    detached_by: Option<Uuid>,
    detached_at: Option<DateTime<Utc>>,
}

async fn run_documents(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<RunDocumentRow> = sqlx::query_as(
        "SELECT id, run_id, document_id, attached_by, attached_at, detached_by, detached_at
         FROM payroll.run_documents WHERE company_id = $1 ORDER BY run_id, attached_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da folha",
        "Id do documento",
        "Anexado por",
        "Anexado em",
        "Desanexado por",
        "Desanexado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.run_id),
            CsvField::uuid(row.document_id),
            CsvField::uuid(row.attached_by),
            CsvField::date_time(row.attached_at),
            optional_uuid(row.detached_by),
            optional_time(row.detached_at),
        ]);
    }
    finish(csv, "folha_documentos.csv")
}

#[derive(sqlx::FromRow)]
struct GuideRow {
    id: Uuid,
    competence: NaiveDate,
    guide_kind: String,
    period: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

async fn guides(conn: &mut PgConnection, company_id: Uuid) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<GuideRow> = sqlx::query_as(
        "SELECT id, competence, guide_kind, period, created_by, created_at, removed_by, removed_at
         FROM payroll.guides WHERE company_id = $1 ORDER BY competence, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Competência",
        "Guia",
        "Período",
        "Criada por",
        "Criada em",
        "Removida por",
        "Removida em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            competence(row.competence),
            label(&row.guide_kind, GUIDE_KINDS),
            label(&row.period, GUIDE_PERIODS),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_uuid(row.removed_by),
            optional_time(row.removed_at),
        ]);
    }
    finish(csv, "guias_folha.csv")
}

#[derive(sqlx::FromRow)]
struct GuideLineRow {
    id: Uuid,
    guide_id: Uuid,
    revenue_code_id: Uuid,
    amount: i64,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

async fn guide_lines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<GuideLineRow> = sqlx::query_as(
        "SELECT id, guide_id, revenue_code_id, amount, created_by, created_at, superseded_at
         FROM payroll.guide_lines WHERE company_id = $1 ORDER BY guide_id, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da guia",
        "Id do código de receita",
        "Valor",
        "Informado por",
        "Informado em",
        "Substituído em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.guide_id),
            CsvField::uuid(row.revenue_code_id),
            CsvField::money(row.amount),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_time(row.superseded_at),
        ]);
    }
    finish(csv, "guias_folha_componentes.csv")
}

#[derive(sqlx::FromRow)]
struct GuideTitleRow {
    id: Uuid,
    guide_id: Uuid,
    title_id: Uuid,
    role: String,
    linked_by: Uuid,
    linked_at: DateTime<Utc>,
    unlinked_by: Option<Uuid>,
    unlinked_at: Option<DateTime<Utc>>,
}

async fn guide_titles(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<GuideTitleRow> = sqlx::query_as(
        "SELECT id, guide_id, title_id, role, linked_by, linked_at, unlinked_by, unlinked_at
         FROM payroll.guide_titles WHERE company_id = $1 ORDER BY guide_id, linked_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da guia",
        "Id do título",
        "Papel",
        "Vinculado por",
        "Vinculado em",
        "Desvinculado por",
        "Desvinculado em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.guide_id),
            CsvField::uuid(row.title_id),
            label(&row.role, TITLE_ROLES),
            CsvField::uuid(row.linked_by),
            CsvField::date_time(row.linked_at),
            optional_uuid(row.unlinked_by),
            optional_time(row.unlinked_at),
        ]);
    }
    finish(csv, "guias_folha_titulos.csv")
}

#[derive(sqlx::FromRow)]
struct AllocationRow {
    id: Uuid,
    employee_id: Uuid,
    scope: String,
    valid_from: NaiveDate,
    origin: String,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

async fn allocations(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<AllocationRow> = sqlx::query_as(
        "SELECT id, employee_id, scope, valid_from, origin, created_by, created_at, superseded_at
         FROM payroll.allocations WHERE company_id = $1
         ORDER BY employee_id, valid_from, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Abrangência",
        "A partir de",
        "Origem",
        "Criado por",
        "Criado em",
        "Substituído em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            label(&row.scope, ALLOCATION_SCOPES),
            competence(row.valid_from),
            label(&row.origin, ALLOCATION_ORIGINS),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_time(row.superseded_at),
        ]);
    }
    finish(csv, "rateios.csv")
}

async fn allocation_shares(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
        "SELECT allocation_id, cost_center_id, share FROM payroll.allocation_shares
         WHERE company_id = $1 ORDER BY allocation_id, cost_center_id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id do rateio", "Id do centro de custo", "Percentual (%)"]);
    for (allocation_id, cost_center_id, share) in rows {
        csv.row([
            CsvField::uuid(allocation_id),
            CsvField::uuid(cost_center_id),
            rate(share),
        ]);
    }
    finish(csv, "rateios_percentuais.csv")
}

#[derive(sqlx::FromRow)]
struct ProvisionOpeningRow {
    id: Uuid,
    employee_id: Uuid,
    kind: String,
    as_of: NaiveDate,
    amount: i64,
    document_id: Option<Uuid>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    superseded_at: Option<DateTime<Utc>>,
}

async fn provision_openings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ProvisionOpeningRow> = sqlx::query_as(
        "SELECT id, employee_id, kind, as_of, amount, document_id, created_by, created_at,
                superseded_at
         FROM payroll.provision_openings WHERE company_id = $1
         ORDER BY employee_id, as_of, created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id do funcionário",
        "Tipo",
        "Competência",
        "Valor",
        "Id do documento",
        "Informado por",
        "Informado em",
        "Substituído em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.employee_id),
            label(&row.kind, OPENING_KINDS),
            competence(row.as_of),
            CsvField::money(row.amount),
            optional_uuid(row.document_id),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            optional_time(row.superseded_at),
        ]);
    }
    finish(csv, "saldos_iniciais_provisoes.csv")
}

#[derive(sqlx::FromRow)]
struct ImportMappingRow {
    id: Uuid,
    name: String,
    columns: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn import_mappings(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ImportMappingRow> = sqlx::query_as(
        "SELECT id, name, columns::text AS columns, created_at, deleted_at
         FROM payroll.import_mappings WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new(["Id", "Nome", "Colunas", "Criado em", "Removido em"]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(row.columns),
            CsvField::date_time(row.created_at),
            optional_time(row.deleted_at),
        ]);
    }
    finish(csv, "modelos_importacao_folha.csv")
}

#[derive(sqlx::FromRow)]
struct ImportRow {
    id: Uuid,
    format: String,
    file_id: Uuid,
    mapping_id: Option<Uuid>,
    run_type: String,
    competence: NaiveDate,
    status: String,
    validated_at: DateTime<Utc>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
}

async fn imports(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ImportRow> = sqlx::query_as(
        "SELECT id, format, file_id, mapping_id, run_type, competence, status, validated_at,
                created_by, created_at
         FROM payroll.imports WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Formato",
        "Id do documento",
        "Id do modelo",
        "Tipo de folha",
        "Competência",
        "Situação",
        "Validada em",
        "Enviada por",
        "Enviada em",
    ]);
    for row in rows {
        csv.row([
            CsvField::uuid(row.id),
            label(&row.format, IMPORT_FORMATS),
            CsvField::uuid(row.file_id),
            optional_uuid(row.mapping_id),
            label(&row.run_type, RUN_TYPES),
            competence(row.competence),
            label(&row.status, IMPORT_STATUSES),
            CsvField::date_time(row.validated_at),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
        ]);
    }
    finish(csv, "importacoes_folha.csv")
}

#[derive(sqlx::FromRow)]
struct DocumentRow {
    id: Uuid,
    purpose: String,
    storage_key: String,
    media_type: String,
    size_bytes: i64,
    sha256: String,
    document_date: Option<NaiveDate>,
    uploaded_by: Uuid,
    uploaded_at: DateTime<Utc>,
    retain_until: NaiveDate,
    purged_at: Option<DateTime<Utc>>,
}

fn extension(media_type: &str) -> &'static str {
    match media_type {
        "application/pdf" => "pdf",
        "text/csv" => "csv",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        _ => "bin",
    }
}

async fn documents(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let rows: Vec<DocumentRow> = sqlx::query_as(
        "SELECT id, purpose, storage_key, media_type, size_bytes, sha256, document_date,
                uploaded_by, uploaded_at, retain_until, purged_at
         FROM payroll.documents WHERE company_id = $1 ORDER BY uploaded_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Finalidade",
        "Tipo do arquivo",
        "Tamanho (bytes)",
        "SHA-256",
        "Data do documento",
        "Enviado por",
        "Enviado em",
        "Guardar até",
        "Apagado em",
        "Arquivo",
    ]);
    let mut files = Vec::new();
    for row in rows {
        let file = row.purged_at.is_none().then(|| {
            path(&format!(
                "arquivos/{}.{}",
                row.id,
                extension(&row.media_type)
            ))
        });
        if let Some(file) = &file {
            files.push(
                ExportEntry::stored_checked(
                    file.clone(),
                    row.storage_key.clone(),
                    u64::try_from(row.size_bytes).unwrap_or_default(),
                    row.sha256.clone(),
                )
                .map_err(corrupt)?,
            );
        }
        csv.row([
            CsvField::uuid(row.id),
            label(&row.purpose, DOCUMENT_PURPOSES),
            CsvField::text(row.media_type),
            CsvField::integer(row.size_bytes),
            CsvField::text(row.sha256),
            optional_date(row.document_date),
            CsvField::uuid(row.uploaded_by),
            CsvField::date_time(row.uploaded_at),
            CsvField::date(row.retain_until),
            optional_time(row.purged_at),
            optional_text(file),
        ]);
    }
    let mut entries = vec![finish(csv, "documentos_folha.csv")?];
    entries.extend(files);
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use shared_kernel::export::ExportContent;

    use super::*;

    async fn cost_center(pool: &PgPool, company_id: Uuid, name: &str) {
        sqlx::query(
            "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
             VALUES ($1, $2, 'silo', $3, lower($3), 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn document(pool: &PgPool, company_id: Uuid, purged: bool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO payroll.documents (id, company_id, purpose, storage_key, media_type,
                                            size_bytes, sha256, uploaded_by, uploaded_at, purged_at)
             VALUES ($1, $2, 'accountant_report', 'payroll/' || $2::text || '/' || $1::text,
                     'application/pdf', 10, repeat('a', 64), $3, now(),
                     CASE WHEN $4 THEN now() END)",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(purged)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    fn text(entries: &[ExportEntry], path: &str) -> String {
        let entry = entries
            .iter()
            .find(|entry| entry.path() == path)
            .unwrap_or_else(|| panic!("{path} missing"));
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn hands_nothing_for_a_company_without_payroll_records(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();

        assert!(
            export_company(&pool, Uuid::now_v7())
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn hands_only_the_company_rows_in_folha_and_the_files_not_purged(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let company_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        cost_center(&pool, company_id, "Silo Nosso").await;
        cost_center(&pool, other, "Silo Alheio").await;
        let kept = document(&pool, company_id, false).await;
        let purged = document(&pool, company_id, true).await;
        document(&pool, other, false).await;

        let entries = export_company(&pool, company_id).await.unwrap();

        assert!(
            entries
                .iter()
                .all(|entry| entry.path().starts_with("folha/"))
        );
        let centers = text(&entries, "folha/centros_custo.csv");
        assert!(centers.contains("Silo Nosso") && centers.contains("Silo"));
        assert!(!centers.contains("Silo Alheio"));
        for name in [
            "perfis_encargos.csv",
            "perfis_encargos_terceiros.csv",
            "rubricas.csv",
            "codigos_receita.csv",
            "folhas.csv",
            "folha_versoes.csv",
            "folha_funcionarios.csv",
            "folha_rubricas.csv",
            "folha_documentos.csv",
            "guias_folha.csv",
            "guias_folha_componentes.csv",
            "guias_folha_titulos.csv",
            "rateios.csv",
            "rateios_percentuais.csv",
            "saldos_iniciais_provisoes.csv",
            "modelos_importacao_folha.csv",
            "importacoes_folha.csv",
        ] {
            text(&entries, &format!("folha/{name}"));
        }
        let documents = text(&entries, "folha/documentos_folha.csv");
        assert!(documents.contains(&kept.to_string()) && documents.contains(&purged.to_string()));
        assert!(documents.contains(&format!("folha/arquivos/{kept}.pdf")));
        assert!(!documents.contains(&format!("folha/arquivos/{purged}.pdf")));
        let stored: Vec<_> = entries
            .iter()
            .filter_map(|entry| match entry.content() {
                ExportContent::Stored { key } => Some((entry.path().to_string(), key.clone())),
                ExportContent::Bytes(_) => None,
            })
            .collect();
        assert_eq!(
            stored,
            [(
                format!("folha/arquivos/{kept}.pdf"),
                format!("payroll/{company_id}/{kept}")
            )]
        );
    }
}
