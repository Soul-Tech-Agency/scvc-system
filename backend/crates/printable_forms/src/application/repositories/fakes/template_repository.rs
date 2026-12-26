use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::ImagePurpose;
use shared_kernel::text::normalize_for_search;
use shared_kernel::{Page, PageRequest, PathMessage, RepositoryError};
use uuid::Uuid;

use crate::application::definition::json::document_definition_json;
use crate::application::repositories::template_repository::{
    DRAFT_CHANGED, MakeAction, NAME_TAKEN, Publication, PublishedTemplate, Reactivation,
    ShownTemplate, StatusFilter, TemplateFilter, TemplateRepository, TemplateSummary,
    TemplateTexts, Written,
};
use crate::enterprise::entities::template::{
    DraftIdentity, Template, TemplateName, TemplateState, TemplateVersion, VersionStatus,
};
use crate::enterprise::services::document_validation::{LibraryImage, refused_images};
use crate::enterprise::services::record_permissions::prints_partner_beyond_name;
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_kind::TemplateKind;

#[derive(Debug, Clone)]
struct Stored {
    template: Template,
    versions: Vec<TemplateVersion>,
    issued: i64,
}

fn as_stored(version: &TemplateVersion) -> TemplateVersion {
    let definition = document_definition_json(&version.definition).to_string();
    TemplateVersion {
        definition_hash: Some(hex::encode(Sha256::digest(definition))),
        ..version.clone()
    }
}

impl Stored {
    fn state(&self) -> TemplateState {
        TemplateState {
            template: self.template.clone(),
            published: self
                .versions
                .iter()
                .filter(|version| version.status == VersionStatus::Published)
                .max_by_key(|version| version.number)
                .map(as_stored),
            draft: self
                .versions
                .iter()
                .find(|version| version.status == VersionStatus::Draft)
                .map(as_stored),
            issued_count: self.issued,
        }
    }
}

#[derive(Debug, Default)]
pub struct FakeTemplateRepository {
    templates: Mutex<BTreeMap<Uuid, Stored>>,
    actions: Mutex<Vec<ActionPerformed>>,
    images: Mutex<HashMap<Uuid, HashMap<Uuid, LibraryImage>>>,
}

impl FakeTemplateRepository {
    pub fn seed_image(&self, company_id: Uuid, id: Uuid, purpose: ImagePurpose) {
        let mut images = self.images.lock().unwrap();
        let image = LibraryImage {
            purpose,
            size_bytes: 1,
        };
        images.entry(company_id).or_default().insert(id, image);
    }

    fn missing_images(&self, company_id: Uuid, draft: &TemplateVersion) -> Vec<PathMessage> {
        let images = self.images.lock().unwrap();
        let company = images.get(&company_id).cloned().unwrap_or_default();
        refused_images(&draft.definition, &company)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn seed(&self, template: Template, versions: Vec<TemplateVersion>, issued: i64) {
        self.templates.lock().unwrap().insert(
            template.id(),
            Stored {
                template,
                versions,
                issued,
            },
        );
    }

    pub fn state(&self, id: Uuid) -> Option<TemplateState> {
        self.templates.lock().unwrap().get(&id).map(Stored::state)
    }

    fn store_template(&self, template: &Template) {
        if let Some(stored) = self.templates.lock().unwrap().get_mut(&template.id()) {
            stored.template = template.clone();
        }
    }

    fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }

    fn name_taken(&self, template: &Template) -> bool {
        !template.is_archived()
            && self.templates.lock().unwrap().values().any(|stored| {
                stored.template.company_id() == template.company_id()
                    && stored.template.id() != template.id()
                    && !stored.template.is_archived()
                    && stored.template.name().key() == template.name().key()
            })
    }
}

fn conflict(what: &str) -> RepositoryError {
    RepositoryError::Conflict(what.to_string())
}

#[async_trait]
impl TemplateRepository for FakeTemplateRepository {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<TemplateState>, RepositoryError> {
        Ok(self
            .templates
            .lock()
            .unwrap()
            .get(&id)
            .filter(|stored| stored.template.company_id() == company_id)
            .map(Stored::state))
    }

    async fn find_to_issue(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PublishedTemplate>, RepositoryError> {
        Ok(self
            .find(company_id, id)
            .await?
            .map(|state| PublishedTemplate {
                template: state.template,
                published: state.published,
            }))
    }

    async fn find_to_show(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShownTemplate>, RepositoryError> {
        Ok(self.find(company_id, id).await?.map(|state| ShownTemplate {
            state,
            draft_unreadable: false,
            draft_newer: false,
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &TemplateFilter,
        page: &PageRequest,
    ) -> Result<Page<TemplateSummary>, RepositoryError> {
        let search = filter.search.as_deref().map(normalize_for_search);
        let mut states: Vec<TemplateState> = self
            .templates
            .lock()
            .unwrap()
            .values()
            .filter(|stored| stored.template.company_id() == company_id)
            .map(Stored::state)
            .filter(|state| {
                let archived = state.template.is_archived();
                let published = state.published.is_some();
                let status = match filter.status {
                    None => true,
                    Some(StatusFilter::Archived) => archived,
                    Some(StatusFilter::Published) => published && !archived,
                    Some(StatusFilter::Draft) => !published && !archived,
                };
                status
                    && (!filter.usable_only || state.usable())
                    && filter.kind.is_none_or(|kind| state.template.kind() == kind)
                    && filter.data_source.is_none_or(|source| {
                        state
                            .published
                            .as_ref()
                            .is_some_and(|version| version.definition.data_source == source)
                    })
                    && search
                        .as_deref()
                        .is_none_or(|search| state.template.name().key().contains(search))
            })
            .collect();
        states.sort_by(|a, b| {
            (a.template.name().key(), a.template.id())
                .cmp(&(b.template.name().key(), b.template.id()))
        });
        let total = states.len() as i64;
        let items = states
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.limit() as usize)
            .map(|state| {
                let shown = state.published.as_ref().or(state.draft.as_ref());
                TemplateSummary {
                    id: state.template.id(),
                    name: state.template.name().as_str().to_string(),
                    kind: state.template.kind(),
                    data_source: shown.map(|version| version.definition.data_source),
                    published_data_source: state
                        .published
                        .as_ref()
                        .map(|version| version.definition.data_source),
                    prints_partner_beyond_name: state
                        .published
                        .as_ref()
                        .is_some_and(|version| prints_partner_beyond_name(&version.definition)),
                    published_version: state.published.as_ref().map(|version| version.number),
                    has_draft: state.draft.is_some(),
                    archived: state.template.is_archived(),
                    issued_count: state.issued_count,
                }
            })
            .collect();
        Ok(Page { items, total })
    }

    async fn find_published(
        &self,
        company_id: Uuid,
        id: Uuid,
        number: i32,
    ) -> Result<Option<TemplateVersion>, RepositoryError> {
        Ok(self
            .templates
            .lock()
            .unwrap()
            .get(&id)
            .filter(|stored| stored.template.company_id() == company_id)
            .and_then(|stored| {
                stored
                    .versions
                    .iter()
                    .find(|version| {
                        version.number == number && version.status == VersionStatus::Published
                    })
                    .cloned()
            }))
    }

    async fn published_definitions(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<DocumentDefinition>, RepositoryError> {
        Ok(self
            .templates
            .lock()
            .unwrap()
            .get(&id)
            .filter(|stored| stored.template.company_id() == company_id)
            .map(|stored| {
                stored
                    .versions
                    .iter()
                    .filter(|version| version.status == VersionStatus::Published)
                    .map(|version| version.definition.clone())
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn texts(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<TemplateTexts>, RepositoryError> {
        Ok(ids
            .iter()
            .filter_map(|id| self.state(*id))
            .filter(|state| state.template.company_id() == company_id)
            .filter(|state| state.template.kind() == TemplateKind::Document)
            .map(|state| TemplateTexts {
                id: state.template.id(),
                name: state.template.name().as_str().to_string(),
                definitions: [state.draft, state.published]
                    .into_iter()
                    .flatten()
                    .map(|version| version.definition)
                    .collect(),
                image_names: Vec::new(),
            })
            .collect())
    }

    async fn documents_among(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        let found = self.texts(company_id, ids).await?;
        Ok(found.into_iter().map(|template| template.id).collect())
    }

    async fn active_name_holder(
        &self,
        company_id: Uuid,
        name_key: &str,
        except: Option<Uuid>,
    ) -> Result<Option<Uuid>, RepositoryError> {
        Ok(self
            .templates
            .lock()
            .unwrap()
            .values()
            .find(|stored| {
                stored.template.company_id() == company_id
                    && !stored.template.is_archived()
                    && stored.template.name().key() == name_key
                    && Some(stored.template.id()) != except
            })
            .map(|stored| stored.template.id()))
    }

    async fn create(
        &self,
        template: &Template,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError> {
        let missing = self.missing_images(template.company_id(), draft);
        if !missing.is_empty() {
            return Ok(Written::ImagesRefused(missing));
        }
        if self.name_taken(template) {
            return Err(conflict(NAME_TAKEN));
        }
        self.seed(template.clone(), vec![draft.clone()], 0);
        self.record(action);
        Ok(Written::Saved)
    }

    async fn rename(
        &self,
        company_id: Uuid,
        id: Uuid,
        name: &TemplateName,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError> {
        let Some(before) = self.state(id).map(|state| state.template) else {
            return Ok(None);
        };
        if before.company_id() != company_id {
            return Ok(None);
        }
        let mut after = before.clone();
        after.rename(name.clone());
        if self.name_taken(&after) {
            return Err(conflict(NAME_TAKEN));
        }
        self.store_template(&after);
        self.record(&make_action(&before, &after));
        Ok(Some(after))
    }

    async fn archive(
        &self,
        company_id: Uuid,
        id: Uuid,
        at: DateTime<Utc>,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Template>, RepositoryError> {
        let Some(before) = self
            .state(id)
            .map(|state| state.template)
            .filter(|template| template.company_id() == company_id)
        else {
            return Ok(None);
        };
        if before.is_archived() {
            return Ok(Some(before));
        }
        let mut after = before.clone();
        after.archive(at);
        self.store_template(&after);
        self.record(&make_action(&before, &after));
        Ok(Some(after))
    }

    async fn reactivate(
        &self,
        company_id: Uuid,
        id: Uuid,
        make_action: MakeAction<'_>,
    ) -> Result<Option<Reactivation>, RepositoryError> {
        let Some(before) = self
            .state(id)
            .map(|state| state.template)
            .filter(|template| template.company_id() == company_id)
        else {
            return Ok(None);
        };
        if !before.is_archived() {
            return Ok(Some(Reactivation::AlreadyActive(before)));
        }
        let mut after = before.clone();
        after.reactivate();
        if self.name_taken(&after) {
            let holder = self
                .active_name_holder(company_id, after.name().key(), Some(id))
                .await?;
            return Ok(holder.map(Reactivation::NameTaken));
        }
        self.store_template(&after);
        self.record(&make_action(&before, &after));
        Ok(Some(Reactivation::Reactivated(after)))
    }

    async fn save_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected_row_version: i64,
    ) -> Result<Written, RepositoryError> {
        let missing = self.missing_images(company_id, draft);
        if !missing.is_empty() {
            return Ok(Written::ImagesRefused(missing));
        }
        let mut templates = self.templates.lock().unwrap();
        let version = templates
            .get_mut(&template_id)
            .filter(|stored| stored.template.company_id() == company_id)
            .and_then(|stored| {
                stored
                    .versions
                    .iter_mut()
                    .find(|version| version.status == VersionStatus::Draft)
            })
            .filter(|version| version.row_version == expected_row_version)
            .ok_or_else(|| conflict(DRAFT_CHANGED))?;
        *version = TemplateVersion {
            row_version: expected_row_version + 1,
            ..draft.clone()
        };
        Ok(Written::Saved)
    }

    async fn edit_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        expected: &DraftIdentity,
        action: &ActionPerformed,
    ) -> Result<Written, RepositoryError> {
        let current = self
            .find(company_id, template_id)
            .await?
            .and_then(|state| state.draft?.identity());
        if current.as_ref() != Some(expected) {
            return Err(conflict(DRAFT_CHANGED));
        }
        let draft = TemplateVersion {
            edited_by_assistant: true,
            ..draft.clone()
        };
        let written = self
            .save_draft(company_id, template_id, &draft, expected.row_version)
            .await?;
        if written == Written::Saved {
            self.record(action);
        }
        Ok(written)
    }

    async fn start_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        draft: &TemplateVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut templates = self.templates.lock().unwrap();
        let stored = templates
            .get_mut(&template_id)
            .filter(|stored| stored.template.company_id() == company_id)
            .ok_or_else(|| conflict("template"))?;
        if stored
            .versions
            .iter()
            .any(|version| version.status == VersionStatus::Draft || version.number == draft.number)
        {
            return Err(conflict(DRAFT_CHANGED));
        }
        stored.versions.push(draft.clone());
        drop(templates);
        self.record(action);
        Ok(())
    }

    async fn discard_draft(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        number: i32,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut templates = self.templates.lock().unwrap();
        let stored = templates
            .get_mut(&template_id)
            .filter(|stored| stored.template.company_id() == company_id)
            .ok_or_else(|| conflict("template"))?;
        let before = stored.versions.len();
        stored.versions.retain(|version| {
            !(version.number == number && version.status == VersionStatus::Draft)
        });
        if stored.versions.len() == before {
            return Err(conflict(DRAFT_CHANGED));
        }
        drop(templates);
        self.record(action);
        Ok(())
    }

    async fn publish(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        publication: &Publication,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut templates = self.templates.lock().unwrap();
        let version = templates
            .get_mut(&template_id)
            .filter(|stored| stored.template.company_id() == company_id)
            .and_then(|stored| {
                stored.versions.iter_mut().find(|version| {
                    version.status == VersionStatus::Draft && version.number == publication.number
                })
            })
            .filter(|version| {
                version.row_version == publication.expected_row_version
                    && as_stored(version).definition_hash == publication.expected_hash
            })
            .ok_or_else(|| conflict(DRAFT_CHANGED))?;
        version.status = VersionStatus::Published;
        version.layout_revision = Some(publication.layout_revision);
        version.published_at = Some(publication.published_at);
        version.published_by = Some(publication.published_by);
        drop(templates);
        self.record(action);
        Ok(())
    }

    async fn delete(
        &self,
        company_id: Uuid,
        template_id: Uuid,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        let mut templates = self.templates.lock().unwrap();
        let Some(stored) = templates
            .get(&template_id)
            .filter(|stored| stored.template.company_id() == company_id)
        else {
            return Err(conflict("template"));
        };
        let published = stored
            .versions
            .iter()
            .any(|version| version.status == VersionStatus::Published);
        if published || stored.issued > 0 {
            return Ok(false);
        }
        templates.remove(&template_id);
        drop(templates);
        self.record(action);
        Ok(true)
    }
}
