use std::sync::Arc;

use shared_kernel::print_image::PrintFormat;
use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{image_keys, not_found};
use crate::application::repositories::image_repository::ImageRepository;
use crate::application::usecases::template::require_manage;

pub struct GetImageThumbnailRequest {
    pub id: Uuid,
}

pub struct GetImageThumbnailResponse {
    pub format: PrintFormat,
    pub file: StoredFile,
}

pub struct GetImageThumbnailUseCase {
    images: Arc<dyn ImageRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl GetImageThumbnailUseCase {
    pub fn new(images: Arc<dyn ImageRepository>, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            images,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetImageThumbnailRequest,
    ) -> Result<GetImageThumbnailResponse, UseCaseError> {
        require_manage(actor)?;
        let image = self
            .images
            .find(actor.company_id(), request.id)
            .await?
            .ok_or_else(not_found)?;
        let [_, preview] = image_keys(image.company_id, image.file_id);
        let file = self
            .file_storage
            .get(&preview)
            .await?
            .ok_or_else(not_found)?;
        Ok(GetImageThumbnailResponse {
            format: image.format,
            file,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;
    use crate::application::repositories::fakes::image_repository::FakeImageRepository;
    use crate::application::usecases::image::testing::sample;
    use crate::application::usecases::template::testing::*;

    #[tokio::test]
    async fn an_unknown_image_another_companys_or_one_without_its_file_is_not_found() {
        let images = Arc::new(FakeImageRepository::default());
        let without_file = sample(company(), "Fachada");
        let foreign = sample(other_company(), "Alheia");
        images
            .images
            .lock()
            .unwrap()
            .extend([without_file.clone(), foreign.clone()]);
        let usecase =
            GetImageThumbnailUseCase::new(images, Arc::new(InMemoryFileStorage::default()));

        for id in [Uuid::now_v7(), foreign.id, without_file.id] {
            let answer = usecase
                .handle(&manager(), GetImageThumbnailRequest { id })
                .await;
            assert_eq!(answer.err().map(|error| code(&error)), Some("not_found"));
        }
        for actor in [issuer(), reader(), assistant(), integration()] {
            let id = without_file.id;
            let answer = usecase
                .handle(&actor, GetImageThumbnailRequest { id })
                .await;
            assert_eq!(answer.err().map(|error| code(&error)), Some("forbidden"));
        }
    }
}
