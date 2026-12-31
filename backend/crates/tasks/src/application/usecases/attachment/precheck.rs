use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{
    MediaKind, UploadPrecheck, UploadPurpose, UploadTargetKey, upload_member,
};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::send::SendPermit;
use super::taken;
use crate::application::repositories::traits::attachment_repository::AttachmentRepository;
use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::attachment_kind::AttachmentKind;

pub const OBSERVATION_ATTACHMENT: UploadPurpose = UploadPurpose::TasksObservationAttachment;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservationAttachmentTarget {
    observation_id: Uuid,
}

/// The one place that builds the target's key: the precheck stores it and the route claims with it.
pub fn observation_attachment_key(observation_id: Uuid) -> UploadTargetKey {
    let canonical = json!({ "observation_id": observation_id }).to_string();
    UploadTargetKey(Sha256::digest(canonical).into())
}

/// Who sends a file to an observation: its author, or with `observation:update`.
pub(super) async fn sender(
    observations: &dyn ObservationRepository,
    actor: &Actor,
    observation_id: Uuid,
) -> Result<SendPermit, UseCaseError> {
    let uploaded_by = actor.caller().require_user()?;
    let may_send = |observation: &Observation| {
        actor.has("observation:update") || observation.author_id() == uploaded_by
    };
    match observations
        .find(actor.company_id(), observation_id)
        .await?
    {
        Some(observation) if may_send(&observation) => Ok(SendPermit {
            observation,
            uploaded_by,
        }),
        None if actor.has("observation:update") => Err(UseCaseError::NotFound("observation")),
        _ => Err(UseCaseError::Forbidden("observation:update")),
    }
}

/// Refuses with the last kind's limit when none of `kinds` has room in the observation.
pub(super) async fn room(
    attachments: &dyn AttachmentRepository,
    observation: &Observation,
    kinds: &[AttachmentKind],
) -> Result<(), UseCaseError> {
    let mut full = AttachmentKind::Photo;
    for kind in kinds.iter().copied() {
        if taken(
            attachments,
            observation.company_id(),
            observation.id(),
            kind,
        )
        .await?
            < kind.limit()
        {
            return Ok(());
        }
        full = kind;
    }
    Err(full.limit_reached().into())
}

/// What `POST /observations/{id}/attachments` checks before the file, for an upload being opened.
pub struct ObservationAttachmentPrecheck {
    observations: Arc<dyn ObservationRepository>,
    attachments: Arc<dyn AttachmentRepository>,
}

impl ObservationAttachmentPrecheck {
    pub fn new(
        observations: Arc<dyn ObservationRepository>,
        attachments: Arc<dyn AttachmentRepository>,
    ) -> Self {
        Self {
            observations,
            attachments,
        }
    }
}

#[async_trait]
impl UploadPrecheck for ObservationAttachmentPrecheck {
    async fn check(
        &self,
        actor: &Actor,
        target: &Value,
        size_bytes: u64,
    ) -> Result<UploadTargetKey, UseCaseError> {
        let target =
            ObservationAttachmentTarget::deserialize(target).map_err(|_| DomainError::Invalid {
                field: "target",
                message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo."
                    .to_string(),
            })?;
        upload_member(actor)?;
        let permit = sender(&*self.observations, actor, target.observation_id).await?;
        OBSERVATION_ATTACHMENT.check_declared_size(size_bytes)?;
        let kinds: &[AttachmentKind] = if size_bytes > MediaKind::Photo.limit_bytes() {
            &[AttachmentKind::Video]
        } else {
            &[AttachmentKind::Video, AttachmentKind::Photo]
        };
        room(&*self.attachments, &permit.observation, kinds).await?;
        Ok(observation_attachment_key(target.observation_id))
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::MediaType;

    use super::*;
    use crate::application::usecases::fixtures::{World, integration};
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    const MEGABYTE: u64 = 1024 * 1024;

    fn precheck(world: &World) -> ObservationAttachmentPrecheck {
        ObservationAttachmentPrecheck::new(world.store.clone(), world.store.clone())
    }

    fn inspection(world: &World) -> Observation {
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.observation(&sector, today(), ObservationSituation::Ok)
    }

    fn refusal(result: Result<UploadTargetKey, UseCaseError>) -> (&'static str, String) {
        match result.unwrap_err() {
            UseCaseError::Domain(DomainError::Invalid { field, message }) => (field, message),
            UseCaseError::Domain(DomainError::Rule { code, message }) => (code, message),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn the_key_changes_with_the_observation() {
        let observation_id = Uuid::now_v7();

        assert_eq!(
            observation_attachment_key(observation_id),
            observation_attachment_key(observation_id)
        );
        assert_ne!(
            observation_attachment_key(observation_id),
            observation_attachment_key(Uuid::now_v7())
        );
    }

    #[tokio::test]
    async fn answers_the_key_the_route_claims_with_to_who_may_send() {
        let world = World::new();
        let observation = inspection(&world);
        let target = json!({ "observation_id": observation.id().to_string().to_uppercase() });

        for actor in [
            world.owner(),
            world.member(world.ana, &[]),
            world.member(world.joao, &["observation:update"]),
        ] {
            let key = precheck(&world)
                .check(&actor, &target, 60 * MEGABYTE)
                .await
                .unwrap();
            assert_eq!(key, observation_attachment_key(observation.id()));
        }
    }

    #[tokio::test]
    async fn refuses_who_may_not_send_and_what_is_not_an_observation_of_the_company() {
        let world = World::new();
        let observation = inspection(&world);
        let target = json!({ "observation_id": observation.id() });
        let updater = world.member(world.joao, &["observation:update"]);

        for actor in [
            world.member(world.joao, &["observation:read"]),
            integration(world.company_id, &["observation:update"]),
            world.owner().with_assistant_connection(Uuid::now_v7()),
        ] {
            assert!(matches!(
                precheck(&world).check(&actor, &target, 1).await,
                Err(UseCaseError::Forbidden(_))
            ));
        }
        for (actor, target) in [
            (world.stranger(), target.clone()),
            (updater.clone(), json!({ "observation_id": Uuid::now_v7() })),
        ] {
            assert!(matches!(
                precheck(&world).check(&actor, &target, 1).await,
                Err(UseCaseError::NotFound("observation"))
            ));
        }
        for target in [
            json!({}),
            json!({ "observation_id": "ronda" }),
            json!({ "observation_id": observation.id(), "sector_id": observation.id() }),
        ] {
            assert_eq!(
                refusal(precheck(&world).check(&updater, &target, 1).await).0,
                "target"
            );
        }
    }

    #[tokio::test]
    async fn refuses_a_size_no_file_of_an_observation_has() {
        let world = World::new();
        let observation = inspection(&world);
        let target = json!({ "observation_id": observation.id() });

        for (size_bytes, message) in [
            (0, "O arquivo está vazio."),
            (
                60 * MEGABYTE + 1,
                "O vídeo passa de 60 MB. Grave um vídeo mais curto.",
            ),
        ] {
            assert_eq!(
                refusal(
                    precheck(&world)
                        .check(&world.owner(), &target, size_bytes)
                        .await
                ),
                ("size_bytes", message.to_string())
            );
        }
    }

    #[tokio::test]
    async fn refuses_before_the_first_part_what_has_no_room_left() {
        let world = World::new();
        let observation = inspection(&world);
        let target = json!({ "observation_id": observation.id() });
        for _ in 0..3 {
            world.attachment(&observation, MediaType::Mp4, world.ana);
        }
        let precheck = precheck(&world);
        let owner = world.owner();

        let photo = precheck.check(&owner, &target, 10 * MEGABYTE).await;
        let video = precheck.check(&owner, &target, 10 * MEGABYTE + 1).await;
        for _ in 0..10 {
            world.photo(&observation, world.ana);
        }
        let either = precheck.check(&owner, &target, 1).await;

        assert!(photo.is_ok());
        assert_eq!(
            refusal(video),
            (
                "attachment_limit",
                "Esta observação já tem 3 vídeos.".to_string()
            )
        );
        assert_eq!(
            refusal(either),
            (
                "attachment_limit",
                "Esta observação já tem 10 fotos.".to_string()
            )
        );
    }
}
