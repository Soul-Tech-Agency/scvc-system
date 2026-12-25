use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::document_pages::PagesFailure;
use crate::enterprise::value_objects::designed_tree::DocumentTree;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPages {
    pub page_count: usize,
    pub pdf: Vec<u8>,
    pub pages: Vec<String>,
}

#[async_trait]
pub trait CheckRenderer: Send + Sync {
    async fn render(
        &self,
        tree: &DocumentTree,
        number: i64,
        document_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<CheckedPages, PagesFailure>;

    async fn issue(
        &self,
        tree: &DocumentTree,
        number: i64,
        document_id: Uuid,
        issued_at: DateTime<Utc>,
    ) -> Result<Option<Vec<u8>>, PagesFailure>;
}
