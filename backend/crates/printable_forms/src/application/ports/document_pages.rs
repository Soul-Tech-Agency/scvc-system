use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::OwnedSemaphorePermit;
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

/// How long a preview or an issue waits for its render, the wait for the images' turn included.
pub const PREVIEW_WAIT: Duration = Duration::from_secs(2);
pub const ISSUE_WAIT: Duration = Duration::from_secs(10);

/// A place among the documents whose images are being prepared, kept until the render ends.
#[derive(Debug, Default)]
pub struct ImagesTurn {
    pub held: Option<[OwnedSemaphorePermit; 2]>,
    pub waited: Duration,
}

#[async_trait]
pub trait DocumentPages: Send + Sync {
    async fn preview(
        &self,
        company_id: Uuid,
        tree: &DocumentTree,
        turn: ImagesTurn,
    ) -> Result<PreviewPages, PagesFailure>;
}
