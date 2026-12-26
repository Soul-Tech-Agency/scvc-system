use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::purchase_request_repository::load_company;
use super::quote_file_repository::QuoteFileRow;
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;

const REQUESTS: &str = "compras_internas/pedidos_de_compra.csv";
const QUOTES: &str = "compras_internas/cotacoes.csv";
const SETTINGS: &str = "compras_internas/configuracoes.csv";
const FILES: &str = "compras_internas/arquivos.csv";
const FILES_FOLDER: &str = "compras_internas/arquivos";
const TABLES_PAGE: u32 = 1;
const FILES_PER_PAGE: usize = 100;

/// Page 1 has the tables; the files not removed follow, 100 per page, in the order of their paths.
pub async fn export_company_page(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let Some(files_page) = page.checked_sub(TABLES_PAGE) else {
        return Err(corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        }));
    };
    let Some(files_page) = files_page.checked_sub(1) else {
        return tables(pool, company_id).await;
    };
    let mut conn = pool.acquire().await?;
    let rows = file_rows(&mut conn, company_id).await?;
    let mut stored = stored(&rows);
    stored.sort();
    let start = usize::try_from(files_page)
        .unwrap_or(usize::MAX)
        .saturating_mul(FILES_PER_PAGE);
    let entries = stored
        .iter()
        .skip(start)
        .take(FILES_PER_PAGE)
        .map(|(path, key)| ExportEntry::stored(path.as_str(), key.as_str()).map_err(corrupt))
        .collect::<Result<_, _>>()?;
    Ok((entries, stored.len() > start.saturating_add(FILES_PER_PAGE)))
}

async fn tables(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let requests = load_company(&mut tx, company_id).await?;
    let rows = file_rows(&mut tx, company_id).await?;
    let files = vec![
        requests_file(&requests)?,
        quotes_file(&requests)?,
        settings_file(&mut tx, company_id).await?,
        files_file(&rows)?,
    ];
    tx.commit().await?;
    Ok((files, !stored(&rows).is_empty()))
}

struct FileRow {
    file: QuoteFile,
    request_id: Uuid,
    number: String,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct StoredFileRow {
    #[sqlx(flatten)]
    file: QuoteFileRow,
    request_id: Uuid,
    year: i32,
    sequence: i32,
    removed_by: Option<Uuid>,
    removed_at: Option<DateTime<Utc>>,
}

async fn file_rows(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<Vec<FileRow>, RepositoryError> {
    let rows: Vec<StoredFileRow> = sqlx::query_as(
        "SELECT f.id, f.company_id, f.quote_id, f.kind, f.content_type, f.size_bytes, f.sha256,
                f.original_name, f.uploaded_by, f.uploaded_at, f.removed_by, f.removed_at,
                q.request_id, r.year, r.sequence
         FROM procurement.quote_files f
         JOIN procurement.quotes q ON q.id = f.quote_id
         JOIN procurement.purchase_requests r ON r.id = q.request_id
         WHERE f.company_id = $1
         ORDER BY r.year, r.sequence, f.uploaded_at, f.id",
    )
    .bind(company_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(FileRow {
                file: row.file.into_file()?,
                request_id: row.request_id,
                number: format!("{:03}/{}", row.sequence, row.year),
                removed_by: row.removed_by,
                removed_at: row.removed_at,
            })
        })
        .collect()
}

/// `compras_internas/arquivos/pedido-<number>-<year>/<n>.<ext>`: the name the file had is only in
/// the CSV. The removed ones keep their numbers, so removing one between two pages moves no other.
fn paths(rows: &[FileRow]) -> HashMap<Uuid, String> {
    let mut counts: HashMap<Uuid, usize> = HashMap::new();
    rows.iter()
        .filter_map(|row| {
            let count = counts.entry(row.request_id).or_default();
            *count += 1;
            if row.removed_at.is_some() {
                return None;
            }
            let folder = row.number.replace('/', "-");
            let path = format!(
                "{FILES_FOLDER}/pedido-{folder}/{count}.{}",
                row.file.extension()
            );
            Some((row.file.id, path))
        })
        .collect()
}

fn stored(rows: &[FileRow]) -> Vec<(String, String)> {
    let mut paths = paths(rows);
    rows.iter()
        .filter_map(|row| {
            paths
                .remove(&row.file.id)
                .map(|path| (path, row.file.key()))
        })
        .collect()
}

fn files_file(rows: &[FileRow]) -> Result<ExportEntry, RepositoryError> {
    let paths = paths(rows);
    let mut csv = CsvWriter::new([
        "Id",
        "Id da cotação",
        "Id do pedido",
        "Número do pedido",
        "Tipo",
        "Nome",
        "Formato",
        "Tamanho em bytes",
        "Enviado por",
        "Enviado em",
        "Removido por",
        "Removido em",
        "Caminho no arquivo",
    ]);
    for row in rows {
        let file = &row.file;
        csv.row([
            CsvField::uuid(file.id),
            CsvField::uuid(file.quote_id),
            CsvField::uuid(row.request_id),
            CsvField::text(row.number.as_str()),
            CsvField::text(file.kind.label()),
            file.original_name
                .as_ref()
                .map(|name| CsvField::text(name.as_str()))
                .unwrap_or_default(),
            CsvField::text(file.extension().to_uppercase()),
            CsvField::integer(file.size_bytes),
            CsvField::uuid(file.uploaded_by),
            CsvField::date_time(file.uploaded_at),
            row.removed_by.map(CsvField::uuid).unwrap_or_default(),
            row.removed_at.map(CsvField::date_time).unwrap_or_default(),
            paths
                .get(&file.id)
                .map(|path| CsvField::text(path.as_str()))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(FILES).map_err(corrupt)
}

fn requests_file(requests: &[PurchaseRequest]) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Número",
        "Data do pedido",
        "Item",
        "Id do produto",
        "Quantidade",
        "Unidade",
        "Situação",
        "Solicitado por",
        "Observações",
        "Id da cotação escolhida",
        "Loja escolhida",
        "Valor escolhido",
        "Motivo da escolha",
        "Decisão da aprovação",
        "Loja da aprovação",
        "Valor da aprovação",
        "Observação da aprovação",
        "Id do aprovador",
        "Data da decisão",
        "Comprado em",
        "Comprado por",
        "Motivo do cancelamento",
        "Cancelado em",
        "Origem da despesa",
        "Id da despesa",
        "Valor da despesa",
        "Situação da despesa",
        "Id da cotação marcada como escolhida",
        "Motivo da escolha na tarefa",
        "Id de quem escolheu",
        "Escolhida em",
        "Id da tarefa",
    ]);
    for request in requests {
        let choice = request.choice();
        let approval = request.approval();
        let bought = request.bought();
        let cancellation = request.cancellation();
        let expense = request.expense();
        let mark = request.mark();
        csv.row([
            CsvField::uuid(request.id()),
            CsvField::text(request.number().to_string()),
            CsvField::date(request.requested_on()),
            CsvField::text(request.item()),
            request.product_id().map(CsvField::uuid).unwrap_or_default(),
            CsvField::decimal(request.quantity().value()),
            CsvField::text(request.unit().label()),
            CsvField::text(request.status().label()),
            CsvField::text(request.requested_by()),
            request.notes().map(CsvField::text).unwrap_or_default(),
            choice
                .and_then(|choice| choice.quote_id())
                .map(CsvField::uuid)
                .unwrap_or_default(),
            choice
                .map(|choice| CsvField::text(choice.store_name()))
                .unwrap_or_default(),
            choice
                .map(|choice| CsvField::money(choice.amount()))
                .unwrap_or_default(),
            choice
                .and_then(|choice| choice.reason())
                .map(CsvField::text)
                .unwrap_or_default(),
            approval
                .map(|approval| CsvField::text(approval.decision().label()))
                .unwrap_or_default(),
            approval
                .map(|approval| CsvField::text(approval.store_name()))
                .unwrap_or_default(),
            approval
                .map(|approval| CsvField::money(approval.amount()))
                .unwrap_or_default(),
            approval
                .and_then(|approval| approval.note())
                .map(CsvField::text)
                .unwrap_or_default(),
            approval
                .map(|approval| CsvField::uuid(approval.decided_by()))
                .unwrap_or_default(),
            approval
                .map(|approval| CsvField::date_time(approval.decided_at()))
                .unwrap_or_default(),
            bought
                .map(|bought| CsvField::date(bought.bought_on()))
                .unwrap_or_default(),
            bought
                .map(|bought| CsvField::text(bought.bought_by()))
                .unwrap_or_default(),
            cancellation
                .map(|cancellation| CsvField::text(cancellation.reason()))
                .unwrap_or_default(),
            cancellation
                .map(|cancellation| CsvField::date_time(cancellation.canceled_at()))
                .unwrap_or_default(),
            expense
                .map(|expense| CsvField::text(expense.origin().label()))
                .unwrap_or_default(),
            expense
                .map(|expense| CsvField::uuid(expense.origin_id()))
                .unwrap_or_default(),
            expense
                .map(|expense| CsvField::money(expense.amount()))
                .unwrap_or_default(),
            expense
                .map(|expense| {
                    CsvField::text(if expense.recorded() {
                        "Lançada"
                    } else {
                        "Desfeita"
                    })
                })
                .unwrap_or_default(),
            mark.map(|mark| CsvField::uuid(mark.quote_id()))
                .unwrap_or_default(),
            mark.and_then(|mark| mark.reason())
                .map(CsvField::text)
                .unwrap_or_default(),
            mark.and_then(|mark| mark.marked_by())
                .map(CsvField::uuid)
                .unwrap_or_default(),
            mark.map(|mark| CsvField::date_time(mark.marked_at()))
                .unwrap_or_default(),
            request.task_id().map(CsvField::uuid).unwrap_or_default(),
        ]);
    }
    csv.finish(REQUESTS).map_err(corrupt)
}

fn quotes_file(requests: &[PurchaseRequest]) -> Result<ExportEntry, RepositoryError> {
    let mut csv = CsvWriter::new([
        "Id",
        "Id do pedido",
        "Loja",
        "Preço unitário do produto",
        "Preço unitário do serviço",
        "Total",
        "Produto ou modelo",
        "Quantidade nesta loja",
        "Frete",
        "Link",
        "Anotação",
    ]);
    for request in requests {
        for (quote, total) in request.quote_totals() {
            csv.row([
                CsvField::uuid(quote.id()),
                CsvField::uuid(request.id()),
                CsvField::text(quote.store_name()),
                CsvField::money(quote.product_unit_price()),
                CsvField::money(quote.service_unit_price()),
                CsvField::money(total),
                quote.model().map(CsvField::text).unwrap_or_default(),
                quote
                    .quantity()
                    .map(|quantity| CsvField::decimal(quantity.value()))
                    .unwrap_or_default(),
                CsvField::money(quote.freight()),
                quote.link().map(CsvField::text).unwrap_or_default(),
                quote.notes().map(CsvField::text).unwrap_or_default(),
            ]);
        }
    }
    csv.finish(QUOTES).map_err(corrupt)
}

async fn settings_file(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let approval_required: Option<bool> = sqlx::query_scalar(
        "SELECT approval_required FROM procurement.settings WHERE company_id = $1",
    )
    .bind(company_id)
    .fetch_optional(&mut *conn)
    .await?;
    let mut csv = CsvWriter::new(["Exige aprovação"]);
    csv.row([CsvField::boolean(approval_required.unwrap_or(false))]);
    csv.finish(SETTINGS).map_err(corrupt)
}
