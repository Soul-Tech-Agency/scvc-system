use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::FileStorage;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::attachment_state;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::attachment::Attachment;
use crate::enterprise::value_objects::brasilia::today;

pub struct RemoveAttachmentRequest {
    pub observation_id: Uuid,
    pub attachment_id: Uuid,
}

pub struct RemoveAttachmentResponse {
    pub data: Attachment,
    pub labels: Labels,
}

pub struct RemoveAttachmentUseCase {
    lookups: Lookups,
    file_storage: Arc<dyn FileStorage>,
}

impl RemoveAttachmentUseCase {
    pub fn new(lookups: Lookups, file_storage: Arc<dyn FileStorage>) -> Self {
        Self {
            lookups,
            file_storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveAttachmentRequest,
    ) -> Result<RemoveAttachmentResponse, UseCaseError> {
        let removed_by = actor.caller().require_user()?;
        let found = self
            .lookups
            .attachments
            .find(
                actor.company_id(),
                request.observation_id,
                request.attachment_id,
            )
            .await?
            .filter(|attachment| !attachment.is_removed());
        let mut attachment = match found {
            Some(attachment)
                if actor.has("observation:update") || attachment.uploaded_by() == removed_by =>
            {
                attachment
            }
            None if actor.has("observation:update") => {
                return Err(UseCaseError::NotFound("attachment"));
            }
            _ => return Err(UseCaseError::Forbidden("observation:update")),
        };

        for key in std::iter::once(attachment.key()).chain(attachment.preview_key()) {
            self.file_storage.delete(&key).await?;
        }
        let before = attachment_state(&attachment);
        attachment.remove(removed_by);
        let action = ActionPerformed::new(
            actor,
            "tasks.attachment.remove",
            "attachment",
            attachment.id(),
        )
        .before(before)
        .after(attachment_state(&attachment));
        if !self
            .lookups
            .attachments
            .mark_removed(&attachment, action)
            .await?
        {
            return Err(UseCaseError::NotFound("attachment"));
        }

        let mut needs = Needs::default();
        needs.person(attachment.uploaded_by()).person(removed_by);
        let labels = self
            .lookups
            .labels(actor.company_id(), &needs, today())
            .await?;
        Ok(RemoveAttachmentResponse {
            data: attachment,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::MediaType;

    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::entities::observation::Observation;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    fn usecase(world: &World) -> RemoveAttachmentUseCase {
        RemoveAttachmentUseCase::new(world.lookups(), world.storage.clone())
    }

    fn inspection(world: &World) -> Observation {
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.observation(&sector, today(), ObservationSituation::Ok)
    }

    fn request(attachment: &Attachment) -> RemoveAttachmentRequest {
        RemoveAttachmentRequest {
            observation_id: attachment.observation_id(),
            attachment_id: attachment.id(),
        }
    }

    #[tokio::test]
    async fn the_sender_removes_a_photo_for_good_with_its_preview() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.joao);
        let joao = world.member(world.joao, &[]);

        let response = usecase(&world)
            .handle(&joao, request(&photo))
            .await
            .unwrap();

        assert!(world.storage.object(&photo.key()).is_none());
        assert!(
            world
                .storage
                .object(&photo.preview_key().unwrap())
                .is_none()
        );
        let removal = response.data.removal().unwrap();
        assert_eq!(removal.removed_by, world.joao);
        assert_eq!(world.store.attachments()[0].removal(), Some(removal));
        assert_eq!(
            response.labels.person(world.joao).name.as_deref(),
            Some("João")
        );
        let actions = world.store.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "tasks.attachment.remove");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["removed_by"], world.joao.to_string());
        assert_eq!(after["sha256"], photo.sha256());
        assert_eq!(after["size_bytes"], photo.size_bytes());
        assert!(!after.to_string().contains(&photo.key()));
    }

    #[tokio::test]
    async fn the_owner_and_observation_update_remove_what_others_sent() {
        let world = World::new();
        let observation = inspection(&world);
        let first = world.photo(&observation, world.joao);
        let second = world.attachment(&observation, MediaType::Mp4, world.joao);

        usecase(&world)
            .handle(&world.owner(), request(&first))
            .await
            .unwrap();
        usecase(&world)
            .handle(
                &world.member(world.pedro, &["observation:update"]),
                request(&second),
            )
            .await
            .unwrap();

        assert!(world.store.attachments().iter().all(Attachment::is_removed));
        assert!(world.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn anyone_else_is_forbidden_and_nothing_is_deleted() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.joao);

        let result = usecase(&world)
            .handle(
                &world.member(world.pedro, &["observation:read"]),
                request(&photo),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
        assert!(world.storage.object(&photo.key()).is_some());
        assert!(!world.store.attachments()[0].is_removed());
    }

    #[tokio::test]
    async fn a_removed_or_unknown_attachment_or_another_company_is_not_found() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.ana);
        usecase(&world)
            .handle(&world.owner(), request(&photo))
            .await
            .unwrap();

        let again = usecase(&world)
            .handle(&world.owner(), request(&photo))
            .await;
        let other = World::new();
        let elsewhere = usecase(&world)
            .handle(
                &other.owner(),
                request(&world.photo(&observation, world.ana)),
            )
            .await;

        assert!(matches!(again, Err(UseCaseError::NotFound("attachment"))));
        assert!(matches!(
            elsewhere,
            Err(UseCaseError::NotFound("attachment"))
        ));
    }

    #[tokio::test]
    async fn a_storage_failure_leaves_it_as_it_was_and_trying_again_finishes_it() {
        let world = World::new();
        let observation = inspection(&world);
        let photo = world.photo(&observation, world.ana);
        world
            .storage
            .fail_deletes_of(&photo.preview_key().unwrap(), true);

        let failed = usecase(&world)
            .handle(&world.owner(), request(&photo))
            .await;
        world
            .storage
            .fail_deletes_of(&photo.preview_key().unwrap(), false);
        let retried = usecase(&world)
            .handle(&world.owner(), request(&photo))
            .await;

        assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
        assert!(retried.is_ok());
        assert!(world.storage.keys().is_empty());
        assert!(world.store.attachments()[0].is_removed());
    }
}
