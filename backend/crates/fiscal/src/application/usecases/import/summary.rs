use std::sync::Arc;

use shared_kernel::export::{CsvField, CsvWriter};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::view::{enrich, row_json};
use super::{ImportDeps, company_documents, own_batch};
use crate::enterprise::value_objects::import::ImportStatus;

pub struct ImportSummaryUseCase {
    deps: Arc<ImportDeps>,
}

fn status_label(status: &str) -> &'static str {
    match status {
        "imported" => "Importada",
        "restored" => "Restaurada",
        "upgraded" => "Atualizada pelo XML",
        "already_imported" => "Já importada",
        "refused" => "Recusada",
        "skipped" => "Não importada",
        "analysed" => "Não confirmada",
        _ => "Não confirmada",
    }
}

impl ImportSummaryUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(&self, actor: &Actor, id: Uuid) -> Result<(String, Vec<u8>), UseCaseError> {
        let batch = own_batch(&self.deps, actor, id).await?;
        let rows: Vec<_> = self
            .deps
            .imports
            .rows(actor.company_id(), batch.id)
            .await?
            .into_iter()
            .filter(|row| row.counts_as_file())
            .collect();
        let documents = company_documents(&self.deps, actor.company_id()).await?;
        let enrichment = enrich(&self.deps, actor, &rows, &documents).await?;
        let mut csv = CsvWriter::new([
            "Arquivo",
            "Nome original do arquivo",
            "Tipo",
            "Situação",
            "Resultado",
            "Chave de acesso",
            "Número",
            "Emitente",
            "Valor",
            "Nota",
        ]);
        for row in &rows {
            let shown = row_json(row, &enrichment, &documents);
            let text = |path: &str| {
                shown
                    .pointer(path)
                    .and_then(|value| value.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            csv.row([
                CsvField::uuid(row.id),
                CsvField::text(row.original_name.clone().unwrap_or_default()),
                CsvField::text(row.media.as_str().to_uppercase()),
                CsvField::text(if batch.status == ImportStatus::Confirmed {
                    status_label(row.status.as_str())
                } else {
                    "Não confirmada"
                }),
                CsvField::text(text("/message")),
                CsvField::text(text("/access_key")),
                CsvField::text(text("/note/number")),
                CsvField::text(text("/note/issuer/name")),
                match row.analysis.note.as_ref().map(|note| note.total) {
                    Some(total) => CsvField::money(total),
                    None => CsvField::empty(),
                },
                match row.invoice_id {
                    Some(invoice_id) => CsvField::uuid(invoice_id),
                    None => CsvField::empty(),
                },
            ]);
        }
        let name = format!("importacao-{}.csv", batch.id);
        let (_, bytes) = csv.finish(name.clone())?.into_parts();
        Ok((name, bytes))
    }
}
