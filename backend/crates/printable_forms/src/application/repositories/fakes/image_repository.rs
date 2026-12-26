use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{CONTENTION, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::image_repository::{Added, ImageRepository};
use crate::enterprise::entities::template_image::{MAX_IMAGES, TemplateImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddFailure {
    BeforeTheCommit,
    AfterTheCommit,
    Contention,
    Unknown,
}

#[derive(Default)]
pub struct FakeImageRepository {
    pub images: Mutex<Vec<TemplateImage>>,
    pub actions: Mutex<Vec<ActionPerformed>>,
    pub failure: Mutex<Option<AddFailure>>,
}

fn lost() -> RepositoryError {
    RepositoryError::Unexpected("connection lost".into())
}

#[async_trait]
impl ImageRepository for FakeImageRepository {
    async fn count(&self, company_id: Uuid) -> Result<i64, RepositoryError> {
        let images = self.images.lock().unwrap();
        Ok(images
            .iter()
            .filter(|image| image.company_id == company_id)
            .count() as i64)
    }

    async fn is_saved(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        if matches!(
            *self.failure.lock().unwrap(),
            Some(AddFailure::Unknown | AddFailure::Contention)
        ) {
            return Err(lost());
        }
        let images = self.images.lock().unwrap();
        Ok(images
            .iter()
            .any(|image| image.company_id == company_id && image.id == id))
    }

    async fn add(
        &self,
        image: &TemplateImage,
        action: &ActionPerformed,
    ) -> Result<Added, RepositoryError> {
        let failure = *self.failure.lock().unwrap();
        match failure {
            Some(AddFailure::BeforeTheCommit | AddFailure::Unknown) => return Err(lost()),
            Some(AddFailure::Contention) => {
                return Err(RepositoryError::Conflict(CONTENTION.to_string()));
            }
            Some(AddFailure::AfterTheCommit) | None => {}
        }
        let taken = self.count(image.company_id).await?;
        let mut images = self.images.lock().unwrap();
        if let Some(same) = images.iter().find(|kept| {
            kept.company_id == image.company_id
                && kept.sha256 == image.sha256
                && kept.name == image.name
                && kept.purpose == image.purpose
        }) {
            return Ok(Added::Same(same.clone()));
        }
        if taken >= MAX_IMAGES {
            return Ok(Added::Full);
        }
        images.push(image.clone());
        self.actions.lock().unwrap().push(action.clone());
        if failure.is_some() {
            return Err(lost());
        }
        Ok(Added::Saved)
    }
}
