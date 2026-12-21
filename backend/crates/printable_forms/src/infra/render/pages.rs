use async_trait::async_trait;
use uuid::Uuid;

use super::document::{DocumentRenderer, RenderFailure, RenderWait};
use crate::application::ports::document_pages::{DocumentPages, PagesFailure, PreviewPages};
use crate::enterprise::value_objects::render_tree::RenderTree;

fn failure(failure: RenderFailure) -> PagesFailure {
    match failure {
        RenderFailure::Busy => PagesFailure::Busy,
        RenderFailure::Failed => PagesFailure::Failed {
            errors: None,
            line: None,
        },
    }
}

#[async_trait]
impl DocumentPages for DocumentRenderer {
    async fn preview(
        &self,
        company_id: Uuid,
        tree: &RenderTree,
    ) -> Result<PreviewPages, PagesFailure> {
        let permit = self
            .permit(company_id, RenderWait::Preview)
            .await
            .map_err(failure)?;
        let pages = DocumentRenderer::preview(self, permit, tree, "Nº ____")
            .await
            .map_err(failure)?;
        Ok(PreviewPages {
            pages: pages.pages,
            page_count: pages.page_count,
        })
    }
}
