use std::sync::Arc;

use shared_kernel::storage::StagedUploads;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;

use super::precheck::{OBSERVATION_ATTACHMENT, observation_attachment_key};
use super::send::{SendAttachmentRequest, SendAttachmentUseCase, SendPermit};
use crate::application::usecases::labels::Labels;
use crate::enterprise::entities::attachment::Attachment;

pub struct SendStagedAttachmentRequest {
    pub observation_id: Uuid,
    pub upload_id: Uuid,
}

pub struct SendStagedAttachmentResponse {
    pub data: Attachment,
    pub labels: Labels,
    /// The observation already had the same bytes: `data` is the attachment that was there.
    pub already_sent: bool,
}

/// `SendAttachmentUseCase` over a file that came in parts (ADR 0029 D5).
#[derive(Clone)]
pub struct SendStagedAttachmentUseCase {
    send: SendAttachmentUseCase,
    uploads: Arc<dyn StagedUploads>,
}

impl SendStagedAttachmentUseCase {
    pub fn new(send: SendAttachmentUseCase, uploads: Arc<dyn StagedUploads>) -> Self {
        Self { send, uploads }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendStagedAttachmentRequest,
    ) -> Result<SendStagedAttachmentResponse, UseCaseError> {
        let permit = self.send.authorize(actor, request.observation_id).await?;
        // A task of its own: a request dropped midway still ends in a file sent and its upload
        // settled, or in nothing stored and its upload given back.
        let (usecase, owner) = (self.clone(), actor.clone());
        let sending = async move {
            usecase
                .claim_and_send(&owner, request.upload_id, permit)
                .await
        };
        let (data, already_sent) = tokio::spawn(sending.in_current_span())
            .await
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))??;
        let labels = self.send.labels(&data).await?;
        Ok(SendStagedAttachmentResponse {
            data,
            labels,
            already_sent,
        })
    }

    async fn claim_and_send(
        &self,
        actor: &Actor,
        upload_id: Uuid,
        permit: SendPermit,
    ) -> Result<(Attachment, bool), UseCaseError> {
        let observation_id = permit.observation.id();
        let staged = self
            .uploads
            .claim(
                actor,
                upload_id,
                OBSERVATION_ATTACHMENT,
                &observation_attachment_key(observation_id),
            )
            .await?;
        let claim = staged.claim;
        let request = SendAttachmentRequest {
            permit,
            body: staged.body,
        };
        let sent = self
            .send
            .save(actor, request, Some(&hex::encode(staged.sha256)))
            .await;
        let ended = if sent.is_ok() {
            self.uploads.settle(&claim).await
        } else {
            self.uploads.release(&claim).await
        };
        if ended.is_err() {
            tracing::warn!(%observation_id, "the upload of an observation's file was left claimed");
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};
    use shared_kernel::storage::{
        InMemoryStagedUploads, MediaType, StagedContent, StagedUploadState,
    };

    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::value_objects::brasilia::today;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    #[tokio::test]
    async fn a_request_dropped_midway_still_sends_the_file_and_ends_its_upload() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        let observation = world.observation(&sector, today(), ObservationSituation::Ok);
        let owner = world.owner();
        let video = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1 the yard".to_vec();
        let uploads = Arc::new(InMemoryStagedUploads::default());
        let upload_id = uploads.stage(
            &owner,
            StagedContent {
                purpose: OBSERVATION_ATTACHMENT,
                target: observation_attachment_key(observation.id()),
                media_type: MediaType::Mp4,
                sha256: Sha256::digest(&video).into(),
                bytes: video.clone(),
            },
        );
        let send =
            SendAttachmentUseCase::new(world.lookups(), world.store.clone(), world.storage.clone());
        let usecase = SendStagedAttachmentUseCase::new(send, uploads.clone());
        let request = SendStagedAttachmentRequest {
            observation_id: observation.id(),
            upload_id,
        };

        tokio::select! {
            biased;
            _ = usecase.handle(&owner, request) => panic!("the request should still be running"),
            () = std::future::ready(()) => {}
        }
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }

        assert_eq!(uploads.state(upload_id), Some(StagedUploadState::Settled));
        let sent = world.store.attachments();
        assert_eq!(sent.len(), 1);
        assert_eq!(world.storage.object(&sent[0].key()).unwrap(), video);
    }
}
