use async_trait::async_trait;
use uuid::Uuid;

use crate::enterprise::value_objects::designed_tree::DocumentTree;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPages {
    pub pages: Vec<String>,
    pub page_count: usize,
    pub page_starts: Vec<Option<String>>,
    pub narrow_columns: Vec<String>,
    pub tight_columns: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagesFailure {
    Busy,
    Failed {
        errors: Option<usize>,
        line: Option<usize>,
    },
}

#[async_trait]
pub trait DocumentPages: Send + Sync {
    async fn preview(
        &self,
        company_id: Uuid,
        tree: &DocumentTree,
    ) -> Result<PreviewPages, PagesFailure>;
}
