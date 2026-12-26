use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::application::ports::document_issuer::{DocumentIssuer, IssuePermit, IssuedPages};
use crate::application::ports::document_pages::{ImagesTurn, PagesFailure};
use crate::enterprise::value_objects::designed_tree::DocumentTree;

#[derive(Debug, Default)]
pub struct FakeDocumentIssuer {
    pub page_count: Mutex<Option<usize>>,
    pub busy: Mutex<bool>,
    pub rendered: Mutex<Vec<(DocumentTree, String)>>,
}

impl FakeDocumentIssuer {
    pub fn with_pages(page_count: usize) -> Self {
        let issuer = FakeDocumentIssuer::default();
        *issuer.page_count.lock().unwrap() = Some(page_count);
        issuer
    }

    pub fn busy() -> Self {
        let issuer = FakeDocumentIssuer::default();
        *issuer.busy.lock().unwrap() = true;
        issuer
    }

    pub fn rendered(&self) -> Vec<(DocumentTree, String)> {
        self.rendered.lock().unwrap().clone()
    }
}

#[async_trait]
impl DocumentIssuer for FakeDocumentIssuer {
    async fn permit(
        &self,
        _company_id: Uuid,
        _turn: ImagesTurn,
    ) -> Result<IssuePermit, PagesFailure> {
        if *self.busy.lock().unwrap() {
            return Err(PagesFailure::Busy);
        }
        Ok(IssuePermit::fake())
    }

    async fn render(
        &self,
        _permit: IssuePermit,
        tree: &DocumentTree,
        number_text: &str,
        issued_form_id: Uuid,
        _issued_at: DateTime<Utc>,
    ) -> Result<IssuedPages, PagesFailure> {
        self.rendered
            .lock()
            .unwrap()
            .push((tree.clone(), number_text.to_string()));
        let page_count = self.page_count.lock().unwrap().unwrap_or(1);
        if page_count > 10 {
            return Ok(IssuedPages::TooLong { page_count });
        }
        Ok(IssuedPages::Pdf {
            pdf: format!("%PDF {issued_form_id}").into_bytes(),
            page_count,
        })
    }
}
