pub mod attach;
pub mod get_file;
pub mod list;
pub mod precheck;
pub mod remove;

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::storage::{FileStorage, OriginalName};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{authorize, quote_known};
use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::task_directory::TaskDirectory;
use crate::application::repositories::traits::purchase_request_repository::PurchaseRequestRepository;
use crate::application::repositories::traits::quote_file_repository::QuoteFileRepository;
use crate::enterprise::entities::purchase_request::PurchaseRequest;
use crate::enterprise::entities::quote_file::QuoteFile;

const PERSONAL_FIELDS: [&str; 1] = ["/original_name"];
pub const PRICES: &str = "quote:read";
const EDITS: &str = "quote:update";
/// Who sees the quote's price sees its files.
const SEES: [&str; 2] = ["purchase_request:read", PRICES];
const WORKS: [&str; 3] = ["purchase_request:read", PRICES, EDITS];

#[derive(Clone)]
pub struct QuoteFiles {
    pub requests: Arc<dyn PurchaseRequestRepository>,
    pub files: Arc<dyn QuoteFileRepository>,
    pub tasks: Arc<dyn TaskDirectory>,
    pub members: Arc<dyn MemberDirectory>,
}

impl QuoteFiles {
    async fn reach(
        &self,
        actor: &Actor,
        permissions: &[&'static str],
        request_id: Uuid,
        quote_id: Uuid,
    ) -> Result<PurchaseRequest, UseCaseError> {
        actor.caller().require_user()?;
        let found = self.requests.find(actor.company_id(), request_id).await?;
        let task_id = found.as_ref().and_then(PurchaseRequest::task_id);
        authorize(&*self.tasks, actor, permissions, task_id).await?;
        let request = found.ok_or(UseCaseError::NotFound("purchase_request"))?;
        quote_known(&request, Some(quote_id))?;
        Ok(request)
    }

    async fn works(&self, actor: &Actor, request: &PurchaseRequest) -> Result<bool, UseCaseError> {
        match authorize(&*self.tasks, actor, &WORKS, request.task_id()).await {
            Ok(_) => Ok(true),
            Err(UseCaseError::Forbidden(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn found(
        &self,
        actor: &Actor,
        quote_id: Uuid,
        id: Uuid,
    ) -> Result<QuoteFile, UseCaseError> {
        self.files
            .of_quote(actor.company_id(), quote_id)
            .await?
            .into_iter()
            .find(|file| file.id == id)
            .ok_or(UseCaseError::NotFound("file"))
    }

    async fn respond(
        &self,
        actor: &Actor,
        request: &PurchaseRequest,
        files: Vec<QuoteFile>,
    ) -> Result<QuoteFilesResponse, UseCaseError> {
        let works = self.works(actor, request).await?;
        let assistant = actor.caller().assistant_connection_id().is_some();
        let mut senders: Vec<Uuid> = files.iter().map(|file| file.uploaded_by).collect();
        senders.sort();
        senders.dedup();
        let names = if senders.is_empty() {
            HashMap::new()
        } else {
            self.members.names(&senders).await?
        };
        let data = files
            .into_iter()
            .map(|file| QuoteFileView {
                removable: works && may_remove(actor, request, &file),
                uploaded_by_name: names.get(&file.uploaded_by).cloned(),
                file,
            })
            .collect();
        Ok(QuoteFilesResponse {
            data,
            can_send: works && !assistant && request.check_not_canceled().is_ok(),
            assistant,
        })
    }
}

pub struct QuoteFileView {
    pub file: QuoteFile,
    pub uploaded_by_name: Option<String>,
    /// Whether the caller may remove it.
    pub removable: bool,
}

pub struct QuoteFilesResponse {
    pub data: Vec<QuoteFileView>,
    /// Whether the caller may send one, but for the limit.
    pub can_send: bool,
    /// The assistant gets only each file's name and size.
    pub assistant: bool,
}

/// With `quote:update`, any file; by the task's right, his own, until the store is chosen: from
/// then on the file supports the decision. The caller already works on the quote.
fn may_remove(actor: &Actor, request: &PurchaseRequest, file: &QuoteFile) -> bool {
    request.check_not_canceled().is_ok()
        && (actor.has(EDITS)
            || (request.check_open().is_ok() && actor.user_id() == Some(file.uploaded_by)))
}

pub fn file_state(file: &QuoteFile) -> Value {
    json!({
        "quote_id": file.quote_id,
        "kind": file.kind.as_str(),
        "content_type": file.content_type,
        "size_bytes": file.size_bytes,
        "sha256": file.sha256,
        "original_name": file.original_name.as_ref().map(OriginalName::as_str),
        "uploaded_by": file.uploaded_by,
        "uploaded_at": file.uploaded_at,
        "removed_by": null,
        "removed_at": null,
    })
}

pub async fn delete_objects(storage: &dyn FileStorage, file: &QuoteFile) {
    for key in std::iter::once(file.key()).chain(file.preview_key()) {
        if storage.delete(&key).await.is_err() {
            tracing::warn!(quote_file_id = %file.id, "could not delete the object of a quote's file");
        }
    }
}
