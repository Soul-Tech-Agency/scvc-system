use async_trait::async_trait;
use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::typeset::{PdfMeta, Typesetter};
use uuid::Uuid;

use super::document::{DocumentRenderer, IssueRender, RenderFailure, RenderWait, document_job};
use super::pages::failure;
use crate::application::ports::check_renderer::{CheckRenderer, CheckedPages};
use crate::application::ports::document_pages::{DocumentPages, ImagesTurn, PagesFailure};
use crate::enterprise::format::document_number;
use crate::enterprise::value_objects::designed_tree::DocumentTree;

pub struct TypesetCheckRenderer {
    typesetter: Typesetter,
    renderer: DocumentRenderer,
}

impl TypesetCheckRenderer {
    pub fn new(typesetter: Typesetter) -> Self {
        Self {
            renderer: DocumentRenderer::new(typesetter.clone()),
            typesetter,
        }
    }
}

#[async_trait]
impl CheckRenderer for TypesetCheckRenderer {
    async fn render(
        &self,
        tree: &DocumentTree,
        number: i64,
        document_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<CheckedPages, PagesFailure> {
        let preview =
            DocumentPages::preview(&self.renderer, Uuid::nil(), tree, ImagesTurn::default())
                .await?;
        let permit = self
            .renderer
            .permit(Uuid::nil(), RenderWait::Issue)
            .await
            .map_err(failure)?;
        let mut job = document_job(tree, &document_number(Some(number)), false);
        job.pdf = Some(PdfMeta {
            ident: document_id.to_string(),
            timestamp: issued_at.with_timezone(&Sao_Paulo).fixed_offset(),
        });
        let rendered = self
            .typesetter
            .render(permit, job)
            .await
            .map_err(|error| failure(RenderFailure::from(error)))?;
        let Some(pdf) = rendered.pdf else {
            return Err(PagesFailure::Failed {
                errors: None,
                line: None,
            });
        };
        Ok(CheckedPages {
            page_count: rendered.page_count,
            pdf,
            pages: preview.pages,
        })
    }

    async fn issue(
        &self,
        tree: &DocumentTree,
        number: i64,
        document_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<Option<Vec<u8>>, PagesFailure> {
        let permit = self
            .renderer
            .permit(Uuid::nil(), RenderWait::Issue)
            .await
            .map_err(failure)?;
        let rendered = self
            .renderer
            .issue(
                permit,
                tree,
                &document_number(Some(number)),
                document_id,
                issued_at,
            )
            .await
            .map_err(failure)?;
        Ok(match rendered {
            IssueRender::Pdf { pdf, .. } => Some(pdf),
            IssueRender::TooLong { .. } => None,
        })
    }
}
