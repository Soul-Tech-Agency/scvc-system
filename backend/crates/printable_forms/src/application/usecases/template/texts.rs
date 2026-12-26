use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, Detailed, DetailedStatus, UseCaseError};
use uuid::Uuid;

use super::{by_assistant, require_manage_draft};
use crate::application::repositories::template_repository::{TemplateRepository, TemplateTexts};

pub const MAX_IDS: usize = 100;
pub const MAX_BYTES: usize = 900 * 1024;
const TEMPLATES_AT_A_TIME: usize = 10;
pub const BAD_IDS: &str = "Informe de 1 a 100 modelos.";
const BYTES_AROUND_A_TEMPLATE: usize = 80;

pub struct GetTemplateTextsRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AnsweredTexts {
    pub id: Uuid,
    /// `None` when they didn't fit in this answer.
    pub texts: Option<Vec<String>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct GetTemplateTextsResponse {
    pub data: Vec<AnsweredTexts>,
}

pub struct GetTemplateTextsUseCase {
    template_repository: Arc<dyn TemplateRepository>,
    max_bytes: usize,
}

fn bytes_of(text: &str) -> usize {
    serde_json::to_string(text).map_or(usize::MAX / 2, |json| json.len() + 1)
}

fn texts_of(template: TemplateTexts) -> BTreeSet<String> {
    let mut texts: BTreeSet<String> = template
        .definitions
        .iter()
        .flat_map(|definition| definition.joined_texts())
        .chain(template.image_names)
        .collect();
    texts.insert(template.name);
    texts
}

impl GetTemplateTextsUseCase {
    pub fn new(template_repository: Arc<dyn TemplateRepository>) -> Self {
        Self {
            template_repository,
            max_bytes: MAX_BYTES,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTemplateTextsRequest,
    ) -> Result<GetTemplateTextsResponse, UseCaseError> {
        if !by_assistant(actor) {
            return Err(UseCaseError::NotFound("route"));
        }
        require_manage_draft(actor)?;
        if request.ids.is_empty() || request.ids.len() > MAX_IDS {
            return Err(
                Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", BAD_IDS)
                    .with_field("ids")
                    .into(),
            );
        }
        let mut ids = request.ids;
        ids.sort_unstable();
        ids.dedup();
        let mut room = self.max_bytes;
        let mut data = Vec::new();
        let mut groups = ids.chunks(TEMPLATES_AT_A_TIME);
        for group in groups.by_ref() {
            let found = self
                .template_repository
                .texts(actor.company_id(), group)
                .await?;
            data.extend(found.into_iter().map(|template| {
                let id = template.id;
                let texts = texts_of(template);
                let bytes = texts.iter().fold(BYTES_AROUND_A_TEMPLATE, |sum, text| {
                    sum.saturating_add(bytes_of(text))
                });
                let fits = bytes <= room;
                if fits {
                    room -= bytes;
                }
                AnsweredTexts {
                    id,
                    texts: fits.then(|| texts.into_iter().collect()),
                }
            }));
            let answered = |fitted: bool| {
                data.iter()
                    .any(|template| template.texts.is_some() == fitted)
            };
            if answered(true) && answered(false) {
                break;
            }
        }
        let rest: Vec<Uuid> = groups.flatten().copied().collect();
        if !rest.is_empty() {
            let known = self
                .template_repository
                .documents_among(actor.company_id(), &rest)
                .await?;
            data.extend(
                known
                    .into_iter()
                    .map(|id| AnsweredTexts { id, texts: None }),
            );
        }
        Ok(GetTemplateTextsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
    use crate::application::usecases::template::testing::*;
    use crate::enterprise::value_objects::document_definition::{
        Align, BodyBlock, DocumentDefinition, Inline, Marks,
    };

    fn saying(text: &str) -> DocumentDefinition {
        DocumentDefinition {
            body: vec![BodyBlock::Paragraph {
                align: Align::Left,
                content: vec![Inline::Text {
                    text: text.to_string(),
                    marks: Marks::default(),
                }],
            }],
            ..DocumentDefinition::empty()
        }
    }

    async fn answered(
        repository: &Arc<FakeTemplateRepository>,
        max_bytes: usize,
        ids: Vec<Uuid>,
    ) -> Vec<AnsweredTexts> {
        let usecase = GetTemplateTextsUseCase {
            template_repository: repository.clone(),
            max_bytes,
        };
        usecase
            .handle(&assistant(), GetTemplateTextsRequest { ids })
            .await
            .unwrap()
            .data
    }

    #[tokio::test]
    async fn answers_the_name_the_draft_and_the_newest_published_version_once_each() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let versions = vec![
            published(1, saying("Antigo")),
            published(2, saying("Em uso")),
            draft(3, saying("Em uso")),
        ];
        let same = seed(&repository, company(), "Contrato", versions, false);
        let versions = vec![published(1, saying("Em uso")), draft(2, saying("Novo"))];
        let changed = seed(&repository, company(), "Recibo", versions, true);
        let texts = |id: Uuid, found: &[AnsweredTexts]| {
            let of_id = found.iter().find(|template| template.id == id).unwrap();
            of_id.texts.clone().unwrap()
        };
        let found = answered(&repository, MAX_BYTES, vec![same, changed]).await;
        assert_eq!(texts(same, &found), ["Contrato", "Em uso"]);
        assert_eq!(texts(changed, &found), ["Em uso", "Novo", "Recibo"]);
    }

    #[tokio::test]
    async fn a_form_another_companys_template_and_an_unknown_id_are_absent() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let form = seed_form(&repository, "Ficha", vec![draft(1, saying("a"))]);
        let versions = vec![draft(1, saying("b"))];
        let foreign = seed(&repository, other_company(), "Alheio", versions, false);
        let ids = vec![form, foreign, Uuid::now_v7()];
        assert_eq!(answered(&repository, MAX_BYTES, ids).await, []);
    }

    #[tokio::test]
    async fn a_template_that_does_not_fit_is_marked_and_the_others_are_answered() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let mut ids = Vec::new();
        for (name, text) in [("Um", "a".repeat(100)), ("Dois", "\"".repeat(600))] {
            let versions = vec![draft(1, saying(&text))];
            ids.push(seed(&repository, company(), name, versions, false));
        }
        let versions = vec![draft(1, saying("curto"))];
        ids.push(seed(&repository, company(), "Tres", versions, false));
        let found = answered(&repository, 1_000, ids.clone()).await;
        let fitted: Vec<(Uuid, bool)> = found
            .iter()
            .map(|template| (template.id, template.texts.is_some()))
            .collect();
        assert_eq!(fitted, [(ids[0], true), (ids[1], false), (ids[2], true)]);
    }

    #[tokio::test]
    async fn the_templates_after_a_full_answer_are_marked_and_every_one_is_answered_in_the_end() {
        let repository = Arc::new(FakeTemplateRepository::default());
        let mut ids = Vec::new();
        for index in 0..35 {
            let size = if index < 12 { 5_000 } else { 200 };
            let versions = vec![draft(1, saying(&"a".repeat(size)))];
            let name = format!("Modelo {index}");
            ids.push(seed(&repository, company(), &name, versions, false));
        }
        let form = seed_form(&repository, "Ficha", vec![draft(1, saying("a"))]);
        let mut pending = ids.clone();
        pending.extend([form, Uuid::now_v7()]);
        let mut read = Vec::new();
        let mut calls = 0;
        loop {
            let found = answered(&repository, 2_000, pending.clone()).await;
            calls += 1;
            assert!(found.is_sorted_by_key(|template| template.id));
            if calls == 1 {
                let known: Vec<Uuid> = found.iter().map(|template| template.id).collect();
                assert_eq!(known, ids);
            }
            let fitted = found.iter().filter(|template| template.texts.is_some());
            let before = read.len();
            read.extend(fitted.map(|template| template.id));
            pending.retain(|id| {
                let of_id = found.iter().find(|template| template.id == *id);
                of_id.is_some_and(|template| template.texts.is_none())
            });
            if read.len() == before {
                break;
            }
        }
        assert_eq!(read, ids[12..]);
        assert_eq!(pending, ids[..12]);
    }

    #[tokio::test]
    async fn refuses_no_id_and_more_than_a_hundred() {
        let usecase = GetTemplateTextsUseCase::new(Arc::new(FakeTemplateRepository::default()));
        for ids in [vec![], vec![Uuid::now_v7(); MAX_IDS + 1]] {
            let refused = usecase
                .handle(&assistant(), GetTemplateTextsRequest { ids })
                .await;
            assert_eq!(code(&refused.unwrap_err()), "invalid");
        }
    }

    #[tokio::test]
    async fn does_not_exist_for_a_person_or_a_key_and_asks_the_assistant_for_manage() {
        let usecase = GetTemplateTextsUseCase::new(Arc::new(FakeTemplateRepository::default()));
        for (actor, expected) in [
            (owner(), "not_found"),
            (manager(), "not_found"),
            (integration(), "not_found"),
            (reading_assistant(), "forbidden"),
        ] {
            let ids = vec![Uuid::now_v7()];
            let refused = usecase
                .handle(&actor, GetTemplateTextsRequest { ids })
                .await;
            assert_eq!(code(&refused.unwrap_err()), expected);
        }
    }
}
