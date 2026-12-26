use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::TryStreamExt;
use shared_kernel::print_image::{PrintFormat, StoredImage};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Detailed, DetailedStatus, PathMessage, UseCaseError};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::image_keys;
use crate::application::definition::check::{DefinitionRoute, invalid_definition};
use crate::application::ports::company_logo_source::{
    CompanyLogo, CompanyLogoSource, FoundLogo, ImageFile,
};
use crate::application::ports::document_pages::{ISSUE_WAIT, ImagesTurn, PREVIEW_WAIT};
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
/// How many documents of the whole process may have their images in memory.
const DOCUMENTS_AT_ONCE: usize = 4;
const LOGO_PATH: &str = "header.logo";
pub const TEMPLATE_IMAGE_LOST: &str =
    "Uma imagem deste modelo não foi encontrada. Avise quem edita os modelos da companhia.";
pub const COMPANY_LOGO_LOST: &str =
    "O logotipo da companhia não foi encontrado. Envie-o de novo nas configurações da companhia.";
pub const COMPANY_WITHOUT_LOGO: &str =
    "A companhia não tem logotipo. Cadastre-o nas configurações da companhia.";

#[derive(Debug)]
struct Turns {
    all: Arc<Semaphore>,
    companies: Mutex<HashMap<Uuid, Weak<Semaphore>>>,
}

impl Turns {
    fn new() -> Self {
        Self {
            all: Arc::new(Semaphore::new(DOCUMENTS_AT_ONCE)),
            companies: Mutex::default(),
        }
    }

    /// One at a time per company, as its renders, so no company takes every turn.
    fn of(&self, company_id: Uuid) -> Arc<Semaphore> {
        let mut companies = self
            .companies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        companies.retain(|_, turn| turn.strong_count() > 0);
        if let Some(turn) = companies.get(&company_id).and_then(Weak::upgrade) {
            return turn;
        }
        let turn = Arc::new(Semaphore::new(1));
        companies.insert(company_id, Arc::downgrade(&turn));
        turn
    }

    async fn take(&self, company_id: Uuid, wait: Duration) -> Option<ImagesTurn> {
        let started = Instant::now();
        let held = async {
            let company = self.of(company_id).acquire_owned().await.ok()?;
            let any = Arc::clone(&self.all).acquire_owned().await.ok()?;
            Some([company, any])
        };
        let held = tokio::time::timeout(wait, held).await.ok()??;
        Some(ImagesTurn {
            held: Some(held),
            waited: started.elapsed(),
        })
    }
}

#[derive(Debug)]
pub struct LoadedImages {
    pub pages: PageImages,
    pub turn: ImagesTurn,
}

/// The images a document draws, looked up in the company at every render (ADR 0035 A3.13).
#[derive(Clone)]
pub struct DocumentImages {
    images: Arc<dyn ImageRepository>,
    company_logos: Arc<dyn CompanyLogoSource>,
    file_storage: Arc<dyn FileStorage>,
    turns: Arc<Turns>,
}

enum Loaded {
    Whole(LoadedImages),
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
            turns: Arc::new(Turns::new()),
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
    ) -> Result<LoadedImages, UseCaseError> {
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
    ) -> Result<LoadedImages, UseCaseError> {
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
        if definition.image_ids().is_empty()
            && definition.header_logo() != Some(HeaderLogo::Company)
        {
            let pages = PageImages {
                logo: PageLogo::Empty,
                ..PageImages::default()
            };
            return Ok(Loaded::Whole(LoadedImages {
                pages,
                turn: ImagesTurn::default(),
            }));
        }
        let wait = match file {
            ImageFile::Preview => PREVIEW_WAIT,
            ImageFile::Print => ISSUE_WAIT,
        };
        let Some(turn) = self.turns.take(company_id, wait).await else {
            tracing::warn!(%company_id, "too many documents with images are being prepared");
            return Err(render_busy());
        };
        let read = self.read(company_id, definition, found, file);
        match tokio::time::timeout(READ_TIMEOUT, read).await {
            Ok(Ok(Ok(pages))) => Ok(Loaded::Whole(LoadedImages { pages, turn })),
            Ok(Ok(Err(lost))) => Ok(Loaded::Lost(lost)),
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
    ) -> Result<Result<PageImages, Vec<PathMessage>>, UseCaseError> {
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
            Ok(Ok(images))
        } else {
            Ok(Err(lost))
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use shared_kernel::print_image::ImagePurpose;
    use shared_kernel::storage::{ByteStream, InMemoryFileStorage, StoredFile};

    use super::*;
    use crate::application::usecases::image::testing::{Library, company_logo, printed};
    use crate::application::usecases::template::testing::{company, other_company};
    use crate::enterprise::services::document_validation::IMAGES_TOO_HEAVY;
    use crate::enterprise::services::fixtures::{ac_72, designed, with_company_logo};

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
            .unwrap()
            .pages;
        let print = images
            .for_version(company(), &designed(), ImageFile::Print)
            .await
            .unwrap()
            .pages;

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

        let none = load().await.unwrap().pages;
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
        let found = load().await.unwrap().pages;
        assert_eq!(found.company_logo_sha256, Some(expected.sha256));
        assert_eq!(logo_warning(&definition, &found), None);
        assert_eq!(found.files().len(), 1);

        library.logos.set(company(), FoundLogo::WithoutFile);
        assert_eq!(refusal(load().await).0, COMPANY_LOGO_LOST);
    }

    /// Counts the documents being read and holds each file for a moment.
    struct Slow {
        inner: Arc<InMemoryFileStorage>,
        open: AtomicUsize,
        most: AtomicUsize,
    }

    #[async_trait]
    impl FileStorage for Slow {
        async fn put(&self, key: &str, body: ByteStream) -> Result<(), UseCaseError> {
            self.inner.put(key, body).await
        }

        async fn get(&self, key: &str) -> Result<Option<StoredFile>, UseCaseError> {
            let open = self.open.fetch_add(1, Ordering::SeqCst) + 1;
            self.most.fetch_max(open, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(30)).await;
            self.open.fetch_sub(1, Ordering::SeqCst);
            self.inner.get(key).await
        }

        async fn delete(&self, key: &str) -> Result<(), UseCaseError> {
            self.inner.delete(key).await
        }

        async fn delete_prefix(&self, prefix: &str) -> Result<u64, UseCaseError> {
            self.inner.delete_prefix(prefix).await
        }
    }

    #[tokio::test]
    async fn at_most_four_documents_and_one_per_company_have_their_images_open() {
        let company = |index: usize, several: bool| {
            Uuid::from_u128(if several { index as u128 + 1 } else { 1 })
        };
        for (several, most) in [(true, DOCUMENTS_AT_ONCE), (false, 1)] {
            let library = Library::default();
            for index in 0..if several { 12 } else { 1 } {
                let id = company(index, several);
                library.add(id, 11, ImagePurpose::Image).await;
                library.add(id, 12, ImagePurpose::Logo).await;
            }
            let storage = Arc::new(Slow {
                inner: library.storage.clone(),
                open: AtomicUsize::new(0),
                most: AtomicUsize::new(0),
            });
            let images = DocumentImages::new(
                library.images.clone(),
                library.logos.clone(),
                storage.clone(),
            );
            let held = Arc::new(AtomicUsize::new(0));
            let waiting = (0..12).map(|index| {
                let (images, held) = (images.clone(), held.clone());
                let id = company(index, several);
                tokio::spawn(async move {
                    let loaded = images
                        .for_version(id, &designed(), ImageFile::Print)
                        .await
                        .unwrap();
                    let now = held.fetch_add(1, Ordering::SeqCst) + 1;
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    held.fetch_sub(1, Ordering::SeqCst);
                    drop(loaded);
                    now
                })
            });
            let waiting: Vec<_> = waiting.collect();
            for issue in waiting {
                assert!(issue.await.unwrap() <= most);
            }
            assert_eq!(storage.most.load(Ordering::SeqCst), most);
        }
    }

    #[tokio::test]
    async fn a_preview_that_gets_no_turn_in_its_wait_is_busy_and_one_without_images_needs_none() {
        let library = library(company()).await;
        let images = library.document_images();
        let print = ImageFile::Print;
        let held = images.for_version(company(), &designed(), print).await;

        let busy = images.for_template(company(), &designed(), PREVIEW).await;
        let text = images.for_template(company(), &ac_72(), PREVIEW).await;

        let Some(UseCaseError::Detailed(busy)) = busy.err() else {
            panic!("previewed");
        };
        assert_eq!(busy.code, "render_busy");
        assert!(text.unwrap().turn.held.is_none());
        let waited = held.unwrap().turn;
        assert!(waited.held.is_some());
        drop(waited);
        let next = images.for_template(company(), &designed(), PREVIEW).await;
        assert!(next.is_ok());
    }
}
