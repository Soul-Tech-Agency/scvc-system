use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::definition::json::parse_any_definition;
use crate::application::ports::check_renderer::CheckRenderer;
use crate::application::ports::company_logo_source::ImageFile;
use crate::application::ports::pdf_store::{PdfStore, pdf_key};
use crate::application::repositories::check_repository::{
    CheckRepository, StoredIssued, StoredVersion, VersionKey,
};
use crate::application::usecases::image::draw::DocumentImages;
use crate::enterprise::services::render_tree_builder::{RenderValues, build_document_tree};
use crate::enterprise::value_objects::document_definition::{DocumentDefinition, FreeFieldType};
use crate::enterprise::value_objects::document_design::HeaderLogo;
use crate::enterprise::value_objects::document_values::{
    DocumentValues, FrozenFreeField, ResolvedVariable,
};
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::page_images::PageImages;

const VALUES: &str = include_str!("check_values.json");

#[derive(Debug, Deserialize)]
struct CheckValues {
    number: i64,
    document_id: Uuid,
    issued_at: DateTime<Utc>,
    variables: BTreeMap<String, String>,
    free_fields: BTreeMap<String, String>,
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn values_of(
    definition: &DocumentDefinition,
    today: NaiveDate,
    variable: impl Fn(&str) -> Option<Option<String>>,
    free_field: impl Fn(&str, FreeFieldType) -> Option<Option<String>>,
) -> Option<DocumentValues> {
    let mut variables = BTreeMap::new();
    for key in definition.printed_variables() {
        variables.insert(
            key,
            ResolvedVariable {
                group: String::new(),
                label: String::new(),
                text: variable(key.as_str())?,
            },
        );
    }
    let mut free_fields = BTreeMap::new();
    for field in &definition.free_fields {
        free_fields.insert(
            field.id.clone(),
            FrozenFreeField {
                label: field.label.clone(),
                field_type: field.field_type.key(),
                value: None,
                text: free_field(field.id.as_str(), field.field_type)?,
            },
        );
    }
    Some(DocumentValues {
        record: None,
        today,
        variables,
        free_fields,
    })
}

fn snapshot_text(group: &Value, key: &str) -> Option<Option<String>> {
    match group.get(key)?.get("text")? {
        Value::Null => Some(None),
        Value::String(text) => Some(Some(text.clone())),
        _ => None,
    }
}

fn definition_of(version: &StoredVersion) -> Option<DocumentDefinition> {
    parse_any_definition(&version.definition)
        .ok()
        .filter(|definition| LayoutRevision::of(definition).number() == version.layout_revision)
}

impl CheckValues {
    fn read() -> Result<Self, UseCaseError> {
        serde_json::from_str(VALUES)
            .map_err(|error| shared_kernel::RepositoryError::Unexpected(Box::new(error)).into())
    }

    fn filled(&self, definition: &DocumentDefinition) -> Option<DocumentValues> {
        values_of(
            definition,
            self.issued_at.date_naive(),
            |key| Some(Some(self.variables.get(key)?.clone())),
            |_, field_type| {
                let text = self.free_fields.get(field_type.key().as_str())?;
                Some(Some(match field_type {
                    FreeFieldType::ShortText { max_chars }
                    | FreeFieldType::LongText { max_chars } => {
                        text.chars().take(max_chars as usize).collect()
                    }
                    _ => text.clone(),
                }))
            },
        )
    }

    fn blank(&self, definition: &DocumentDefinition) -> Option<DocumentValues> {
        values_of(
            definition,
            self.issued_at.date_naive(),
            |_| Some(None),
            |_, _| Some(None),
        )
    }
}

enum Rerendered {
    Equal,
    Different,
    NotChecked,
    Failed,
}

pub struct CheckRequest {
    pub until: DateTime<Utc>,
}

pub type Report<'a> = &'a mut (dyn FnMut(String) + Send);

pub struct CheckTemplatesUseCase {
    repository: Arc<dyn CheckRepository>,
    renderer: Arc<dyn CheckRenderer>,
    files: Option<CheckFiles>,
}

/// What `--skip-files` leaves out.
pub struct CheckFiles {
    pub pdfs: Arc<dyn PdfStore>,
    pub images: DocumentImages,
}

/// Whether the definition draws no image, so nothing of the storage is needed.
fn only_text(definition: &DocumentDefinition) -> bool {
    definition.image_ids().is_empty()
        && matches!(
            definition.header_logo(),
            None | Some(HeaderLogo::None | HeaderLogo::Template(None))
        )
}

impl CheckTemplatesUseCase {
    pub fn new(
        repository: Arc<dyn CheckRepository>,
        renderer: Arc<dyn CheckRenderer>,
        files: Option<CheckFiles>,
    ) -> Self {
        Self {
            repository,
            renderer,
            files,
        }
    }

    pub async fn handle(
        &self,
        request: CheckRequest,
        report: Report<'_>,
    ) -> Result<bool, UseCaseError> {
        let listed = self.repository.list(request.until).await?;
        let values = CheckValues::read()?;
        let mut ok = true;

        let mut lines = Sha256::new();
        for key in &listed.versions {
            let found = self.version_lines(*key, &values).await?;
            if found.is_none() {
                ok = false;
            }
            for line in found.unwrap_or_else(|| {
                vec![format!("version {} {} ERROR", key.template_id, key.number)]
            }) {
                lines.update(format!("{line}\n"));
                report(line);
            }
        }
        report(format!(
            "versions {} {}",
            listed.versions.len(),
            hex::encode(lines.finalize())
        ));

        let mut recorded = Sha256::new();
        for form in &listed.issued {
            recorded.update(format!("{} {}\n", form.id, hex::encode(&form.file_sha256)));
        }
        report(format!(
            "issued {} {}",
            listed.issued.len(),
            hex::encode(recorded.finalize())
        ));

        let (mut equal, mut different, mut not_checked) = (0u64, 0u64, 0u64);
        let (mut checked, mut missing, mut changed) = (0u64, 0u64, 0u64);
        for form in &listed.issued {
            let Some(stored) = self.repository.issued(form.company_id, form.id).await? else {
                tracing::error!(issued_form_id = %form.id, "the issued document is gone");
                report(format!("issued {} ERROR", form.id));
                ok = false;
                continue;
            };
            match self
                .rerender(form.company_id, form.id, &stored, &form.file_sha256)
                .await
            {
                Rerendered::Equal => equal += 1,
                Rerendered::Different => {
                    tracing::error!(issued_form_id = %form.id, "rendered again with other bytes");
                    different += 1;
                }
                Rerendered::NotChecked => not_checked += 1,
                Rerendered::Failed => {
                    report(format!("issued {} ERROR", form.id));
                    ok = false;
                }
            }
            if let Some(CheckFiles { pdfs, .. }) = &self.files {
                checked += 1;
                match pdfs.get(&pdf_key(form.company_id, stored.file_id)).await? {
                    None => {
                        tracing::error!(issued_form_id = %form.id, "the stored file is missing");
                        missing += 1;
                    }
                    Some(pdf) if Sha256::digest(&pdf).as_slice() != form.file_sha256 => {
                        tracing::error!(issued_form_id = %form.id, "the stored file is different");
                        changed += 1;
                    }
                    Some(_) => {}
                }
            }
        }
        let count = equal + different + not_checked;
        report(format!(
            "rerender {count} {equal} {different} {not_checked}"
        ));
        report(match self.files {
            Some(_) => format!("files {checked} {missing} {changed}"),
            None => "files skipped".to_string(),
        });

        ok &= different == 0 && missing == 0 && changed == 0 && (count == 0 || equal > 0);
        if ok {
            report(format!(
                "end ok {} {}",
                listed.versions.len(),
                listed.issued.len()
            ));
        }
        Ok(ok)
    }

    async fn images(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
    ) -> Option<PageImages> {
        match &self.files {
            Some(files) => files
                .images
                .for_version(company_id, definition, ImageFile::Print)
                .await
                .ok()
                .map(|loaded| loaded.pages),
            None => only_text(definition).then(PageImages::default),
        }
    }

    async fn version_lines(
        &self,
        key: VersionKey,
        values: &CheckValues,
    ) -> Result<Option<Vec<String>>, UseCaseError> {
        let stored = self.repository.version(key).await?;
        let layout_revision = stored.as_ref().map(|version| version.layout_revision);
        let Some((layout_revision, definition)) =
            layout_revision.zip(stored.as_ref().and_then(definition_of))
        else {
            tracing::error!(
                template_id = %key.template_id,
                number = key.number,
                "the published version can't be read"
            );
            return Ok(None);
        };
        let Some(images) = self.images(key.company_id, &definition).await else {
            tracing::error!(
                template_id = %key.template_id,
                number = key.number,
                "the published version's images can't be read"
            );
            return Ok(None);
        };
        let mut lines = Vec::new();
        for (case, resolved) in [
            ("filled", values.filled(&definition)),
            ("blank", values.blank(&definition)),
        ] {
            let rendered = match &resolved {
                Some(resolved) => {
                    let bounded =
                        build_document_tree(&definition, RenderValues::Resolved(resolved))
                            .map(|tree| tree.with_images(images.clone()));
                    self.renderer
                        .render(
                            bounded.tree(),
                            values.number,
                            values.document_id,
                            values.issued_at,
                        )
                        .await
                        .ok()
                        .map(|pages| (pages, bounded.cut_reason().is_some()))
                }
                None => None,
            };
            let Some((pages, cut)) = rendered else {
                tracing::error!(
                    template_id = %key.template_id,
                    number = key.number,
                    case,
                    "the published version can't be rendered"
                );
                return Ok(None);
            };
            let digests: String = pages
                .pages
                .iter()
                .map(|page| sha256(page.as_bytes()))
                .collect();
            lines.push(format!(
                "version {} {} {case} {layout_revision} {} {} {}",
                key.template_id,
                key.number,
                if cut { 0 } else { pages.page_count },
                sha256(&pages.pdf),
                sha256(digests.as_bytes()),
            ));
        }
        Ok(Some(lines))
    }

    async fn rerender(
        &self,
        company_id: Uuid,
        id: Uuid,
        stored: &StoredIssued,
        recorded: &[u8],
    ) -> Rerendered {
        let Some(definition) = definition_of(&stored.version) else {
            tracing::error!(issued_form_id = %id, "the document's version can't be read");
            return Rerendered::Failed;
        };
        let Some(values) = values_of(
            &definition,
            stored.issued_at.date_naive(),
            |key| snapshot_text(&stored.field_values["variables"], key),
            |field, _| snapshot_text(&stored.field_values["free_fields"], field),
        ) else {
            return Rerendered::NotChecked;
        };
        if self.files.is_none() && !only_text(&definition) {
            return Rerendered::NotChecked;
        }
        let Some(images) = self.images(company_id, &definition).await else {
            tracing::error!(issued_form_id = %id, "the document's images can't be read");
            return Rerendered::Failed;
        };
        if images.company_logo_sha256 != stored.logo_sha256 {
            return Rerendered::NotChecked;
        }
        let tree = build_document_tree(&definition, RenderValues::Resolved(&values))
            .map(|tree| tree.with_images(images))
            .into_whole();
        let rendered = match &tree {
            Ok(tree) => self
                .renderer
                .issue(tree, stored.number, id, stored.issued_at)
                .await
                .ok()
                .flatten(),
            Err(_) => None,
        };
        match rendered {
            Some(pdf) if Sha256::digest(&pdf).as_slice() == recorded => Rerendered::Equal,
            Some(_) => Rerendered::Different,
            None => {
                tracing::error!(issued_form_id = %id, "the issued document can't be rendered again");
                Rerendered::Failed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::application::definition::json::parse_document_definition;
    use crate::enterprise::services::render_tree_builder::build_render_tree;
    use crate::enterprise::value_objects::document_definition::FreeFieldTypeKey;
    use crate::enterprise::value_objects::template_limits::TemplateLimits;
    use crate::enterprise::value_objects::variable_key::VariableKey;
    use crate::infra::render::tree_json::tree_json;

    #[test]
    fn the_values_of_the_check_never_change_and_cover_every_variable_and_type() {
        assert_eq!(
            sha256(VALUES.as_bytes()),
            "c43c7c1fcf7b17d4f3ff20be0bcb19482d3ef5fce3467c16491c2944281885ec"
        );
        let values = CheckValues::read().unwrap();
        for key in VariableKey::ALL {
            assert!(values.variables.contains_key(key.as_str()), "{key:?}");
        }
        for kind in FreeFieldTypeKey::ALL {
            assert!(values.free_fields.contains_key(kind.as_str()), "{kind:?}");
        }
    }

    #[test]
    fn a_stored_snapshot_is_enough_to_build_the_printed_tree_again() {
        let dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/documents/revision_1");
        let read = |path: PathBuf| -> Value {
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let mut compared = 0;
        for case in std::fs::read_dir(dir).unwrap() {
            let case = case.unwrap().path();
            let definition =
                parse_document_definition(&read(case.join("definition.json"))).unwrap();
            for print in read(case.join("prints.json")).as_array().unwrap() {
                let name = print["name"].as_str().unwrap();
                let snapshot = read(case.join(format!("{name}.values.json")));
                let values = values_of(
                    &definition,
                    NaiveDate::MIN,
                    |key| snapshot_text(&snapshot["variables"], key),
                    |field, _| snapshot_text(&snapshot["free_fields"], field),
                )
                .unwrap();
                let tree = build_render_tree(
                    &definition,
                    RenderValues::Resolved(&values),
                    &TemplateLimits::CURRENT.document,
                )
                .into_whole()
                .unwrap();
                assert_eq!(
                    tree_json(&tree),
                    read(case.join(format!("{name}.tree.json"))),
                    "{} {name}",
                    case.display()
                );
                compared += 1;
            }
        }
        assert!(compared > 20);
    }
}
