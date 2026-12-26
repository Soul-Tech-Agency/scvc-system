use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub const REQUEST_REPEATED: &str = "issued_request";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedForm {
    pub id: Uuid,
    pub company_id: Uuid,
    pub template_id: Uuid,
    pub template_version: i32,
    pub kind: TemplateKind,
    pub data_source: Option<DataSource>,
    pub record_id: Option<Uuid>,
    pub number: i64,
    pub template_name: String,
    pub field_values: Value,
    pub search_text: String,
    pub file_id: Uuid,
    pub file_sha256: Vec<u8>,
    pub file_size: i64,
    pub page_count: i32,
    /// The company's logo printed on it.
    pub logo_sha256: Option<Vec<u8>>,
    pub request_id: Uuid,
    pub issued_by: Uuid,
    pub issued_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssuedFilter {
    pub template_id: Option<Uuid>,
    pub number: Option<i64>,
    pub kind: Option<TemplateKind>,
    pub search: Option<String>,
    pub issued_from: Option<NaiveDate>,
    pub issued_to: Option<NaiveDate>,
    pub issued_by: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedTemplate {
    pub name: String,
    pub archived: bool,
    pub newest_published: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PurgedCounts {
    pub templates: u64,
    pub issued_forms: u64,
}

#[async_trait]
pub trait IssueSession: Send {
    async fn lock_template(&mut self) -> Result<Option<LockedTemplate>, RepositoryError>;

    async fn next_number(&mut self) -> Result<i64, RepositoryError>;

    async fn insert(
        self: Box<Self>,
        form: &IssuedForm,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}

#[async_trait]
pub trait IssuedFormRepository: Send + Sync {
    async fn find_by_request(
        &self,
        company_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<IssuedForm>, RepositoryError>;

    async fn find(&self, company_id: Uuid, id: Uuid)
    -> Result<Option<IssuedForm>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &IssuedFilter,
        page: &PageRequest,
    ) -> Result<Page<IssuedForm>, RepositoryError>;

    async fn begin_issue(
        &self,
        company_id: Uuid,
        template_id: Uuid,
    ) -> Result<Box<dyn IssueSession>, RepositoryError>;

    async fn purge_company(
        &self,
        company_id: Uuid,
        inbox: &InboxEntry,
        action: &ActionPerformed,
    ) -> Result<Option<PurgedCounts>, RepositoryError>;
}
