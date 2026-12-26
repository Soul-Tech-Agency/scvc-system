use std::sync::Mutex;

use async_trait::async_trait;
use uuid::Uuid;

use crate::application::ports::document_pages::{
    DocumentPages, ImagesTurn, PagesFailure, PreviewPages,
};
use crate::enterprise::value_objects::designed_tree::DocumentTree;
use crate::enterprise::value_objects::render_tree::RenderTree;

#[derive(Debug, Default)]
pub struct FakeDocumentPages {
    page_count: Mutex<Option<usize>>,
    failure: Mutex<Option<PagesFailure>>,
    narrow_columns: Vec<String>,
    tight_columns: Vec<String>,
    rendered: Mutex<Vec<DocumentTree>>,
}

impl FakeDocumentPages {
    pub fn with_pages(page_count: usize) -> Self {
        let pages = FakeDocumentPages::default();
        *pages.page_count.lock().unwrap() = Some(page_count);
        pages
    }

    pub fn with_columns(narrow: &[&str], tight: &[&str]) -> Self {
        let owned = |paths: &[&str]| paths.iter().map(ToString::to_string).collect();
        FakeDocumentPages {
            narrow_columns: owned(narrow),
            tight_columns: owned(tight),
            ..FakeDocumentPages::default()
        }
    }

    pub fn failing(failure: PagesFailure) -> Self {
        let pages = FakeDocumentPages::default();
        *pages.failure.lock().unwrap() = Some(failure);
        pages
    }

    /// How many files the rendered documents took.
    pub fn files(&self) -> usize {
        let rendered = self.rendered.lock().unwrap();
        let designed = rendered.iter().filter_map(|tree| match tree {
            DocumentTree::First(_) => None,
            DocumentTree::Designed(tree) => Some(tree.images().files().len()),
        });
        designed.sum()
    }

    pub fn rendered(&self) -> Vec<RenderTree> {
        self.rendered
            .lock()
            .unwrap()
            .iter()
            .map(|tree| match tree {
                DocumentTree::First(tree) => tree.clone(),
                DocumentTree::Designed(_) => panic!("rendered with the designed layout"),
            })
            .collect()
    }
}

#[async_trait]
impl DocumentPages for FakeDocumentPages {
    async fn preview(
        &self,
        _company_id: Uuid,
        tree: &DocumentTree,
        _turn: ImagesTurn,
    ) -> Result<PreviewPages, PagesFailure> {
        if let Some(failure) = *self.failure.lock().unwrap() {
            return Err(failure);
        }
        self.rendered.lock().unwrap().push(tree.clone());
        let page_count = self.page_count.lock().unwrap().unwrap_or(1);
        Ok(PreviewPages {
            pages: (0..page_count.min(10))
                .map(|page| format!("<svg>{page}</svg>"))
                .collect(),
            page_count,
            page_starts: vec![None; page_count.min(10)],
            narrow_columns: self.narrow_columns.clone(),
            tight_columns: self.tight_columns.clone(),
        })
    }
}
