//! What a title and its settlements carry about their documents in `GET /titles` and
//! `GET /titles/{id}` (Decision 3 filters and indicators, Decision 9 restriction).
use std::collections::HashMap;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{hidden_partners, visibility};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::usecases::Repositories;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TitleDocumentsSummary {
    /// `Title::is_payroll()`.
    pub payroll: bool,
    /// The caller may not see some of this title's documents (no Folha): the count and the
    /// per-settlement blocks are withheld, the indicators stay (Decision 9).
    pub documents_restricted: bool,
    pub missing_receipt: bool,
    pub missing_invoice: bool,
    pub receipt_mismatch: bool,
    pub documents_count: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettlementBlock {
    pub documents_count: i64,
    pub receipt_missing: bool,
}

/// The indicators are computed over every document, Folha-restricted ones included; only
/// the count depends on the caller.
pub async fn title_summaries(
    repositories: &Repositories,
    partners: &dyn PartnerDirectory,
    actor: &Actor,
    title_ids: &[Uuid],
) -> Result<HashMap<Uuid, TitleDocumentsSummary>, UseCaseError> {
    if title_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let visibility = visibility(actor);
    let hidden_partners = hidden_partners(partners, actor).await?;
    Ok(repositories
        .documents
        .title_documents(
            actor.company_id(),
            title_ids,
            &hidden_partners,
            visibility.payroll,
        )
        .await?
        .into_iter()
        .map(|(id, found)| {
            let documents_restricted = !visibility.payroll && (found.payroll || found.restricted);
            let count = if visibility.settlements {
                found.documents
            } else {
                found.own_documents
            };
            (
                id,
                TitleDocumentsSummary {
                    payroll: found.payroll,
                    documents_restricted,
                    missing_receipt: found.missing_receipt,
                    missing_invoice: found.missing_invoice,
                    receipt_mismatch: found.receipt_mismatch,
                    documents_count: (!documents_restricted).then_some(count),
                },
            )
        })
        .collect())
}

/// The per-settlement block of `GET /titles/{id}`; `None` when the title's documents are
/// restricted for the caller or it lacks `settlement:read`.
pub async fn settlement_blocks(
    repositories: &Repositories,
    actor: &Actor,
    settlement_ids: &[Uuid],
    documents_restricted: bool,
) -> Result<HashMap<Uuid, Option<SettlementBlock>>, UseCaseError> {
    if settlement_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let hidden = documents_restricted || !visibility(actor).settlements;
    Ok(repositories
        .documents
        .settlement_documents(actor.company_id(), settlement_ids)
        .await?
        .into_iter()
        .map(|(id, found)| {
            (
                id,
                (!hidden).then_some(SettlementBlock {
                    documents_count: found.documents,
                    receipt_missing: found.receipt_missing,
                }),
            )
        })
        .collect())
}
