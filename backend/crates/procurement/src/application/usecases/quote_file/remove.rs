use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{FileStorage, upload_member};
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{
    EDITS, PERSONAL_FIELDS, PRICES, QuoteFiles, WORKS, delete_objects, file_state, may_remove,
};
use crate::application::repositories::traits::quote_file_repository::Removal;

pub struct RemoveQuoteFileRequest {
    pub request_id: Uuid,
    pub quote_id: Uuid,
    pub file_id: Uuid,
}

pub struct RemoveQuoteFileUseCase {
    quotes: QuoteFiles,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveQuoteFileUseCase {
    pub fn new(quotes: QuoteFiles, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            quotes,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveQuoteFileRequest,
    ) -> Result<(), UseCaseError> {
        let removed_by = upload_member(actor)?;
        let purchase_request = self
            .quotes
            .reach(actor, &WORKS, request.request_id, request.quote_id)
            .await?;
        purchase_request.check_not_canceled()?;
        let file = self
            .quotes
            .found(actor, request.quote_id, request.file_id)
            .await?;
        if !may_remove(actor, &purchase_request, &file) {
            return Err(UseCaseError::Forbidden(EDITS));
        }
        let removal = Removal {
            removed_by,
            removed_at: now(),
        };
        let mut after = file_state(&file);
        after["original_name"] = Value::Null;
        after["removed_by"] = json!(removal.removed_by);
        after["removed_at"] = json!(removal.removed_at);
        let action = ActionPerformed::new(
            actor,
            "procurement.quote_file.remove",
            "quote_file",
            file.id,
        )
        .before(file_state(&file))
        .after(after)
        .personal_fields(PERSONAL_FIELDS)
        .read_permission(PRICES);
        if !self
            .quotes
            .files
            .mark_removed(&purchase_request, &file, removal, action)
            .await?
        {
            return Err(UseCaseError::NotFound("file"));
        }
        delete_objects(&*self.file_storage, &file).await;
        Ok(())
    }
}
