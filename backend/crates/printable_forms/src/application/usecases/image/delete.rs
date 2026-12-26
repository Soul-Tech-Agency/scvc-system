use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, PrintImageDeleted};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::not_found;
use crate::application::repositories::image_repository::{Deletion, ImageRepository};
use crate::application::usecases::template::{busy_on_contention, require_manage};
use crate::enterprise::entities::template_image::TemplateImage;

pub const IN_USE: &str = "Esta imagem está em um modelo e não pode ser excluída.";

pub struct DeleteImageRequest {
    pub id: Uuid,
}

/// Deletes the row for good; the files go with the event (ADR 0035 A3.5).
pub struct DeleteImageUseCase {
    images: Arc<dyn ImageRepository>,
}

impl DeleteImageUseCase {
    pub fn new(images: Arc<dyn ImageRepository>) -> Self {
        Self { images }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: DeleteImageRequest,
    ) -> Result<(), UseCaseError> {
        require_manage(actor)?;
        let make = |image: &TemplateImage| {
            let action = ActionPerformed::new(
                actor,
                "printable_forms.image.delete",
                "template_image",
                image.id,
            )
            .before(json!({
                "file_id": image.file_id,
                "purpose": image.purpose.as_str(),
                "size_bytes": image.size_bytes,
            }));
            let event = PrintImageDeleted {
                company_id: image.company_id,
                file_id: image.file_id,
            };
            (action, EventEnvelope::new(actor, &event))
        };
        match self
            .images
            .delete(actor.company_id(), request.id, &make)
            .await
            .map_err(busy_on_contention)?
        {
            Deletion::Deleted => Ok(()),
            Deletion::NotFound => Err(not_found()),
            Deletion::InUse => Err(UseCaseError::Conflict {
                code: "image_in_use",
                message: IN_USE.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::image_repository::{
        AddFailure, FakeImageRepository,
    };
    use crate::application::usecases::image::testing::sample;
    use crate::application::usecases::template::testing::*;

    fn seeded() -> (Arc<FakeImageRepository>, TemplateImage) {
        let images = Arc::new(FakeImageRepository::default());
        let image = sample(company(), "Assinatura de Fulano");
        images.images.lock().unwrap().push(image.clone());
        (images, image)
    }

    async fn delete(
        images: &Arc<FakeImageRepository>,
        actor: &Actor,
        id: Uuid,
    ) -> Result<(), UseCaseError> {
        DeleteImageUseCase::new(images.clone())
            .handle(actor, DeleteImageRequest { id })
            .await
    }

    #[tokio::test]
    async fn deletes_with_the_event_and_an_audit_without_the_name() {
        let (images, image) = seeded();

        delete(&images, &manager(), image.id).await.unwrap();

        assert!(images.images.lock().unwrap().is_empty());
        let events = images.events.lock().unwrap().clone();
        assert_eq!(
            events[0].decode::<PrintImageDeleted>().unwrap(),
            PrintImageDeleted {
                company_id: company(),
                file_id: image.file_id
            }
        );
        let action = format!("{:?}", images.actions.lock().unwrap()[0]);
        assert!(action.contains("printable_forms.image.delete"));
        assert!(!action.contains("Fulano"));
        assert_eq!(
            code(&delete(&images, &manager(), image.id).await.unwrap_err()),
            "not_found"
        );
        assert_eq!(images.actions.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_image_in_use_and_another_companys_stay() {
        let (images, image) = seeded();
        let foreign = sample(other_company(), "Alheia");
        images.images.lock().unwrap().push(foreign.clone());
        images.used.lock().unwrap().push(image.id);

        let in_use = delete(&images, &manager(), image.id).await.unwrap_err();
        let unknown = delete(&images, &manager(), foreign.id).await.unwrap_err();

        assert_eq!(code(&in_use), "image_in_use");
        assert_eq!(code(&unknown), "not_found");
        assert_eq!(images.images.lock().unwrap().len(), 2);
        assert!(images.actions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_lock_held_too_long_is_render_busy() {
        let (images, image) = seeded();
        *images.failure.lock().unwrap() = Some(AddFailure::Contention);

        let busy = delete(&images, &manager(), image.id).await.unwrap_err();

        assert_eq!(code(&busy), "render_busy");
    }

    #[tokio::test]
    async fn only_a_member_who_manages_templates_deletes() {
        let (images, image) = seeded();
        for actor in [issuer(), reader(), assistant(), integration()] {
            let refused = delete(&images, &actor, image.id).await.unwrap_err();
            assert_eq!(code(&refused), "forbidden");
        }
        assert_eq!(images.images.lock().unwrap().len(), 1);
    }
}
