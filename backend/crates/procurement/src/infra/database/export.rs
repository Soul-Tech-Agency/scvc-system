use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use super::purchase_request_repository::load_company;
use crate::enterprise::entities::purchase_request::PurchaseRequest;

const REQUESTS: &str = "compras_internas/pedidos_de_compra.csv";
const QUOTES: &str = "compras_internas/cotacoes.csv";
const SETTINGS: &str = "compras_internas/configuracoes.csv";

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let requests = load_company(&mut tx, company_id).await?;
    let files = vec![
        requests_file(&requests)?,
        quotes_file(&requests)?,
        settings_file(&mut tx, company_id).await?,
    ];
    tx.commit().await?;
    Ok(files)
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
