pub mod archive;
pub mod catalog;
pub mod convert_definition;
pub mod copy;
pub mod create;
pub mod delete;
pub mod discard_draft;
pub mod edit_draft;
pub mod get;
pub mod image_link;
pub mod limits;
pub mod list;
pub mod preview;
pub mod publish;
pub mod reactivate;
pub mod rename;
pub mod save_draft;
pub mod start_draft;
#[cfg(test)]
pub(crate) mod testing;
pub mod texts;
pub mod version;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{
    Actor, CONTENTION, Detailed, DetailedStatus, PathMessage, RepositoryError, UseCaseError,
};
use uuid::Uuid;

use crate::application::definition::check::{DefinitionRoute, invalid_definition};
use crate::application::ports::document_pages::PagesFailure;
use crate::application::repositories::template_repository::{
    DRAFT_CHANGED, NAME_TAKEN, NEWER_FORMAT, PublishedTemplate, TemplateRepository, Written,
};
use crate::enterprise::entities::template::{
    Template, TemplateName, TemplateState, TemplateVersion,
};
use crate::enterprise::services::record_permissions::required_permissions;
use crate::enterprise::value_objects::designed_tree::DocumentTree;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub const MANAGE: &str = "printable_form_template:manage";
pub const ISSUE: &str = "printable_form:issue";
pub const READ: &str = "printable_form:read";
pub const NAME_IN_USE: &str = "Já existe um modelo com este nome.";
pub const DRAFT_CHANGED_MESSAGE: &str =
    "Este rascunho foi alterado por outra pessoa. Recarregue para ver a versão atual.";
pub const NEWER_FORMAT_MESSAGE: &str = "Este modelo foi feito em uma versão mais nova do sistema.";

pub fn guard(actor: &Actor) -> Result<(), UseCaseError> {
    actor.caller().require_user()?;
    if actor.caller().assistant_connection_id().is_some() {
        return Err(UseCaseError::Forbidden("assistant"));
    }
    Ok(())
}

pub fn by_assistant(actor: &Actor) -> bool {
    actor.caller().assistant_connection_id().is_some()
}

/// Only for the operations an assistant may reach (ADR 0035 A3.9). It needs `manage` on reads too.
pub fn guard_draft(actor: &Actor) -> Result<(), UseCaseError> {
    actor.caller().require_user()?;
    if by_assistant(actor) {
        actor.require(MANAGE)?;
    }
    Ok(())
}

pub fn require_manage_draft(actor: &Actor) -> Result<(), UseCaseError> {
    guard_draft(actor)?;
    actor.require(MANAGE)
}

/// To an assistant, a template that isn't a document doesn't exist.
pub fn hide_forms(actor: &Actor, kind: TemplateKind) -> Result<(), UseCaseError> {
    if by_assistant(actor) && kind != TemplateKind::Document {
        return Err(not_found());
    }
    Ok(())
}

/// An assistant writes only in the designed format, so not before it is on (ADR 0035 A3.10).
pub fn wait_for_the_design(actor: &Actor, designed_format: bool) -> Result<(), UseCaseError> {
    if by_assistant(actor) && !designed_format {
        return Err(UseCaseError::Forbidden("assistant"));
    }
    Ok(())
}

pub fn require_any(actor: &Actor, permissions: &[&'static str]) -> Result<(), UseCaseError> {
    guard_draft(actor)?;
    if permissions.iter().any(|permission| actor.has(permission)) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden(
            permissions.first().copied().unwrap_or(MANAGE),
        ))
    }
}

pub fn require_manage(actor: &Actor) -> Result<(), UseCaseError> {
    guard(actor)?;
    actor.require(MANAGE)
}

/// The draft a write has just stored, without its text: all an assistant is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrittenDraft {
    pub id: Uuid,
    pub number: i32,
    pub row_version: i64,
}

impl WrittenDraft {
    pub fn of(id: Uuid, draft: &TemplateVersion) -> Self {
        Self {
            id,
            number: draft.number,
            row_version: draft.row_version,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateDetails {
    pub state: TemplateState,
    pub draft_unreadable: bool,
    pub show_draft: bool,
    pub show_issued_count: bool,
}

impl TemplateDetails {
    pub fn data_source(&self) -> Option<DataSource> {
        self.state
            .published
            .as_ref()
            .or(self.state.draft.as_ref())
            .map(|version| version.definition.data_source)
    }

    pub fn required_permissions(&self) -> Vec<&'static str> {
        self.state
            .published
            .as_ref()
            .map(|version| required_permissions(&version.definition))
            .unwrap_or_default()
    }
}

pub fn not_found() -> UseCaseError {
    UseCaseError::NotFound("template")
}

pub fn name_in_use(holder: Option<Uuid>) -> UseCaseError {
    let mut detailed = Detailed::new(
        DetailedStatus::Conflict,
        "template_name_in_use",
        NAME_IN_USE,
    )
    .with_field("name");
    detailed.conflicting_template_id = holder;
    detailed.into()
}

/// An assistant isn't answered the id of the template that holds the name.
pub fn without_the_holder(actor: &Actor, error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::Detailed(mut detailed) if by_assistant(actor) => {
            detailed.conflicting_template_id = None;
            UseCaseError::Detailed(detailed)
        }
        error => error,
    }
}

pub fn draft_changed() -> UseCaseError {
    UseCaseError::Conflict {
        code: "conflict",
        message: DRAFT_CHANGED_MESSAGE.to_string(),
    }
}

pub fn invalid_name(error: shared_kernel::DomainError) -> UseCaseError {
    match error {
        shared_kernel::DomainError::Invalid { field, message } => Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "invalid",
            message.clone(),
        )
        .with_field(field)
        .with_details(vec![shared_kernel::PathMessage::new(field, message)])
        .into(),
        other => other.into(),
    }
}

pub fn template_name(raw: &str) -> Result<TemplateName, UseCaseError> {
    TemplateName::new(raw).map_err(invalid_name)
}

pub async fn ensure_name_free(
    repository: &dyn TemplateRepository,
    company_id: Uuid,
    name: &TemplateName,
    except: Option<Uuid>,
) -> Result<(), UseCaseError> {
    match repository
        .active_name_holder(company_id, name.key(), except)
        .await?
    {
        Some(holder) => Err(name_in_use(Some(holder))),
        None => Ok(()),
    }
}

pub async fn on_name_conflict(
    repository: &dyn TemplateRepository,
    error: RepositoryError,
    company_id: Uuid,
    name: &TemplateName,
    except: Option<Uuid>,
) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == NAME_TAKEN => {
            let holder = repository
                .active_name_holder(company_id, name.key(), except)
                .await
                .ok()
                .flatten();
            name_in_use(holder)
        }
        RepositoryError::Conflict(what) if what == DRAFT_CHANGED => draft_changed(),
        other => busy_on_contention(other),
    }
}

pub fn newer_format() -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        NEWER_FORMAT,
        NEWER_FORMAT_MESSAGE,
    )
    .into()
}

pub fn on_read_error(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == NEWER_FORMAT => newer_format(),
        other => other.into(),
    }
}

pub fn busy_on_contention(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what == CONTENTION => render_busy(),
        other => other.into(),
    }
}

pub fn on_draft_conflict(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(what) if what != CONTENTION => draft_changed(),
        other => busy_on_contention(other),
    }
}

pub fn saved(written: Written) -> Result<(), UseCaseError> {
    match written {
        Written::Saved => Ok(()),
        Written::ImagesRefused(details) => Err(invalid_definition(
            details,
            DefinitionRoute::DraftSave { stored: None },
        )),
    }
}

pub fn template_snapshot(template: &Template) -> Value {
    json!({
        "name": template.name().as_str(),
        "kind": template.kind().as_str(),
        "archived": template.is_archived(),
        "copied_from_id": template.copied_from_id(),
    })
}

pub fn template_action(actor: &Actor, usecase: &str, template: &Template) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        &format!("printable_forms.template.{usecase}"),
        "template",
        template.id(),
    )
    .personal_fields(["/name"])
}

pub async fn load(
    repository: &dyn TemplateRepository,
    actor: &Actor,
    id: Uuid,
) -> Result<TemplateState, UseCaseError> {
    repository
        .find(actor.company_id(), id)
        .await
        .map_err(on_read_error)?
        .ok_or_else(not_found)
}

pub async fn load_to_issue(
    repository: &dyn TemplateRepository,
    actor: &Actor,
    id: Uuid,
) -> Result<PublishedTemplate, UseCaseError> {
    repository
        .find_to_issue(actor.company_id(), id)
        .await
        .map_err(on_read_error)?
        .ok_or_else(not_found)
}

pub fn render_failed() -> UseCaseError {
    RepositoryError::Unexpected(Box::new(std::io::Error::other("render failed"))).into()
}

pub const RENDER_BUSY_MESSAGE: &str = "O sistema está ocupado. Tente de novo em instantes.";

/// The most the SVG pages of a preview weigh together; only the images can take them there.
pub const MAX_PREVIEW_BYTES: usize = 8 * 1024 * 1024;
pub const PREVIEW_TOO_HEAVY: &str =
    "A prévia ficou grande demais por causa das imagens. Use menos imagens ou imagens menores.";

pub fn check_preview_size(tree: &DocumentTree, pages: &[String]) -> Result<(), UseCaseError> {
    let bytes: usize = pages.iter().map(String::len).sum();
    if tree.revision() == LayoutRevision::First || bytes <= MAX_PREVIEW_BYTES {
        return Ok(());
    }
    Err(invalid_definition(
        vec![PathMessage::new("body", PREVIEW_TOO_HEAVY)],
        DefinitionRoute::BuilderPreview,
    ))
}

pub fn render_busy() -> UseCaseError {
    Detailed::new(
        DetailedStatus::ServiceUnavailable,
        "render_busy",
        RENDER_BUSY_MESSAGE,
    )
    .into()
}

pub fn pages_error(company_id: Uuid, failure: PagesFailure) -> UseCaseError {
    match failure {
        PagesFailure::Busy => render_busy(),
        PagesFailure::Failed { errors, line } => {
            tracing::warn!(
                program = "printable_forms.document",
                %company_id,
                errors,
                line,
                "document compile failed"
            );
            render_failed()
        }
    }
}
