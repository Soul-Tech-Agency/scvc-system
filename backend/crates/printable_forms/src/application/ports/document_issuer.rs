use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::typeset::RenderPermit;
use uuid::Uuid;

use super::document_pages::{ImagesTurn, PagesFailure};
use crate::enterprise::value_objects::designed_tree::DocumentTree;

pub struct IssuePermit {
    pub(crate) permit: Option<RenderPermit>,
}

impl IssuePermit {
    pub fn held(permit: RenderPermit) -> Self {
        IssuePermit {
            permit: Some(permit),
        }
    }

    #[cfg(test)]
    pub fn fake() -> Self {
        IssuePermit { permit: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssuedPages {
    Pdf { pdf: Vec<u8>, page_count: usize },
    TooLong { page_count: usize },
}

#[async_trait]
pub trait DocumentIssuer: Send + Sync {
    async fn permit(&self, company_id: Uuid, turn: ImagesTurn)
    -> Result<IssuePermit, PagesFailure>;

    async fn render(
        &self,
        permit: IssuePermit,
        tree: &DocumentTree,
        number_text: &str,
        issued_form_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<IssuedPages, PagesFailure>;
}
