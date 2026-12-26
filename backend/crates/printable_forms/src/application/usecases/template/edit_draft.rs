use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    draft_changed, load, not_found, on_draft_conflict, require_manage_draft, saved,
    template_action, wait_for_the_design,
};
use crate::application::definition::changes::{DraftChange, ShownChange, apply_changes};
use crate::application::definition::check::{
    DefinitionRoute, check_accepted_level_one, invalid_definition,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::ports::member_names::MemberNames;
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::image::draw::DocumentImages;
use crate::enterprise::entities::template::{DraftIdentity, Template, TemplateVersion};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_kind::TemplateKind;

/// Computes the changes of a draft, for the preview and for the saving alike.
#[derive(Clone)]
pub struct DraftEditor {
    template_repository: Arc<dyn TemplateRepository>,
    company_directory: Arc<dyn CompanyDirectory>,
    font_coverage: Arc<dyn FontCoverage>,
    designed_format: bool,
}

struct EditedDraft {
    template: Template,
    stored: TemplateVersion,
    identity: DraftIdentity,
    definition: DocumentDefinition,
    changes: Vec<ShownChange>,
}

impl DraftEditor {
    pub fn new(
        template_repository: Arc<dyn TemplateRepository>,
        company_directory: Arc<dyn CompanyDirectory>,
        font_coverage: Arc<dyn FontCoverage>,
        designed_format: bool,
    ) -> Self {
        Self {
            template_repository,
            company_directory,
            font_coverage,
            designed_format,
        }
    }

    async fn edit(
        &self,
        actor: &Actor,
        id: Uuid,
        expected: Option<&DraftIdentity>,
        changes: &[DraftChange],
    ) -> Result<EditedDraft, UseCaseError> {
        require_manage_draft(actor)?;
        wait_for_the_design(actor, self.designed_format)?;
        let state = load(self.template_repository.as_ref(), actor, id).await?;
        if state.template.kind() != TemplateKind::Document {
            return Err(not_found());
        }
        let stored = state.draft.ok_or_else(not_found)?;
        let identity = stored.identity().ok_or_else(draft_changed)?;
        if expected.is_some_and(|expected| *expected != identity) {
            return Err(draft_changed());
        }
        let company_kind = self
            .company_directory
            .kind(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        let route = DefinitionRoute::DraftSave {
            stored: Some(&stored.definition),
        };
        let changed = apply_changes(&stored.definition, changes)
            .map_err(|details| invalid_definition(details, route))?;
        let definition = check_accepted_level_one(
            &changed.definition,
            company_kind,
            route,
            self.font_coverage.as_ref(),
            self.designed_format,
        )?;
        let changes = changed.shown(&definition);
        Ok(EditedDraft {
            template: state.template,
            stored,
            identity,
            definition,
            changes,
        })
    }
}

pub struct PreviewDraftEditRequest {
    pub id: Uuid,
    pub changes: Vec<DraftChange>,
}

#[derive(Debug)]
pub struct PreviewDraftEditResponse {
    pub draft: DraftIdentity,
    pub updated_at: DateTime<Utc>,
    pub updated_by_another: bool,
    /// `None` when who changed it is no longer a member.
    pub updated_by_name: Option<String>,
    pub changes: Vec<ShownChange>,
}

pub struct PreviewDraftEditUseCase {
    editor: DraftEditor,
    images: DocumentImages,
    members: Arc<dyn MemberNames>,
}

impl PreviewDraftEditUseCase {
    pub fn new(editor: DraftEditor, images: DocumentImages, members: Arc<dyn MemberNames>) -> Self {
        Self {
            editor,
            images,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewDraftEditRequest,
    ) -> Result<PreviewDraftEditResponse, UseCaseError> {
        let edited = self
            .editor
            .edit(actor, request.id, None, &request.changes)
            .await?;
        self.images
            .check(
                actor.company_id(),
                &edited.definition,
                DefinitionRoute::DraftSave { stored: None },
            )
            .await?;
        let author = edited.stored.updated_by;
        let updated_by_name = self
            .members
            .names(actor.company_id(), &[author])
            .await?
            .remove(&author);
        Ok(PreviewDraftEditResponse {
            draft: edited.identity,
            updated_at: edited.stored.updated_at,
            updated_by_another: actor.user_id() != Some(author),
            updated_by_name,
            changes: edited.changes,
        })
    }
}

pub struct EditTemplateDraftRequest {
    pub id: Uuid,
    pub draft: DraftIdentity,
    pub changes: Vec<DraftChange>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EditTemplateDraftResponse {
    pub id: Uuid,
    pub number: i32,
    pub row_version: i64,
}

pub struct EditTemplateDraftUseCase {
    editor: DraftEditor,
}

impl EditTemplateDraftUseCase {
    pub fn new(editor: DraftEditor) -> Self {
        Self { editor }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: EditTemplateDraftRequest,
    ) -> Result<EditTemplateDraftResponse, UseCaseError> {
        let edited = self
            .editor
            .edit(actor, request.id, Some(&request.draft), &request.changes)
            .await?;
        let draft = TemplateVersion {
            definition: edited.definition,
            updated_at: shared_kernel::now(),
            updated_by: actor.caller().require_user()?,
            ..edited.stored
        };
        let row_version = edited.identity.row_version + 1;
        let action = template_action(actor, "draft.edit", &edited.template).after(json!({
            "number": draft.number,
            "row_version": row_version,
            "changes": request.changes.len(),
        }));
        let written = self
            .editor
            .template_repository
            .edit_draft(
                actor.company_id(),
                request.id,
                &draft,
                &edited.identity,
                &action,
            )
            .await
            .map_err(on_draft_conflict)?;
        saved(written)?;
        Ok(EditTemplateDraftResponse {
            id: request.id,
            number: draft.number,
            row_version,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use shared_kernel::print_image::ImagePurpose;
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::ports::fakes::font_coverage::FakeFontCoverage;
    use crate::application::ports::fakes::member_names::FakeMemberNames;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::image::testing::Library;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::services::document_validation::{
        FREE_FIELD_IN_TEXT, IMAGE_NOT_FOUND, INVALID_VALUE,
    };
    use crate::enterprise::services::fixtures::{ac_72, designed};

    struct World {
        repository: Arc<FakeTemplateRepository>,
        library: Library,
        members: FakeMemberNames,
        kind: CompanyKind,
        designed_format: bool,
    }

    impl World {
        fn new() -> Self {
            Self {
                repository: Arc::new(FakeTemplateRepository::default()),
                library: Library::default(),
                members: FakeMemberNames::default().with(company(), user(), "Ana"),
                kind: CompanyKind::GrainMerchant,
                designed_format: true,
            }
        }

        fn drafted(&self, definition: DocumentDefinition) -> Uuid {
            let versions = vec![draft(1, definition)];
            seed(&self.repository, company(), "Ficha", versions, false)
        }

        fn editor(&self) -> DraftEditor {
            DraftEditor::new(
                self.repository.clone(),
                Arc::new(
                    FakeCompanyDirectory::default()
                        .with(company(), self.kind)
                        .with(other_company(), self.kind),
                ),
                Arc::new(FakeFontCoverage::default()),
                self.designed_format,
            )
        }

        async fn preview(
            &self,
            actor: &Actor,
            id: Uuid,
            changes: Value,
        ) -> Result<PreviewDraftEditResponse, UseCaseError> {
            PreviewDraftEditUseCase::new(
                self.editor(),
                self.library.document_images(),
                Arc::new(self.members.clone()),
            )
            .handle(
                actor,
                PreviewDraftEditRequest {
                    id,
                    changes: serde_json::from_value(changes).unwrap(),
                },
            )
            .await
        }

        async fn edit(
            &self,
            actor: &Actor,
            id: Uuid,
            draft: DraftIdentity,
            changes: Value,
        ) -> Result<EditTemplateDraftResponse, UseCaseError> {
            EditTemplateDraftUseCase::new(self.editor())
                .handle(
                    actor,
                    EditTemplateDraftRequest {
                        id,
                        draft,
                        changes: serde_json::from_value(changes).unwrap(),
                    },
                )
                .await
        }

        fn identity(&self, id: Uuid) -> DraftIdentity {
            let draft = self.repository.state(id).unwrap().draft.unwrap();
            draft.identity().unwrap()
        }
    }

    fn insertion(text: &str) -> Value {
        json!([{ "op": "insert_block", "position": 0, "block": {
            "type": "paragraph", "align": "left", "content": [{ "type": "text", "text": text }]
        } }])
    }

    fn details(error: UseCaseError) -> Vec<(String, String)> {
        match error {
            UseCaseError::Detailed(detailed) => detailed
                .details
                .into_iter()
                .map(|item| (item.path, item.message))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    #[tokio::test]
    async fn saves_exactly_what_its_preview_showed_and_marks_the_draft() {
        let world = World::new();
        let id = world.drafted(ac_72());
        let preview = world
            .preview(&assistant(), id, insertion("Novo texto"))
            .await
            .unwrap();
        assert_eq!(
            world.identity(id),
            preview.draft,
            "the preview saves nothing"
        );
        assert!(world.repository.actions().is_empty());

        let saved = world
            .edit(&assistant(), id, preview.draft, insertion("Novo texto"))
            .await
            .unwrap();
        assert_eq!((saved.id, saved.number, saved.row_version), (id, 1, 2));
        let draft = world.repository.state(id).unwrap().draft.unwrap();
        assert!(draft.edited_by_assistant);
        assert_eq!(draft.definition.body.len(), ac_72().body.len() + 1);
        let written =
            crate::application::definition::json::document_definition_json(&draft.definition);
        assert_eq!(preview.changes[0].after.as_ref(), Some(&written["body"][0]));

        let actions = world.repository.actions();
        assert_eq!(actions.len(), 1);
        let event = serde_json::to_value(actions[0].envelope())
            .unwrap()
            .to_string();
        assert!(event.contains("printable_forms.template.draft.edit"));
        assert!(event.contains("\"changes\":1"));
        assert!(!event.contains("Novo texto"), "{event}");
    }

    #[tokio::test]
    async fn another_content_of_the_draft_is_a_conflict_and_saves_nothing() {
        let world = World::new();
        let id = world.drafted(ac_72());
        let read = world.identity(id);
        let stale = [
            DraftIdentity {
                number: 2,
                ..read.clone()
            },
            DraftIdentity {
                row_version: 2,
                ..read.clone()
            },
            DraftIdentity {
                definition_hash: "0".repeat(64),
                ..read.clone()
            },
        ];
        for identity in stale {
            let error = world
                .edit(&assistant(), id, identity, insertion("Novo"))
                .await
                .unwrap_err();
            assert_eq!(code(&error), "conflict");
        }
        assert_eq!(world.identity(id), read);
        assert!(world.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_preview_says_who_changed_the_draft_last() {
        let mut world = World::new();
        let another = Uuid::from_u128(0xA1);
        world.members = world.members.clone().with(company(), another, "Bruno");
        let mine = world.drafted(ac_72());
        let of = |by: u128| TemplateVersion {
            updated_by: Uuid::from_u128(by),
            ..draft(1, ac_72())
        };
        let theirs = seed(&world.repository, company(), "Outra", vec![of(0xA1)], false);
        let gone = seed(
            &world.repository,
            company(),
            "Mais uma",
            vec![of(0xA2)],
            false,
        );
        for (id, by_another, name) in [
            (mine, false, Some("Ana")),
            (theirs, true, Some("Bruno")),
            (gone, true, None),
        ] {
            let preview = world
                .preview(&assistant(), id, insertion("Novo"))
                .await
                .unwrap();
            assert_eq!(preview.updated_by_another, by_another);
            assert_eq!(preview.updated_by_name.as_deref(), name);
        }
        world.members = FakeMemberNames::failing();
        assert!(
            world
                .preview(&assistant(), mine, insertion("Novo"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn both_validate_the_result_as_a_saved_draft() {
        let world = World::new();
        let id = world.drafted(ac_72());
        let field = ac_72().free_fields[0].id.as_str().to_string();
        let removal = json!([{ "op": "remove_free_field", "id": field }]);
        let bad_block = json!([{ "op": "insert_block", "position": 0,
                                 "block": { "type": "html", "html": "<b>" } }]);
        for (changes, path, message) in [
            (removal, "", FREE_FIELD_IN_TEXT),
            (bad_block, "body.0", INVALID_VALUE),
        ] {
            let previewed = details(
                world
                    .preview(&assistant(), id, changes.clone())
                    .await
                    .unwrap_err(),
            );
            let identity = world.identity(id);
            let edited = details(
                world
                    .edit(&assistant(), id, identity, changes)
                    .await
                    .unwrap_err(),
            );
            assert_eq!(previewed, edited);
            assert!(previewed[0].0.starts_with(path), "{previewed:?}");
            assert_eq!(previewed[0].1, message);
        }
        assert!(world.repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_image_the_company_does_not_have_is_refused_in_both() {
        let world = World::new();
        let id = world.drafted(DocumentDefinition::empty().into_designed());
        let image = |number: u128| {
            json!([{ "op": "insert_block", "position": 0, "block": {
                "type": "image", "image_id": Uuid::from_u128(number), "width_mm": 60,
                "align": "center"
            } }])
        };
        world
            .library
            .add(other_company(), 21, ImagePurpose::Image)
            .await;
        world
            .repository
            .seed_image(other_company(), Uuid::from_u128(21), ImagePurpose::Image);
        let previewed = world
            .preview(&assistant(), id, image(21))
            .await
            .unwrap_err();
        let identity = world.identity(id);
        let edited = world
            .edit(&assistant(), id, identity.clone(), image(21))
            .await
            .unwrap_err();
        for error in [previewed, edited] {
            assert_eq!(details(error)[0].1, IMAGE_NOT_FOUND);
        }

        world.library.add(company(), 22, ImagePurpose::Image).await;
        world
            .repository
            .seed_image(company(), Uuid::from_u128(22), ImagePurpose::Image);
        assert!(world.preview(&assistant(), id, image(22)).await.is_ok());
        assert!(
            world
                .edit(&assistant(), id, identity, image(22))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn only_a_document_of_the_company_with_a_draft_is_edited() {
        let world = World::new();
        let versions = || vec![draft(1, ac_72())];
        let foreign = seed(
            &world.repository,
            other_company(),
            "Ficha",
            versions(),
            false,
        );
        let form = seed_form(&world.repository, "Formulário", versions());
        let published = vec![published(1, ac_72())];
        let undrafted = seed(&world.repository, company(), "Publicado", published, false);
        let identity = world.identity(foreign);
        for id in [foreign, form, undrafted, Uuid::now_v7()] {
            let previewed = world
                .preview(&assistant(), id, insertion("Novo"))
                .await
                .unwrap_err();
            let edited = world
                .edit(&assistant(), id, identity.clone(), insertion("Novo"))
                .await
                .unwrap_err();
            assert_eq!(
                (code(&previewed), code(&edited)),
                ("not_found", "not_found")
            );
        }
    }

    #[tokio::test]
    async fn a_farm_never_gets_a_purchase_contract_through_a_change() {
        let mut world = World::new();
        world.kind = CompanyKind::Farm;
        let id = world.drafted(DocumentDefinition::empty());
        let source = json!([{ "op": "set_data_source", "data_source": "purchase_contract",
                              "partner_role": "seller" }]);
        let error = world.preview(&assistant(), id, source).await.unwrap_err();
        assert_eq!(code(&error), "not_found");
    }

    #[tokio::test]
    async fn needs_manage_and_waits_for_the_designed_format() {
        let mut world = World::new();
        let id = world.drafted(designed());
        let identity = world.identity(id);
        for actor in [issuer(), reader(), reading_assistant(), integration()] {
            let previewed = world.preview(&actor, id, insertion("Novo")).await;
            let edited = world
                .edit(&actor, id, identity.clone(), insertion("Novo"))
                .await;
            assert_eq!(code(&previewed.unwrap_err()), "forbidden");
            assert_eq!(code(&edited.unwrap_err()), "forbidden");
        }
        world.designed_format = false;
        let previewed = world.preview(&assistant(), id, insertion("Novo")).await;
        let edited = world
            .edit(&assistant(), id, identity, insertion("Novo"))
            .await;
        assert_eq!(code(&previewed.unwrap_err()), "forbidden");
        assert_eq!(code(&edited.unwrap_err()), "forbidden");
    }
}
