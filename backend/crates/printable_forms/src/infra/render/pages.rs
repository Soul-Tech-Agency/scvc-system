use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::document::{DocumentRenderer, IssueRender, RenderFailure, RenderWait};
use crate::application::ports::document_issuer::{DocumentIssuer, IssuePermit, IssuedPages};
use crate::application::ports::document_pages::{
    DocumentPages, ImagesTurn, PagesFailure, PreviewPages,
};
use crate::enterprise::value_objects::designed_tree::DocumentTree;

pub(super) fn failure(failure: RenderFailure) -> PagesFailure {
    match failure {
        RenderFailure::Busy => PagesFailure::Busy,
        RenderFailure::Failed { errors, line } => PagesFailure::Failed { errors, line },
    }
}

#[async_trait]
impl DocumentPages for DocumentRenderer {
    async fn preview(
        &self,
        company_id: Uuid,
        tree: &DocumentTree,
        turn: ImagesTurn,
    ) -> Result<PreviewPages, PagesFailure> {
        let permit = self
            .permit_in_turn(company_id, RenderWait::Preview, turn)
            .await
            .map_err(failure)?;
        let pages = DocumentRenderer::preview(self, permit, tree, "Nº ____")
            .await
            .map_err(failure)?;
        Ok(PreviewPages {
            pages: pages.pages,
            page_count: pages.page_count,
            page_starts: pages.page_starts,
            narrow_columns: pages.narrow_columns,
            tight_columns: pages.tight_columns,
        })
    }
}

#[async_trait]
impl DocumentIssuer for DocumentRenderer {
    async fn permit(
        &self,
        company_id: Uuid,
        turn: ImagesTurn,
    ) -> Result<IssuePermit, PagesFailure> {
        self.permit_in_turn(company_id, RenderWait::Issue, turn)
            .await
            .map(IssuePermit::held)
            .map_err(failure)
    }

    async fn render(
        &self,
        permit: IssuePermit,
        tree: &DocumentTree,
        number_text: &str,
        issued_form_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<IssuedPages, PagesFailure> {
        let Some(permit) = permit.permit else {
            return Err(PagesFailure::Busy);
        };
        match self
            .issue(permit, tree, number_text, issued_form_id, issued_at)
            .await
            .map_err(failure)?
        {
            IssueRender::Pdf { pdf, page_count } => Ok(IssuedPages::Pdf { pdf, page_count }),
            IssueRender::TooLong { page_count } => Ok(IssuedPages::TooLong { page_count }),
        }
    }
}
