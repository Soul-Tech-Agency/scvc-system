use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{UploadPrecheck, UploadPurpose, UploadTargetKey, upload_member};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::{QuoteFiles, WORKS};
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::{MAX_FILES, limit_reached};

pub const QUOTE_FILE: UploadPurpose = UploadPurpose::ProcurementQuoteFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QuoteFileTarget {
    request_id: Uuid,
    quote_id: Uuid,
}

/// The one place that builds the target's key: the precheck stores it and the route claims with it.
pub fn quote_file_key(request_id: Uuid, quote_id: Uuid) -> UploadTargetKey {
    let canonical = json!({ "quote_id": quote_id, "request_id": request_id }).to_string();
    UploadTargetKey(Sha256::digest(canonical).into())
}

/// Who sends a file to a quote: a member who sees its price and corrects it, by permission or as
/// the task's responsible, or who registered it and still has `quote:create`, in any status but
/// canceled.
pub(super) async fn sender(
    quotes: &QuoteFiles,
    actor: &Actor,
    request_id: Uuid,
    quote_id: Uuid,
) -> Result<(Uuid, PurchaseRequest), UseCaseError> {
    let user_id = upload_member(actor)?;
    let request = quotes.reach(actor, &WORKS, request_id, quote_id).await?;
    request.check_not_canceled()?;
    Ok((user_id, request))
}

/// What `POST .../quotes/{quote_id}/files` checks before the file, for an upload being opened.
pub struct QuoteFilePrecheck {
    quotes: QuoteFiles,
}

impl QuoteFilePrecheck {
    pub fn new(quotes: QuoteFiles) -> Self {
        Self { quotes }
    }
}

#[async_trait]
impl UploadPrecheck for QuoteFilePrecheck {
    async fn check(
        &self,
        actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let target = QuoteFileTarget::deserialize(target).map_err(|_| DomainError::Invalid {
            field: "target",
            message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo.".to_string(),
        })?;
        sender(&self.quotes, actor, target.request_id, target.quote_id).await?;
        QUOTE_FILE.check_declared_size(size_bytes)?;
        let files = self
            .quotes
            .files
            .of_quote(actor.company_id(), target.quote_id)
            .await?;
        if files.len() >= MAX_FILES {
            return Err(limit_reached().into());
        }
        Ok(quote_file_key(target.request_id, target.quote_id))
    }
}
