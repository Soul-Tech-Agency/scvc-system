use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::storage::{FileStorage, StoredFile};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::usecases::labels::Lookups;
use crate::application::usecases::observation::visible_observation;
use crate::enterprise::entities::attachment::Attachment;

pub struct GetAttachmentFileRequest {
    pub observation_id: Uuid,
    pub attachment_id: Uuid,
    pub preview: bool,
}

pub struct GetAttachmentFileResponse {
    pub data: Attachment,
    pub date: NaiveDate,
    pub position: usize,
    pub file: StoredFile,
}

pub struct GetAttachmentFileUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
    file_storage: Arc<dyn FileStorage>,
}

impl GetAttachmentFileUseCase {
    pub fn new(
        lookups: Lookups,
        observation_repository: Arc<dyn ObservationRepository>,
        file_storage: Arc<dyn FileStorage>,
    ) -> Self {
        Self {
            lookups,
            observation_repository,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetAttachmentFileRequest,
    ) -> Result<GetAttachmentFileResponse, UseCaseError> {
        let observation = visible_observation(
            &self.lookups,
            &*self.observation_repository,
            actor,
            request.observation_id,
        )
        .await?;
        let attachments = self
            .lookups
            .attachments
            .of_observations(actor.company_id(), &[observation.id()])
            .await?;
        let (index, attachment) = attachments
            .into_iter()
            .enumerate()
            .find(|(_, attachment)| attachment.id() == request.attachment_id)
            .filter(|(_, attachment)| !attachment.is_removed())
            .ok_or(UseCaseError::NotFound("attachment"))?;
        let key = if request.preview {
            attachment
                .preview_key()
                .ok_or(UseCaseError::NotFound("attachment"))?
        } else {
            attachment.key()
        };
        let file = self
            .file_storage
            .get(&key)
            .await?
            .ok_or(UseCaseError::NotFound("attachment"))?;
        Ok(GetAttachmentFileResponse {
            data: attachment,
            date: observation.date(),
            position: index + 1,
            file,
        })
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;
    use shared_kernel::storage::MediaType;

    use super::*;
    use crate::application::repositories::traits::attachment_repository::AttachmentRepository;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::observation::Observation;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    fn usecase(world: &World) -> GetAttachmentFileUseCase {
        GetAttachmentFileUseCase::new(world.lookups(), world.store.clone(), world.storage.clone())
    }

    fn inspection(world: &World) -> Observation {
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.observation(&sector, today(), ObservationSituation::Ok)
    }

    fn request(attachment: &Attachment, preview: bool) -> GetAttachmentFileRequest {
        GetAttachmentFileRequest {
            observation_id: attachment.observation_id(),
            attachment_id: attachment.id(),
            preview,
        }
    }

    async fn bytes(response: GetAttachmentFileResponse) -> Vec<u8> {
        response
            .file
            .body
            .map(|chunk| chunk.unwrap().to_vec())
            .concat()
            .await
    }

    #[tokio::test]
    async fn a_reader_gets_the_file_and_the_preview_with_its_order() {
        let world = World::new();
        let observation = inspection(&world);
        world.photo(&observation, world.ana);
        let second = world.photo(&observation, world.ana);
        let reader = world.member(world.joao, &["observation:read"]);

        let file = usecase(&world)
            .handle(&reader, request(&second, false))
            .await
            .unwrap();
        let preview = usecase(&world)
            .handle(&reader, request(&second, true))
            .await
            .unwrap();

        assert_eq!(file.position, 2);
        assert_eq!(file.date, observation.date());
        assert_eq!(bytes(file).await, b"file");
        assert_eq!(bytes(preview).await, b"preview");
    }

    #[tokio::test]
    async fn the_author_sees_without_observation_read() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.ana);

        let result = usecase(&world)
            .handle(&world.member(world.ana, &[]), request(&photo, false))
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn a_video_has_no_preview_and_a_removed_file_is_not_found() {
        let world = World::new();
        let observation = inspection(&world);
        let video = world.attachment(&observation, MediaType::Webm, world.ana);
        let mut removed = world.photo(&observation, world.ana);
        removed.remove(world.ana);
        world
            .store
            .mark_removed(
                &removed,
                shared_kernel::events::ActionPerformed::new(
                    &world.owner(),
                    "x",
                    "attachment",
                    removed.id(),
                ),
            )
            .await
            .unwrap();

        let preview = usecase(&world)
            .handle(&world.owner(), request(&video, true))
            .await;
        let gone = usecase(&world)
            .handle(&world.owner(), request(&removed, false))
            .await;

        assert!(matches!(preview, Err(UseCaseError::NotFound("attachment"))));
        assert!(matches!(gone, Err(UseCaseError::NotFound("attachment"))));
    }

    #[tokio::test]
    async fn who_cannot_read_the_observation_is_forbidden_and_another_company_is_not_found() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.ana);

        let member = usecase(&world)
            .handle(&world.member(world.joao, &[]), request(&photo, false))
            .await;
        let elsewhere = usecase(&world)
            .handle(&world.stranger(), request(&photo, false))
            .await;

        assert!(matches!(member, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(
            elsewhere,
            Err(UseCaseError::NotFound("observation"))
        ));
    }
}
