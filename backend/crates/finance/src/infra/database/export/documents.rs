//! The documents in the company export (ADR 0016 Decision 10, AC-30, AC-41): the files of
//! every document not purged (current at `financeiro/documentos/<tipo>/<file_name>`, prior
//! versions under `.../versoes/`), and three CSVs. Paths use only the system name.
use std::collections::{HashMap, HashSet};

use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::application::repositories::traits::document_repository::DocumentView;
use crate::enterprise::entities::document::{DocumentVersion, Fields, Satellite, file_name};
use crate::infra::database::corrupt;
use crate::infra::database::document_repository::{versions_in, views_in};

const DOCUMENTS_CSV: &str = "financeiro/documentos.csv";
const LINKS_CSV: &str = "financeiro/documentos_vinculos.csv";
const VERSIONS_CSV: &str = "financeiro/documentos_versoes.csv";
const FOLDER: &str = "financeiro/documentos";

pub struct ExportedDocuments {
    views: Vec<DocumentView>,
    versions: Vec<DocumentVersion>,
    duplicates: HashSet<Uuid>,
    paths: HashMap<Uuid, String>,
}

pub async fn documents(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportedDocuments, RepositoryError> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.documents WHERE company_id = $1 ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;
    let views = views_in(conn, company_id, &ids, &[]).await?;
    let versions = versions_in(conn, company_id, &ids).await?;
    let duplicates: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
        "SELECT v.document_id FROM finance.document_versions v
         JOIN finance.documents d ON d.id = v.document_id AND d.purged_at IS NULL
         WHERE v.company_id = $1 AND v.superseded_at IS NULL AND v.purged_at IS NULL
           AND EXISTS (
             SELECT 1 FROM finance.document_versions o
             JOIN finance.documents od ON od.id = o.document_id AND od.purged_at IS NULL
             WHERE o.company_id = $1 AND o.sha256 = v.sha256 AND o.document_id <> v.document_id
               AND o.superseded_at IS NULL AND o.purged_at IS NULL)
         UNION
         SELECT p.document_id FROM finance.document_payment_proofs p
         WHERE p.company_id = $1 AND p.transaction_id IS NOT NULL AND EXISTS (
           SELECT 1 FROM finance.document_payment_proofs o
           WHERE o.company_id = $1 AND o.transaction_id = p.transaction_id
             AND o.document_id <> p.document_id)",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let paths = paths(&views, &versions);
    Ok(ExportedDocuments {
        views,
        versions,
        duplicates,
        paths,
    })
}

/// One path per stored version of a document not purged; a name shared by two documents
/// takes the full version id (a UUIDv7's first characters are its creation time, alike for
/// documents made together).
fn paths(views: &[DocumentView], versions: &[DocumentVersion]) -> HashMap<Uuid, String> {
    let by_id: HashMap<Uuid, &DocumentView> = views
        .iter()
        .map(|view| (view.document.id(), view))
        .collect();
    let named: Vec<(Uuid, String)> = versions
        .iter()
        .filter(|version| version.purged_at.is_none())
        .filter_map(|version| {
            let view = by_id.get(&version.document_id)?;
            if view.document.is_purged() {
                return None;
            }
            let folder = view.document.doc_type().file_prefix();
            let name = file_name(&view.document, view.satellite.as_ref(), version);
            Some((
                version.id,
                if version.is_current() {
                    format!("{FOLDER}/{folder}/{name}")
                } else {
                    format!("{FOLDER}/{folder}/versoes/{name}")
                },
            ))
        })
        .collect();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, path) in &named {
        *counts.entry(path.to_lowercase()).or_default() += 1;
    }
    named
        .into_iter()
        .map(|(id, path)| {
            if counts.get(&path.to_lowercase()).copied().unwrap_or(0) > 1 {
                let (stem, extension) = path.rsplit_once('.').unwrap_or((path.as_str(), ""));
                (id, format!("{stem}-{id}.{extension}"))
            } else {
                (id, path)
            }
        })
        .collect()
}

fn text(value: Option<&str>) -> CsvField<'_> {
    value.map(CsvField::text).unwrap_or_default()
}

fn money(value: Option<i64>) -> CsvField<'static> {
    value.map(CsvField::money).unwrap_or_default()
}

fn date(value: Option<chrono::NaiveDate>) -> CsvField<'static> {
    value.map(CsvField::date).unwrap_or_default()
}

fn status(view: &DocumentView) -> &'static str {
    if view.document.is_purged() {
        "Eliminado"
    } else if view.is_visible() {
        "Visível"
    } else {
        "Retido após remoção"
    }
}

const FIELD_COLUMNS: usize = 20;

fn field_values(satellite: Option<&Satellite>) -> [CsvField<'_>; FIELD_COLUMNS] {
    let mut values: [CsvField<'_>; FIELD_COLUMNS] = Default::default();
    let Some(satellite) = satellite else {
        return values;
    };
    values[19] = CsvField::text(satellite.source.as_str());
    match &satellite.fields {
        Fields::Invoice(fields) => {
            values[0] = text(fields.access_key.as_ref().map(|key| key.as_str()));
            values[1] = text(fields.number.as_deref());
            values[2] = text(fields.series.as_deref());
            values[3] = text(fields.issuer_document.as_ref().map(|doc| doc.as_str()));
            values[4] = text(fields.issuer_name.as_deref());
            values[5] = text(fields.recipient_document.as_ref().map(|doc| doc.as_str()));
            values[6] = date(fields.issued_on);
            values[7] = money(fields.total);
            values[8] = text(fields.signature.map(|signature| signature.as_str()));
        }
        Fields::Boleto(fields) => {
            values[9] = text(fields.digitable_line.as_ref().map(|line| line.as_str()));
            values[10] = date(fields.due_on);
            values[11] = money(fields.amount);
            values[12] = text(fields.beneficiary_name.as_deref());
            values[13] = text(fields.beneficiary_document.as_ref().map(|doc| doc.as_str()));
        }
        Fields::PaymentProof(fields) => {
            values[14] = date(fields.paid_on);
            values[11] = money(fields.amount);
            values[15] = text(fields.bank.as_deref());
            values[16] = text(fields.transaction_id.as_ref().map(|id| id.as_str()));
        }
        Fields::Receipt(fields) => {
            values[6] = date(fields.issued_on);
            values[11] = money(fields.amount);
            values[17] = text(fields.establishment_name.as_deref());
            values[13] = text(
                fields
                    .establishment_document
                    .as_ref()
                    .map(|doc| doc.as_str()),
            );
            values[18] = text(fields.nfce_access_key.as_ref().map(|key| key.as_str()));
        }
    }
    values
}

pub fn csvs(exported: &ExportedDocuments) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut documents = CsvWriter::new([
        "Id",
        "Tipo",
        "Nome do arquivo",
        "Nome original",
        "Foto tirada em",
        "Descrição",
        "Situação",
        "Possível duplicidade",
        "Chave de acesso",
        "Número",
        "Série",
        "CPF/CNPJ do emitente",
        "Emitente",
        "CPF/CNPJ do destinatário",
        "Data de emissão",
        "Total",
        "Assinatura",
        "Linha digitável",
        "Vencimento",
        "Valor",
        "Beneficiário",
        "CPF/CNPJ do beneficiário ou estabelecimento",
        "Data do pagamento",
        "Banco",
        "Identificador da transação",
        "Estabelecimento",
        "Chave da NFC-e",
        "Origem dos campos",
        "Nota fiscal no sistema",
        "Criado por",
        "Criado em",
        "Eliminado em",
        "Caminho no arquivo",
        "Comprovante da devolução",
    ]);
    for view in &exported.views {
        let document = &view.document;
        let current = &view.current;
        let fields = field_values(view.satellite.as_ref());
        let [
            access_key,
            number,
            series,
            issuer_document,
            issuer_name,
            recipient_document,
            issued_on,
            total,
            signature,
            line,
            due_on,
            amount,
            beneficiary,
            party_document,
            paid_on,
            bank,
            transaction_id,
            establishment,
            nfce_key,
            source,
        ] = fields;
        documents.row([
            CsvField::uuid(document.id()),
            CsvField::text(document.doc_type().as_str()),
            CsvField::text(file_name(document, view.satellite.as_ref(), current)),
            text(current.original_name.as_ref().map(|name| name.as_str())),
            current
                .captured_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            text(document.description()),
            CsvField::text(status(view)),
            CsvField::boolean(exported.duplicates.contains(&document.id())),
            access_key,
            number,
            series,
            issuer_document,
            issuer_name,
            recipient_document,
            issued_on,
            total,
            signature,
            line,
            due_on,
            amount,
            beneficiary,
            party_document,
            paid_on,
            bank,
            transaction_id,
            establishment,
            nfce_key,
            source,
            view.satellite
                .as_ref()
                .and_then(Satellite::invoice)
                .and_then(|fields| fields.fiscal_invoice_id)
                .map(CsvField::uuid)
                .unwrap_or_default(),
            CsvField::uuid(document.created_by()),
            CsvField::date_time(document.created_at()),
            document
                .purged_at()
                .map(CsvField::date_time)
                .unwrap_or_default(),
            text(exported.paths.get(&current.id).map(String::as_str)),
            CsvField::boolean(document.is_refund()),
        ]);
    }
    let mut links = CsvWriter::new([
        "Id",
        "Id do documento",
        "Destino",
        "Id da conta",
        "Id da baixa",
        "Baixa estornada",
        "Vinculado por",
        "Vinculado em",
        "Desvinculado por",
        "Desvinculado em",
        "Id do pagamento da fatura",
    ]);
    for view in &exported.views {
        for link in &view.links {
            links.row([
                CsvField::uuid(link.link.id),
                CsvField::uuid(link.link.document_id),
                CsvField::text(match link.link.target.kind() {
                    crate::enterprise::value_objects::doc_type::TargetKind::Title => "Conta",
                    crate::enterprise::value_objects::doc_type::TargetKind::Settlement => "Baixa",
                    crate::enterprise::value_objects::doc_type::TargetKind::CardBillPayment => {
                        "Pagamento de fatura"
                    }
                }),
                link.title_id.map(CsvField::uuid).unwrap_or_default(),
                link.link
                    .target
                    .settlement_id()
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                CsvField::boolean(link.settlement_reversed),
                CsvField::uuid(link.link.linked_by),
                CsvField::date_time(link.link.linked_at),
                link.link
                    .unlinked_by
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
                link.link
                    .unlinked_at
                    .map(CsvField::date_time)
                    .unwrap_or_default(),
                link.link
                    .target
                    .card_bill_payment_id()
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
            ]);
        }
    }
    let mut versions = CsvWriter::new([
        "Id",
        "Id do documento",
        "Número",
        "Atual",
        "Tipo de arquivo",
        "Formato",
        "Tamanho em bytes",
        "SHA-256",
        "Nome original",
        "Foto tirada em",
        "Enviado por",
        "Enviado em",
        "Substituído em",
        "Eliminado em",
        "Caminho no arquivo",
    ]);
    for version in &exported.versions {
        versions.row([
            CsvField::uuid(version.id),
            CsvField::uuid(version.document_id),
            CsvField::integer(i64::from(version.number)),
            CsvField::boolean(version.is_current()),
            CsvField::text(version.media.as_str()),
            CsvField::text(version.media.mime()),
            CsvField::integer(version.size_bytes),
            CsvField::text(version.sha256.as_str()),
            text(version.original_name.as_ref().map(|name| name.as_str())),
            version
                .captured_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            CsvField::uuid(version.uploaded_by),
            CsvField::date_time(version.uploaded_at),
            version
                .superseded
                .map(|at| CsvField::date_time(at.superseded_at))
                .unwrap_or_default(),
            version
                .purged_at
                .map(CsvField::date_time)
                .unwrap_or_default(),
            text(exported.paths.get(&version.id).map(String::as_str)),
        ]);
    }
    Ok(vec![
        documents.finish(DOCUMENTS_CSV).map_err(corrupt)?,
        links.finish(LINKS_CSV).map_err(corrupt)?,
        versions.finish(VERSIONS_CSV).map_err(corrupt)?,
    ])
}

/// The stored files: `(path, key)` for every version not purged.
pub fn files(exported: &ExportedDocuments) -> Vec<(String, String)> {
    exported
        .versions
        .iter()
        .filter_map(|version| {
            exported
                .paths
                .get(&version.id)
                .map(|path| (path.clone(), version.key()))
        })
        .collect()
}
