use std::collections::HashSet;
use std::time::Duration;

use axum::http::StatusCode;
use axum::response::Response;
use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::Value;
use shared_kernel::http::error_response;
use shared_kernel::print_image::StoredImage;
use shared_kernel::typeset::{
    FontSet, Job, PdfMeta, Program, RenderPermit, TypesetError, Typesetter,
};
use uuid::Uuid;

use super::designed_tree_json::designed_tree_json;
use super::tree_json::{meta_json, tree_json};
use crate::application::ports::document_pages::{ISSUE_WAIT, ImagesTurn, PREVIEW_WAIT};
use crate::enterprise::value_objects::designed_tree::DocumentTree;
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::render_tree::RenderTree;

pub const DOCUMENT_PROGRAM: Program =
    Program::new("printable_forms.document", include_str!("document.typ"));
pub const DESIGNED_PROGRAM: Program = Program::new(
    "printable_forms.document_v2",
    include_str!("document_v2.typ"),
)
.with_fonts(FontSet::Documents)
.drawing_files();
pub const RENDER_BUSY_MESSAGE: &str = "O sistema está ocupado. Tente de novo em instantes.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderWait {
    Preview,
    Issue,
}

impl RenderWait {
    pub fn duration(self) -> Duration {
        match self {
            RenderWait::Preview => PREVIEW_WAIT,
            RenderWait::Issue => ISSUE_WAIT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFailure {
    Busy,
    Failed {
        errors: Option<usize>,
        line: Option<usize>,
    },
}

impl From<TypesetError> for RenderFailure {
    fn from(error: TypesetError) -> Self {
        match error {
            TypesetError::Busy | TypesetError::Abandoned => RenderFailure::Busy,
            TypesetError::Compile { errors, line } => RenderFailure::Failed {
                errors: Some(errors),
                line,
            },
            _ => RenderFailure::Failed {
                errors: None,
                line: None,
            },
        }
    }
}

impl RenderFailure {
    pub fn into_response(self) -> Response {
        match self {
            RenderFailure::Busy => error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "render_busy",
                RENDER_BUSY_MESSAGE,
            ),
            RenderFailure::Failed { .. } => error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Erro interno. Tente novamente.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPages {
    pub pages: Vec<String>,
    pub page_count: usize,
    pub page_starts: Vec<Option<String>>,
    pub narrow_columns: Vec<String>,
    pub tight_columns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueRender {
    Pdf { pdf: Vec<u8>, page_count: usize },
    TooLong { page_count: usize },
}

#[derive(Clone)]
pub struct DocumentRenderer {
    typesetter: Typesetter,
}

pub trait Printed: Sync {
    fn revision(&self) -> LayoutRevision;
    fn program(&self) -> (Program, Value);

    fn files(&self) -> Vec<StoredImage> {
        Vec::new()
    }

    fn max_pages(&self) -> usize {
        self.revision().limits().pages as usize
    }
}

impl Printed for RenderTree {
    fn revision(&self) -> LayoutRevision {
        LayoutRevision::First
    }

    fn program(&self) -> (Program, Value) {
        (DOCUMENT_PROGRAM, tree_json(self))
    }
}

impl Printed for DocumentTree {
    fn revision(&self) -> LayoutRevision {
        DocumentTree::revision(self)
    }

    fn program(&self) -> (Program, Value) {
        match self {
            DocumentTree::First(tree) => tree.program(),
            DocumentTree::Designed(tree) => (DESIGNED_PROGRAM, designed_tree_json(tree)),
        }
    }

    fn files(&self) -> Vec<StoredImage> {
        match self {
            DocumentTree::First(_) => Vec::new(),
            DocumentTree::Designed(tree) => tree.images().files(),
        }
    }
}

pub fn document_job(tree: &impl Printed, number_text: &str, preview: bool) -> Job {
    job_with_markers(tree, number_text, preview, false)
}

pub(crate) fn job_with_markers(
    tree: &impl Printed,
    number_text: &str,
    preview: bool,
    markers: bool,
) -> Job {
    let (program, json) = tree.program();
    let mut job = Job::new(program)
        .input("tree", json.to_string().into_bytes())
        .input(
            "meta",
            meta_json(number_text, preview, markers)
                .to_string()
                .into_bytes(),
        );
    job.files = tree.files();
    job
}

fn columns(metadata: &[Value], refused: bool) -> Vec<String> {
    metadata
        .iter()
        .filter(|entry| entry["refused"] == refused)
        .filter_map(|entry| entry["narrow"].as_str())
        .map(str::to_string)
        .collect()
}

fn page_starts(metadata: &[Value], page_count: usize) -> Vec<Option<String>> {
    let mut starts = vec![None; page_count];
    let mut seen = HashSet::new();
    for entry in metadata {
        let path = match &entry["block"] {
            Value::Number(index) => format!("body.{index}"),
            Value::String(name) if name == "signatures" => name.clone(),
            _ => continue,
        };
        let page = entry["page"]
            .as_u64()
            .and_then(|page| usize::try_from(page).ok())
            .and_then(|page| page.checked_sub(1))
            .and_then(|page| starts.get_mut(page));
        if let Some(start) = page
            && seen.insert(path.clone())
        {
            start.get_or_insert(path);
        }
    }
    starts
}

impl DocumentRenderer {
    pub fn new(typesetter: Typesetter) -> Self {
        DocumentRenderer { typesetter }
    }

    pub async fn permit(
        &self,
        company_id: Uuid,
        wait: RenderWait,
    ) -> Result<RenderPermit, RenderFailure> {
        self.permit_in_turn(company_id, wait, ImagesTurn::default())
            .await
    }

    pub async fn permit_in_turn(
        &self,
        company_id: Uuid,
        wait: RenderWait,
        turn: ImagesTurn,
    ) -> Result<RenderPermit, RenderFailure> {
        let wait = wait.duration().saturating_sub(turn.waited);
        let permit = self.typesetter.permit(company_id, wait).await?;
        super::attempts::record_render_slot();
        Ok(permit.keeping(turn))
    }

    pub async fn preview(
        &self,
        permit: RenderPermit,
        tree: &impl Printed,
        number_text: &str,
    ) -> Result<PreviewPages, RenderFailure> {
        let mut job = job_with_markers(tree, number_text, true, true);
        job.svg_pages = tree.max_pages();
        job.metadata_label = Some("block");
        let rendered = self.typesetter.render(permit, job).await?;
        Ok(PreviewPages {
            page_starts: page_starts(&rendered.metadata, rendered.svg_pages.len()),
            pages: rendered.svg_pages,
            page_count: rendered.page_count,
            narrow_columns: columns(&rendered.metadata, true),
            tight_columns: columns(&rendered.metadata, false),
        })
    }

    pub async fn issue(
        &self,
        permit: RenderPermit,
        tree: &impl Printed,
        number_text: &str,
        issued_form_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<IssueRender, RenderFailure> {
        let mut job = document_job(tree, number_text, false);
        job.pdf = Some(PdfMeta {
            ident: issued_form_id.to_string(),
            timestamp: issued_at.with_timezone(&Sao_Paulo).fixed_offset(),
        });
        job.pdf_page_limit = Some(tree.max_pages());
        let rendered = self.typesetter.render(permit, job).await?;
        match rendered.pdf {
            Some(pdf) if rendered.page_count <= tree.max_pages() => Ok(IssueRender::Pdf {
                pdf,
                page_count: rendered.page_count,
            }),
            _ => Ok(IssueRender::TooLong {
                page_count: rendered.page_count,
            }),
        }
    }
}
