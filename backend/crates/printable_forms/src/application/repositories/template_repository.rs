use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, PathMessage, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::template::{
    DraftIdentity, Template, TemplateName, TemplateState, TemplateVersion,
};
use crate::enterprise::value_objects::document_definition::{DataSource, DocumentDefinition};
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub const NAME_TAKEN: &str = "template_name";
pub const DRAFT_CHANGED: &str = "template_draft";
pub const NEWER_FORMAT: &str = "template_newer_format";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    Draft,
    Published,
    Archived,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateFilter {
    pub status: Option<StatusFilter>,
    pub kind: Option<TemplateKind>,
    pub data_source: Option<DataSource>,
    pub usable_only: bool,
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateSummary {
    pub id: Uuid,
    pub name: String,
    pub kind: TemplateKind,
    pub data_source: Option<DataSource>,
    pub published_data_source: Option<DataSource>,
    pub prints_partner_beyond_name: bool,
    pub published_version: Option<i32>,
    pub has_draft: bool,
    pub archived: bool,
    pub issued_count: i64,
}

/// What a document template says, in its draft and in its newest published version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateTexts {
    pub id: Uuid,
    pub name: String,
    pub definitions: Vec<DocumentDefinition>,
    pub image_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publication {
    pub number: i32,
    pub expected_row_version: i64,
    /// The one read with the draft; `None` publishes nothing.
    pub expected_hash: Option<String>,
    pub layout_revision: i32,
    pub published_by: Uuid,
    pub published_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedTemplate {
    pub template: Template,
    pub published: Option<TemplateVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownTemplate {
    pub state: TemplateState,
    pub draft_unreadable: bool,
    pub draft_newer: bool,
}

pub type MakeAction<'a> = &'a (dyn Fn(&Template, &Template) -> ActionPerformed + Send + Sync);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reactivation {
    Reactivated(Template),
    AlreadyActive(Template),
    NameTaken(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    Saved,
    /// Nothing was stored: images of the definition that the company doesn't have.
    ImagesRefused(Vec<PathMessage>),
}

#[async_trait]
pub trait TemplateRepository: Send + Sync {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TemplateState>, RepositoryError>;

    async fn find_to_issue(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PublishedTemplate>, RepositoryError>;

    async fn find_to_show(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShownTemplate>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TemplateFilter,
        page: &PageRequest,
    ) -> Result<Page<TemplateSummary>, RepositoryError>;

    async fn find_published(
        &self,
        company_id: Uuid,
        id: Uuid,
        number: i32,
    ) -> Result<Option<TemplateVersion>, RepositoryError>;

    async fn published_definitions(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<DocumentDefinition>, RepositoryError>;

    /// The document templates of `ids`, without the ones that can't be read whole.
    async fn texts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TemplateTexts>, RepositoryError>;

    /// The ids of `ids` that are document templates of the company.
    async fn documents_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError>;

    async fn active_name_holder(
        &self,
        company_id: Uuid,
        name_key: &str,
        except: Option<Uuid>,
    ) -> Result<Option<Uuid>, RepositoryError>;

    async fn create(
        &self,
        template: &Template,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError>;

    async fn rename(
        &self,
        company_id: Uuid,
        id: Uuid,
        name: &TemplateName,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError>;

    async fn archive(
        &self,
        company_id: Uuid,
        id: Uuid,
        at: DateTime<Utc>,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError>;

    async fn reactivate(
        &self,
        company_id: Uuid,
        id: Uuid,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Reactivation>, RepositoryError>;

    async fn save_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected_row_version: i64,
    ) -> Result<Written, RepositoryError>;

    /// Saves the assistant's changes: the definition, the mark, the author and the audit together,
    /// only over the content of `expected`.
    async fn edit_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected: &DraftIdentity,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError>;

    async fn start_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn discard_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        number: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn publish(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        publication: &Publication,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn delete(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError>;
}
