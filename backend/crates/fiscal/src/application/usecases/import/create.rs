use std::sync::Arc;

use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{ENTITY, ImportDeps, creator, limit};
use crate::application::repositories::traits::import_repository::CreateOutcome;
use crate::enterprise::entities::invoice_import::ImportBatch;

pub const MEMBER_LIMIT: &str = "Abra ou descarte um dos lotes em aberto.";
pub const COMPANY_LIMIT: &str =
    "Os lotes abertos por outras pessoas expiram em até 24 horas. Tente de novo mais tarde.";

pub struct CreateImportResponse {
    pub data: ImportBatch,
}

pub struct CreateImportUseCase {
    deps: Arc<ImportDeps>,
}

impl CreateImportUseCase {
    pub fn new(deps: Arc<ImportDeps>) -> Self {
        Self { deps }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<CreateImportResponse, UseCaseError> {
        let creator = creator(actor)?;
        let batch = ImportBatch::new(
            actor.company_id(),
            creator,
            actor.caller().assistant_connection_id(),
            Utc::now(),
        );
        let action = ActionPerformed::new(actor, "fiscal.invoice_import.create", ENTITY, batch.id)
            .after(json!({ "id": batch.id, "source": batch.source() }));
        match self.deps.imports.create(&batch, &action).await? {
            CreateOutcome::Created => Ok(CreateImportResponse { data: batch }),
            CreateOutcome::MemberLimit => Err(limit(MEMBER_LIMIT)),
            CreateOutcome::CompanyLimit => Err(limit(COMPANY_LIMIT)),
        }
    }
}
