use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::TryStreamExt;
use shared_kernel::print_image::{PrintFormat, StoredImage};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use super::image_keys;
use crate::application::definition::check::{DefinitionRoute, invalid_definition};
use crate::application::ports::company_logo_source::{
    CompanyLogo, CompanyLogoSource, FoundLogo, ImageFile,
};
use crate::application::repositories::image_repository::ImageRepository;
use crate::application::usecases::template::render_busy;
use crate::enterprise::entities::template_image::TemplateImage;
use crate::enterprise::services::document_validation::{
    IMAGE_NOT_FOUND, LibraryImage, refused_images,
};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::document_design::HeaderLogo;
use crate::enterprise::value_objects::page_images::{PageImage, PageImages, PageLogo};

const READ_TIMEOUT: Duration = Duration::from_secs(10);
const LOGO_PATH: &str = "header.logo";
pub const TEMPLATE_IMAGE_LOST: &str =
    "Uma imagem deste modelo não foi encontrada. Avise quem edita os modelos da companhia.";
pub const COMPANY_LOGO_LOST: &str =
    "O logotipo da companhia não foi encontrado. Envie-o de novo nas configurações da companhia.";
pub const COMPANY_WITHOUT_LOGO: &str =
    "A companhia não tem logotipo. Cadastre-o nas configurações da companhia.";

/// The images a document draws, looked up in the company at every render (ADR 0035 A3.13).
#[derive(Clone)]
pub struct DocumentImages {
    images: Arc<dyn ImageRepository>,
    company_logos: Arc<dyn CompanyLogoSource>,
    file_storage: Arc<dyn FileStorage>,
}

enum Loaded {
    Whole(PageImages),
    Lost(Vec<PathMessage>),
}

impl DocumentImages {
    pub fn new(
        images: Arc<dyn ImageRepository>,
        company_logos: Arc<dyn CompanyLogoSource>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            images,
            company_logos,
            file_storage,
        }
    }

    async fn find(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
    ) -> Result<Vec<TemplateImage>, UseCaseError> {
        let ids: Vec<Uuid> = definition
            .image_ids()
            .into_iter()
            .map(|(_, id, _)| id)
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self.images.find_many(company_id, &ids).await?)
    }

    /// Refuses an image that isn't the company's or isn't for that place, and files too heavy.
    pub async fn check(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
        route: DefinitionRoute<'_>,
    ) -> Result<Vec<TemplateImage>, UseCaseError> {
        let found = self.find(company_id, definition).await?;
        let library: HashMap<Uuid, LibraryImage> = found
            .iter()
            .map(|image| {
                let library = LibraryImage {
                    purpose: image.purpose,
                    size_bytes: image.size_bytes,
                };
                (image.id, library)
            })
            .collect();
        let refused = refused_images(definition, &library);
        if refused.is_empty() {
            Ok(found)
        } else {
            Err(invalid_definition(refused, route))
        }
    }

    /// The small files, for the preview and the publication of a template.
    pub async fn for_template(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
        route: DefinitionRoute<'_>,
    ) -> Result<PageImages, UseCaseError> {
        let found = self.check(company_id, definition, route).await?;
        match self
            .load(company_id, definition, &found, ImageFile::Preview)
            .await?
        {
            Loaded::Whole(images) => Ok(images),
            Loaded::Lost(details) => Err(invalid_definition(details, route)),
        }
    }

    /// For a published version, whose images were checked at its publication.
    pub async fn for_version(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
        file: ImageFile,
    ) -> Result<PageImages, UseCaseError> {
        let found = self.find(company_id, definition).await?;
        match self.load(company_id, definition, &found, file).await? {
            Loaded::Whole(images) => Ok(images),
            Loaded::Lost(details) => {
                let message = if details.iter().any(|detail| detail.path == LOGO_PATH) {
                    COMPANY_LOGO_LOST
                } else {
                    TEMPLATE_IMAGE_LOST
                };
                Err(Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", message).into())
            }
        }
    }

    async fn load(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
        found: &[TemplateImage],
        file: ImageFile,
    ) -> Result<Loaded, UseCaseError> {
        let read = self.read(company_id, definition, found, file);
        match tokio::time::timeout(READ_TIMEOUT, read).await {
            Ok(Ok(loaded)) => Ok(loaded),
            Ok(Err(_)) | Err(_) => {
                tracing::warn!(%company_id, "the images of a document could not be read");
                Err(render_busy())
            }
        }
    }

    async fn read(
        &self,
        company_id: Uuid,
        definition: &DocumentDefinition,
        found: &[TemplateImage],
        file: ImageFile,
    ) -> Result<Loaded, UseCaseError> {
        let mut images = PageImages::default();
        let mut lost = Vec::new();
        match definition.header_logo() {
            Some(HeaderLogo::Company) => {
                match self.company_logos.current(company_id, file).await? {
                    FoundLogo::None => images.logo = PageLogo::Empty,
                    FoundLogo::Found(logo) => match page_logo(&logo, file) {
                        Some(page) => {
                            images.logo = PageLogo::Printed(page);
                            images.company_logo_sha256 = Some(logo.sha256);
                        }
                        None => lost.push(PathMessage::new(LOGO_PATH, COMPANY_LOGO_LOST)),
                    },
                    FoundLogo::WithoutFile => {
                        lost.push(PathMessage::new(LOGO_PATH, COMPANY_LOGO_LOST));
                    }
                }
            }
            Some(HeaderLogo::Template(None)) => images.logo = PageLogo::Empty,
            Some(HeaderLogo::Template(Some(_)) | HeaderLogo::None) | None => {}
        }
        for (path, id, purpose) in definition.image_ids() {
            if images.find(id).is_some() {
                continue;
            }
            let image = found
                .iter()
                .find(|image| image.id == id && image.purpose == purpose);
            let page = match image {
                Some(image) => self.page_image(image, file).await?,
                None => None,
            };
            match page {
                Some(page) if path.starts_with(LOGO_PATH) => images.logo = PageLogo::Printed(page),
                Some(page) => images.body.push((id, page)),
                None => {
                    tracing::error!(%company_id, image_id = %id, "an image of a document is lost");
                    lost.push(PathMessage::new(path, IMAGE_NOT_FOUND));
                }
            }
        }
        if lost.is_empty() {
            Ok(Loaded::Whole(images))
        } else {
            Ok(Loaded::Lost(lost))
        }
    }

    async fn page_image(
        &self,
        image: &TemplateImage,
        file: ImageFile,
    ) -> Result<Option<PageImage>, UseCaseError> {
        let [print, preview] = image_keys(image.company_id, image.file_id);
        let key = match file {
            ImageFile::Preview => preview,
            ImageFile::Print => print,
        };
        let Some(stored) = self.file_storage.get(&key).await? else {
            return Ok(None);
        };
        let chunks: Vec<Bytes> = stored.body.try_collect().await?;
        Ok(
            stored_image(file, image.format, chunks.concat().into(), &image.sha256).map(|file| {
                PageImage {
                    width_px: image.width_px,
                    height_px: image.height_px,
                    file,
                }
            }),
        )
    }
}

fn stored_image(
    file: ImageFile,
    format: PrintFormat,
    bytes: Bytes,
    sha256: &[u8],
) -> Option<StoredImage> {
    match file {
        ImageFile::Preview => StoredImage::preview(format, bytes),
        ImageFile::Print => StoredImage::print(format, bytes, sha256),
    }
}

fn page_logo(logo: &CompanyLogo, file: ImageFile) -> Option<PageImage> {
    let stored = stored_image(file, logo.format, logo.file.clone(), &logo.sha256)?;
    Some(PageImage {
        width_px: logo.width_px,
        height_px: logo.height_px,
        file: stored,
    })
}

/// What the builder says of a header whose company has no logo; nothing is refused.
pub fn logo_warning(definition: &DocumentDefinition, images: &PageImages) -> Option<PathMessage> {
    let without = definition.header_logo() == Some(HeaderLogo::Company)
        && images.company_logo_sha256.is_none();
    without.then(|| PathMessage::new(LOGO_PATH, COMPANY_WITHOUT_LOGO))
}

#[cfg(test)]
mod tests {
    use shared_kernel::print_image::ImagePurpose;

    use super::*;
    use crate::application::usecases::image::testing::{Library, company_logo, printed};
    use crate::application::usecases::template::testing::{company, other_company};
    use crate::enterprise::services::document_validation::IMAGES_TOO_HEAVY;
    use crate::enterprise::services::fixtures::{designed, with_company_logo};

    fn refusal<T>(result: Result<T, UseCaseError>) -> (String, Vec<String>) {
        match result.err() {
            Some(UseCaseError::Detailed(detailed)) => {
                assert_eq!(detailed.status, DetailedStatus::UnprocessableEntity);
                assert_eq!(detailed.code, "invalid");
                let paths = detailed.details.into_iter().map(|detail| detail.path);
                (detailed.message, paths.collect())
            }
            other => panic!("{other:?}"),
        }
    }

    async fn library(company_id: Uuid) -> Library {
        let library = Library::default();
        library.add(company_id, 11, ImagePurpose::Image).await;
        library.add(company_id, 12, ImagePurpose::Logo).await;
        library
    }

    const PREVIEW: DefinitionRoute<'_> = DefinitionRoute::BuilderPreview;

    #[tokio::test]
    async fn loads_the_file_asked_of_each_image_of_the_company() {
        let library = library(company()).await;
        let images = library.document_images();

        let small = images
            .for_template(company(), &designed(), PREVIEW)
            .await
            .unwrap();
        let print = images
            .for_version(company(), &designed(), ImageFile::Print)
            .await
            .unwrap();

        for loaded in [&small, &print] {
            assert_eq!(loaded.files().len(), 2);
            assert_eq!(loaded.find(Uuid::from_u128(11)).unwrap().0, 1);
            assert_eq!(loaded.company_logo_sha256, None);
        }
        let stored = library.images.images.lock().unwrap()[0].clone();
        let (_, body) = print.find(stored.id).unwrap();
        assert_eq!(body.file.len(), stored.size_bytes);
        assert_eq!(
            (body.width_px, body.height_px),
            (stored.width_px, stored.height_px)
        );
    }

    #[tokio::test]
    async fn an_image_of_another_company_is_refused_at_every_lookup() {
        let images = library(other_company()).await.document_images();
        let both = ["header.logo.logo_id", "body.0.image_id"].map(str::to_string);

        let checked = images.check(company(), &designed(), PREVIEW).await;
        let previewed = images.for_template(company(), &designed(), PREVIEW).await;
        for refused in [refusal(checked), refusal(previewed)] {
            assert_eq!(refused, (IMAGE_NOT_FOUND.to_string(), both.to_vec()));
        }
        for file in [ImageFile::Preview, ImageFile::Print] {
            let refused = refusal(images.for_version(company(), &designed(), file).await);
            assert_eq!(refused, (TEMPLATE_IMAGE_LOST.to_string(), Vec::new()));
        }
    }

    #[tokio::test]
    async fn an_image_for_the_other_place_is_refused_at_every_lookup() {
        let library = Library::default();
        library.add(company(), 11, ImagePurpose::Logo).await;
        library.add(company(), 12, ImagePurpose::Image).await;
        let images = library.document_images();

        let previewed = refusal(images.for_template(company(), &designed(), PREVIEW).await);
        assert_eq!(previewed.1, ["header.logo.logo_id", "body.0.image_id"]);
        let print = ImageFile::Print;
        let issued = refusal(images.for_version(company(), &designed(), print).await);
        assert_eq!(issued.0, TEMPLATE_IMAGE_LOST);
    }

    #[tokio::test]
    async fn a_missing_or_changed_file_is_an_error_with_its_text() {
        let library = library(company()).await;
        let images = library.document_images();
        let stored = library.images.images.lock().unwrap()[0].clone();
        let [key, preview] = image_keys(company(), stored.file_id);

        let svg = Bytes::from_static(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>");
        library.put(&key, svg.clone()).await;
        let print = ImageFile::Print;
        let changed = refusal(images.for_version(company(), &designed(), print).await);
        assert_eq!(changed.0, TEMPLATE_IMAGE_LOST);

        library.put(&preview, svg).await;
        let changed = refusal(images.for_template(company(), &designed(), PREVIEW).await);
        assert_eq!(changed.1, ["body.0.image_id"]);
        library.storage.delete(&preview).await.unwrap();
        let missing = refusal(images.for_template(company(), &designed(), PREVIEW).await);
        assert_eq!(missing, changed);
        assert_eq!(missing.0, IMAGE_NOT_FOUND);
    }

    #[tokio::test]
    async fn images_too_heavy_together_are_refused_before_their_files_are_read() {
        let library = library(company()).await;
        library.images.images.lock().unwrap()[0].size_bytes = 6 * 1024 * 1024;

        let images = library.document_images();
        let refused = refusal(images.for_template(company(), &designed(), PREVIEW).await);

        assert_eq!(
            refused,
            (IMAGES_TOO_HEAVY.to_string(), vec!["body".to_string()])
        );
    }

    #[tokio::test]
    async fn the_company_logo_is_the_current_one_none_or_an_error_without_its_file() {
        let library = Library::default();
        let images = library.document_images();
        let definition = with_company_logo();
        let load = || images.for_version(company(), &definition, ImageFile::Print);

        let none = load().await.unwrap();
        assert_eq!(none.logo, PageLogo::Empty);
        let warning = logo_warning(&definition, &none).unwrap();
        assert_eq!(
            (warning.path.as_str(), warning.message.as_str()),
            ("header.logo", COMPANY_WITHOUT_LOGO)
        );

        let logo = company_logo(&printed(90, 60, ImagePurpose::Logo).await);
        let FoundLogo::Found(expected) = logo.clone() else {
            panic!("{logo:?}");
        };
        library.logos.set(company(), logo);
        let found = load().await.unwrap();
        assert_eq!(found.company_logo_sha256, Some(expected.sha256));
        assert_eq!(logo_warning(&definition, &found), None);
        assert_eq!(found.files().len(), 1);

        library.logos.set(company(), FoundLogo::WithoutFile);
        assert_eq!(refusal(load().await).0, COMPANY_LOGO_LOST);
    }
}
