use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use serde_json::json;
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::print_image::{ImagePurpose, PrintImage, busy, print_image};
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, CONTENTION, DomainError, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use crate::application::ports::clock::Clock;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::pdf_store::company_folder;
use crate::application::repositories::image_repository::{Added, ImageRepository};
use crate::application::usecases::template::require_manage;
use crate::enterprise::entities::template_image::{
    ImageName, MAX_IMAGES, TemplateImage, limit_reached,
};

pub struct UploadImageRequest {
    pub name: String,
    pub purpose: String,
    pub file: Bytes,
}

#[derive(Debug)]
pub struct UploadImageResponse {
    pub data: TemplateImage,
    pub already_sent: bool,
}

#[derive(Clone)]
pub struct UploadImageUseCase {
    images: Arc<dyn ImageRepository>,
    file_storage: Arc<dyn FileStorage>,
    company_directory: Arc<dyn CompanyDirectory>,
    clock: Arc<dyn Clock>,
}

fn purpose(value: &str) -> Result<ImagePurpose, DomainError> {
    ImagePurpose::parse(value).ok_or_else(|| DomainError::Invalid {
        field: "purpose",
        message: "Escolha se o arquivo é um logotipo ou uma imagem.".to_string(),
    })
}

/// The print file's key and the preview's.
fn keys(image: &TemplateImage) -> [String; 2] {
    let key = format!("{}{}", company_folder(image.company_id), image.file_id);
    let preview = format!("{key}.preview");
    [key, preview]
}

impl UploadImageUseCase {
    pub fn new(
        images: Arc<dyn ImageRepository>,
        file_storage: Arc<dyn FileStorage>,
        company_directory: Arc<dyn CompanyDirectory>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            images,
            file_storage,
            company_directory,
            clock,
        }
    }

    /// What is checked before the body is read. The limit counts again when the image is saved.
    pub async fn check(&self, actor: &Actor) -> Result<(), UseCaseError> {
        require_manage(actor)?;
        if self.images.count(actor.company_id()).await? >= MAX_IMAGES {
            return Err(limit_reached().into());
        }
        Ok(())
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UploadImageRequest,
    ) -> Result<UploadImageResponse, UseCaseError> {
        require_manage(actor)?;
        let uploaded_by = actor.caller().require_user()?;
        let name = ImageName::new(&request.name)?;
        let purpose = purpose(&request.purpose)?;
        let files = print_image(request.file, purpose).await?;
        let print = files.print();
        let image = TemplateImage {
            id: Uuid::now_v7(),
            company_id: actor.company_id(),
            file_id: Uuid::now_v7(),
            name,
            purpose,
            format: files.format(),
            width_px: print.width(),
            height_px: print.height(),
            size_bytes: print.bytes().len(),
            sha256: Sha256::digest(print.bytes()).to_vec(),
            uploaded_by,
            uploaded_at: self.clock.now(),
        };
        let action = ActionPerformed::new(
            actor,
            "printable_forms.image.upload",
            "template_image",
            image.id,
        )
        .after(json!({
            "file_id": image.file_id,
            "purpose": purpose.as_str(),
            "size_bytes": image.size_bytes,
        }));
        let usecase = self.clone();
        let saving = async move { usecase.save(image, &files, &action).await };
        tokio::spawn(saving.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?
    }

    /// Runs in a task of its own: a request dropped midway still ends in an image recorded or in
    /// nothing stored.
    async fn save(
        &self,
        image: TemplateImage,
        files: &PrintImage,
        action: &ActionPerformed,
    ) -> Result<UploadImageResponse, UseCaseError> {
        self.check_company(image.company_id).await?;
        if let Err(error) = self.store(&image, files).await {
            self.delete(&image).await;
            return Err(error);
        }
        let refusal = match self.images.add(&image, action).await {
            Ok(Added::Saved) => return Ok(sent(image)),
            Ok(Added::Same(same)) => {
                self.delete(&image).await;
                return Ok(UploadImageResponse {
                    data: same,
                    already_sent: true,
                });
            }
            Ok(Added::Full) => limit_reached().into(),
            Err(RepositoryError::Conflict(what)) if what == CONTENTION => busy(),
            Err(error) => match self.images.is_saved(image.company_id, image.id).await {
                Ok(true) => return Ok(sent(image)),
                Ok(false) => error.into(),
                Err(_) => {
                    tracing::warn!(
                        image_id = %image.id,
                        "could not tell whether a template's image was saved; its files are kept"
                    );
                    return Err(error.into());
                }
            },
        };
        self.delete(&image).await;
        Err(refusal)
    }

    /// The company may have been removed, and its purge may follow, while the image was sent.
    async fn check_company(&self, company_id: Uuid) -> Result<(), UseCaseError> {
        self.company_directory
            .kind(company_id)
            .await?
            .map(|_| ())
            .ok_or(UseCaseError::NotFound("company"))
    }

    async fn store(&self, image: &TemplateImage, files: &PrintImage) -> Result<(), UseCaseError> {
        for (key, file) in keys(image).iter().zip([files.print(), files.preview()]) {
            let bytes = file.bytes().clone();
            let body = futures_util::stream::once(async move { Ok(bytes) }).boxed();
            self.file_storage.put(key, body).await?;
        }
        Ok(())
    }

    async fn delete(&self, image: &TemplateImage) {
        for key in keys(image) {
            if let Err(error) = self.file_storage.delete(&key).await {
                tracing::error!(
                    image_id = %image.id,
                    error = %error,
                    "a file of an image that was not saved is still stored"
                );
            }
        }
    }
}

fn sent(image: TemplateImage) -> UploadImageResponse {
    UploadImageResponse {
        data: image,
        already_sent: false,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::print_image::PrintFormat;
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::value_objects::CompanyKind;

    use super::*;
    use crate::application::ports::fakes::clock::FakeClock;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::image_repository::{
        AddFailure, FakeImageRepository,
    };
    use crate::application::usecases::template::testing::*;

    const PHOTO: &[u8] = include_bytes!("../../../../../shared_kernel/src/progressive.jpg");

    struct Harness {
        images: Arc<FakeImageRepository>,
        storage: Arc<InMemoryFileStorage>,
        usecase: UploadImageUseCase,
    }

    fn harness() -> Harness {
        harness_of(FakeCompanyDirectory::default().with(company(), CompanyKind::Farm))
    }

    fn harness_of(companies: FakeCompanyDirectory) -> Harness {
        let images = Arc::new(FakeImageRepository::default());
        let storage = Arc::new(InMemoryFileStorage::default());
        let now = Utc::now();
        let usecase = UploadImageUseCase::new(
            images.clone(),
            storage.clone(),
            Arc::new(companies),
            Arc::new(FakeClock::sequence(vec![now; 8])),
        );
        Harness {
            images,
            storage,
            usecase,
        }
    }

    fn request(name: &str, purpose: &str) -> UploadImageRequest {
        UploadImageRequest {
            name: name.to_string(),
            purpose: purpose.to_string(),
            file: Bytes::from_static(PHOTO),
        }
    }

    fn refused_field(error: UseCaseError) -> (&'static str, String) {
        match error {
            UseCaseError::Domain(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("{other:?}"),
        }
    }

    fn filled(harness: &Harness, count: i64) {
        let mut images = harness.images.images.lock().unwrap();
        for number in 0..count {
            images.push(TemplateImage {
                id: Uuid::now_v7(),
                company_id: company(),
                file_id: Uuid::now_v7(),
                name: ImageName::new(&format!("Imagem {number}")).unwrap(),
                purpose: ImagePurpose::Image,
                format: PrintFormat::Png,
                width_px: 1,
                height_px: 1,
                size_bytes: 1,
                sha256: vec![0; 32],
                uploaded_by: user(),
                uploaded_at: Utc::now(),
            });
        }
    }

    #[tokio::test]
    async fn keeps_the_two_files_written_here_and_never_the_one_sent() {
        let harness = harness();

        let sent = harness
            .usecase
            .handle(&manager(), request(" Fachada ", "image"))
            .await
            .unwrap();

        assert!(!sent.already_sent);
        let image = sent.data;
        assert_eq!(image.name.as_str(), "Fachada");
        assert_eq!((image.company_id, image.uploaded_by), (company(), user()));
        let key = format!("printable_forms/{}/{}", company(), image.file_id);
        assert_eq!(
            harness.storage.keys(),
            [key.clone(), format!("{key}.preview")]
        );
        let stored = harness.storage.object(&key).unwrap();
        assert_ne!(stored, PHOTO);
        assert_eq!(stored.len(), image.size_bytes);
        assert_eq!(Sha256::digest(&stored).to_vec(), image.sha256);
        assert_eq!(harness.images.images.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_audit_has_the_ids_the_size_and_the_purpose_and_never_the_name() {
        let harness = harness();

        let image = harness
            .usecase
            .handle(&owner(), request("Assinatura de Fulano", "logo"))
            .await
            .unwrap()
            .data;

        let actions = harness.images.actions.lock().unwrap();
        assert_eq!(actions.len(), 1);
        let action = serde_json::to_value(&actions[0]).unwrap();
        assert_eq!(action["action"], "printable_forms.image.upload");
        assert_eq!(
            action["after"],
            json!({
                "file_id": image.file_id,
                "purpose": "logo",
                "size_bytes": image.size_bytes,
            })
        );
        assert!(!action.to_string().contains("Fulano"));
    }

    #[tokio::test]
    async fn only_a_member_who_manages_templates_sends() {
        let harness = harness();

        for refused in [issuer(), reader(), actor(&[]), assistant(), integration()] {
            assert_eq!(
                code(&harness.usecase.check(&refused).await.unwrap_err()),
                "forbidden"
            );
            let sent = harness
                .usecase
                .handle(&refused, request("Fachada", "image"))
                .await;
            assert_eq!(code(&sent.unwrap_err()), "forbidden");
        }
        assert!(harness.storage.keys().is_empty());
        for allowed in [owner(), manager()] {
            assert!(harness.usecase.check(&allowed).await.is_ok());
        }
    }

    #[tokio::test]
    async fn a_bad_name_purpose_or_file_stores_nothing() {
        let harness = harness();
        let mut not_an_image = request("Fachada", "image");
        not_an_image.file = Bytes::from_static(b"%PDF-1.7\n");

        for (request, field) in [
            (request(" ", "image"), "name"),
            (request("Fachada", "photo"), "purpose"),
            (not_an_image, "file"),
        ] {
            let error = harness
                .usecase
                .handle(&manager(), request)
                .await
                .unwrap_err();
            assert_eq!(refused_field(error).0, field);
        }
        assert!(harness.storage.keys().is_empty());
        assert!(harness.images.images.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_201st_image_is_refused_before_the_body_and_again_when_saved() {
        let harness = harness();
        filled(&harness, 199);
        assert!(harness.usecase.check(&manager()).await.is_ok());
        filled(&harness, 1);

        let before = harness.usecase.check(&manager()).await.unwrap_err();
        let when_saved = harness
            .usecase
            .handle(&manager(), request("Fachada", "image"))
            .await
            .unwrap_err();

        for error in [before, when_saved] {
            assert_eq!(
                refused_field(error),
                (
                    "file",
                    "A companhia já tem o máximo de 200 imagens de modelos. \
                     Use uma das já enviadas ou exclua uma que nenhum modelo usa."
                        .to_string()
                )
            );
        }
        assert!(harness.storage.keys().is_empty());
        assert_eq!(harness.storage.deleted().len(), 2);
    }

    #[tokio::test]
    async fn the_same_image_sent_again_after_a_lost_answer_is_not_kept_twice() {
        let harness = harness();
        let send = async |name: &str, purpose: &str| {
            harness
                .usecase
                .handle(&manager(), request(name, purpose))
                .await
                .unwrap()
        };

        let first = send("Fachada", "image").await;
        let again = send("Fachada", "image").await;

        assert!(again.already_sent);
        assert_eq!(again.data, first.data);
        assert_eq!(harness.storage.keys().len(), 2);
        assert_eq!(harness.images.actions.lock().unwrap().len(), 1);
        assert!(!send("Outro nome", "image").await.already_sent);
        assert!(!send("Fachada", "logo").await.already_sent);
    }

    #[tokio::test]
    async fn a_failed_storage_leaves_no_row() {
        let harness = harness();
        harness.storage.fail_puts(true);

        assert!(
            harness
                .usecase
                .handle(&manager(), request("Fachada", "image"))
                .await
                .is_err()
        );
        assert!(harness.storage.keys().is_empty());
        assert!(harness.images.images.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_image_not_recorded_leaves_no_file() {
        let harness = harness();
        for (failure, answer) in [
            (AddFailure::BeforeTheCommit, "other"),
            (AddFailure::Contention, "busy"),
        ] {
            *harness.images.failure.lock().unwrap() = Some(failure);

            let error = harness
                .usecase
                .handle(&manager(), request("Fachada", "image"))
                .await
                .unwrap_err();

            assert_eq!(code(&error), answer);
            assert!(harness.storage.keys().is_empty(), "{failure:?}");
        }
    }

    #[tokio::test]
    async fn a_commit_whose_answer_was_lost_keeps_the_image() {
        let harness = harness();
        *harness.images.failure.lock().unwrap() = Some(AddFailure::AfterTheCommit);

        let sent = harness
            .usecase
            .handle(&manager(), request("Fachada", "image"))
            .await
            .unwrap();

        assert!(!sent.already_sent);
        assert_eq!(harness.storage.keys().len(), 2);
    }

    #[tokio::test]
    async fn the_files_stay_when_nobody_can_tell_whether_the_image_was_recorded() {
        let harness = harness();
        *harness.images.failure.lock().unwrap() = Some(AddFailure::Unknown);

        assert!(
            harness
                .usecase
                .handle(&manager(), request("Fachada", "image"))
                .await
                .is_err()
        );
        assert_eq!(harness.storage.keys().len(), 2);
    }

    #[tokio::test]
    async fn a_company_removed_during_the_sending_keeps_neither_row_nor_file() {
        let harness = harness_of(FakeCompanyDirectory::default());

        let refused = harness
            .usecase
            .handle(&manager(), request("Fachada", "image"))
            .await
            .unwrap_err();

        assert_eq!(code(&refused), "not_found");
        assert!(harness.storage.keys().is_empty());
        assert!(harness.images.images.lock().unwrap().is_empty());
    }
}
