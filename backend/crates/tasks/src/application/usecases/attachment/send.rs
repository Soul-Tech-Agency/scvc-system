use std::sync::Arc;

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage, MediaType};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::precheck::{room, sender};
use super::{Meter, attachment_state};
use crate::application::repositories::traits::attachment_repository::{
    Added, AttachmentRepository,
};
use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::attachment::{Attachment, AttachmentUpload};
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::value_objects::attachment_kind::AttachmentKind;
use crate::enterprise::value_objects::brasilia::today;
use shared_kernel::photo::preview;

const SNIFF_BYTES: usize = 64;

pub struct SendPermit {
    pub(super) observation: Observation,
    pub(super) uploaded_by: Uuid,
}

pub struct SendAttachmentRequest {
    pub permit: SendPermit,
    pub body: ByteStream,
}

pub struct SendAttachmentResponse {
    pub data: Attachment,
    pub labels: Labels,
}

#[derive(Clone)]
pub struct SendAttachmentUseCase {
    lookups: Lookups,
    observation_repository: Arc<dyn ObservationRepository>,
    file_storage: Arc<dyn FileStorage>,
}

fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

struct Unsaved {
    file_storage: Arc<dyn FileStorage>,
    attachments: Arc<dyn AttachmentRepository>,
    company_id: Uuid,
    observation_id: Uuid,
    attachment_id: Uuid,
    keys: Vec<String>,
    saved: bool,
}

impl Unsaved {
    fn new(
        file_storage: Arc<dyn FileStorage>,
        attachments: Arc<dyn AttachmentRepository>,
        observation: &Observation,
        upload: &AttachmentUpload,
    ) -> Self {
        Self {
            file_storage,
            attachments,
            company_id: observation.company_id(),
            observation_id: observation.id(),
            attachment_id: upload.id(),
            keys: std::iter::once(upload.key())
                .chain(upload.preview_key())
                .collect(),
            saved: false,
        }
    }

    fn saved(mut self) {
        self.saved = true;
    }

    async fn discard(mut self) {
        self.saved = true;
        delete_all(&*self.file_storage, self.attachment_id, &self.keys).await;
    }

    async fn discard_unless_saved(mut self) {
        delete_unless_saved(
            &*self.file_storage,
            &*self.attachments,
            (self.company_id, self.observation_id, self.attachment_id),
            &self.keys,
        )
        .await;
        self.saved = true;
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.saved {
            return;
        }
        let file_storage = self.file_storage.clone();
        let attachments = self.attachments.clone();
        let ids = (self.company_id, self.observation_id, self.attachment_id);
        let keys = std::mem::take(&mut self.keys);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                delete_unless_saved(&*file_storage, &*attachments, ids, &keys).await;
            });
        }
    }
}

async fn delete_unless_saved(
    file_storage: &dyn FileStorage,
    attachments: &dyn AttachmentRepository,
    (company_id, observation_id, attachment_id): (Uuid, Uuid, Uuid),
    keys: &[String],
) {
    match attachments
        .is_saved(company_id, observation_id, attachment_id)
        .await
    {
        Ok(false) => delete_all(file_storage, attachment_id, keys).await,
        Ok(true) => {}
        Err(_) => tracing::warn!(
            %attachment_id,
            "could not tell whether an attachment was saved; its objects are kept"
        ),
    }
}

async fn delete_all(file_storage: &dyn FileStorage, attachment_id: Uuid, keys: &[String]) {
    for key in keys {
        if file_storage.delete(key).await.is_err() {
            tracing::warn!(%attachment_id, "could not delete a discarded attachment's object");
        }
    }
}

impl SendAttachmentUseCase {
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

    fn attachments(&self) -> &dyn AttachmentRepository {
        &*self.lookups.attachments
    }

    pub async fn authorize(
        &self,
        actor: &Actor,
        observation_id: Uuid,
    ) -> Result<SendPermit, UseCaseError> {
        let permit = sender(&*self.observation_repository, actor, observation_id).await?;
        room(
            self.attachments(),
            &permit.observation,
            &[AttachmentKind::Video, AttachmentKind::Photo],
        )
        .await?;
        Ok(permit)
    }

    pub(super) async fn labels(&self, attachment: &Attachment) -> Result<Labels, UseCaseError> {
        self.lookups
            .labels(
                attachment.company_id(),
                Needs::default().person(attachment.uploaded_by()),
                today(),
            )
            .await
    }

    async fn store(
        &self,
        upload: &AttachmentUpload,
        meter: &Meter,
        body: ByteStream,
    ) -> Result<(), UseCaseError> {
        let body = meter.wrap(body);
        let Some(preview_key) = upload.preview_key() else {
            return match self.file_storage.put(&upload.key(), body).await {
                Ok(()) => Ok(()),
                Err(error) => Err(meter.over_limit().unwrap_or(error)),
            };
        };
        let photo: Vec<Bytes> = body
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<_, _>>()?;
        let photo = Bytes::from(photo.concat());
        let preview = preview(photo.clone()).await?;
        self.file_storage.put(&upload.key(), single(photo)).await?;
        self.file_storage
            .put(&preview_key, single(Bytes::from(preview)))
            .await
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SendAttachmentRequest,
    ) -> Result<SendAttachmentResponse, UseCaseError> {
        let (data, _) = self.save(actor, request, None).await?;
        let labels = self.labels(&data).await?;
        Ok(SendAttachmentResponse { data, labels })
    }

    /// Stores the file and saves its attachment. `declared` is the SHA-256 of a file that came in
    /// parts: the same bytes, not removed, are then answered (`true`) instead of attached again.
    pub(super) async fn save(
        &self,
        actor: &Actor,
        request: SendAttachmentRequest,
        declared: Option<&str>,
    ) -> Result<(Attachment, bool), UseCaseError> {
        let SendPermit {
            observation,
            uploaded_by,
        } = request.permit;
        // Fused: a body shorter than the head ends inside the loop below, and
        // `chain` polls it again; adapter streams (`unfold`) panic on that.
        let mut body = request.body.fuse();
        let mut head = BytesMut::new();
        while head.len() < SNIFF_BYTES {
            match body.next().await {
                Some(chunk) => head.extend_from_slice(&chunk?),
                None => break,
            }
        }
        let media = MediaType::sniff(&head)?;
        let upload =
            AttachmentUpload::new(actor.company_id(), observation.id(), media, uploaded_by)?;
        let mut kept = self
            .attachments()
            .of_observations(actor.company_id(), &[observation.id()])
            .await?;
        kept.retain(|kept| !kept.is_removed());
        if let Some(same) = kept.iter().find(|kept| declared == Some(kept.sha256())) {
            return Ok((same.clone(), true));
        }
        if kept
            .iter()
            .filter(|kept| kept.kind() == upload.kind())
            .count()
            >= upload.kind().limit()
        {
            return Err(upload.kind().limit_reached().into());
        }

        let unsaved = Unsaved::new(
            self.file_storage.clone(),
            self.lookups.attachments.clone(),
            &observation,
            &upload,
        );
        let meter = Meter::new(media);
        let body = single(head.freeze()).chain(body).boxed();
        if let Err(error) = self.store(&upload, &meter, body).await {
            unsaved.discard().await;
            return Err(error);
        }
        let (size_bytes, sha256) = meter.finish();
        let attachment = match upload.clone().stored(size_bytes, sha256) {
            Ok(attachment) => attachment,
            Err(error) => {
                unsaved.discard().await;
                return Err(error.into());
            }
        };
        let action = ActionPerformed::new(
            actor,
            "tasks.attachment.send",
            "attachment",
            attachment.id(),
        )
        .after(attachment_state(&attachment));
        let added = if declared.is_some() {
            self.attachments().add_once(&attachment, action).await
        } else {
            let saved = self.attachments().add(&attachment, action).await;
            saved.map(|saved| if saved { Added::Saved } else { Added::Full })
        };
        match added {
            Ok(Added::Saved) => {
                unsaved.saved();
                Ok((attachment, false))
            }
            Ok(Added::Same(same)) => {
                unsaved.discard().await;
                Ok((same, true))
            }
            Ok(Added::Full) => {
                unsaved.discard().await;
                Err(attachment.kind().limit_reached().into())
            }
            Err(error) => {
                unsaved.discard_unless_saved().await;
                Err(error.into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use image::ImageFormat;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::attachment::test_photo::photo;
    use crate::application::usecases::fixtures::{World, integration};
    use crate::enterprise::value_objects::observation_situation::ObservationSituation;

    const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\0\0isomavc1";

    fn usecase(world: &World) -> SendAttachmentUseCase {
        SendAttachmentUseCase::new(world.lookups(), world.store.clone(), world.storage.clone())
    }

    /// Feeds the body as an `unfold`, like the HTTP adapter (`received`): an
    /// `unfold` panics when polled again after its end, unlike `stream::iter`.
    fn chunks(bytes: &[u8], size: usize) -> ByteStream {
        let chunks: std::collections::VecDeque<Result<Bytes, UseCaseError>> = bytes
            .chunks(size)
            .map(|chunk| Ok(Bytes::copy_from_slice(chunk)))
            .collect();
        futures_util::stream::unfold(chunks, |mut chunks| async move {
            chunks.pop_front().map(|chunk| (chunk, chunks))
        })
        .boxed()
    }

    fn video(size: usize) -> Vec<u8> {
        let mut bytes = MP4.to_vec();
        bytes.resize(size, 7);
        bytes
    }

    async fn send(
        world: &World,
        actor: &Actor,
        observation: &Observation,
        bytes: &[u8],
    ) -> Result<SendAttachmentResponse, UseCaseError> {
        let usecase = usecase(world);
        let permit = usecase.authorize(actor, observation.id()).await?;
        usecase
            .handle(
                actor,
                SendAttachmentRequest {
                    permit,
                    body: chunks(bytes, 7),
                },
            )
            .await
    }

    fn inspection(world: &World) -> Observation {
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);
        world.observation(&sector, today(), ObservationSituation::Ok)
    }

    fn invalid_file(result: Result<SendAttachmentResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "file",
                message,
            })) => message,
            Err(other) => panic!("expected an invalid file, got {other:?}"),
            Ok(_) => panic!("expected an invalid file, got the attachment"),
        }
    }

    fn limit(result: Result<SendAttachmentResponse, UseCaseError>) -> String {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "attachment_limit",
                message,
            })) => message,
            Err(other) => panic!("expected attachment_limit, got {other:?}"),
            Ok(_) => panic!("expected attachment_limit, got the attachment"),
        }
    }

    #[tokio::test]
    async fn a_file_shorter_than_the_sniffed_head_is_stored_whole() {
        let world = World::new();
        let observation = inspection(&world);
        let bytes = video(SNIFF_BYTES - 24);

        let attachment = send(&world, &world.owner(), &observation, &bytes)
            .await
            .unwrap()
            .data;

        assert_eq!(world.storage.object(&attachment.key()).unwrap(), bytes);
        assert_eq!(attachment.size_bytes(), bytes.len() as i64);
    }

    #[tokio::test]
    async fn a_one_byte_file_is_refused_and_a_1_kb_video_is_stored() {
        let world = World::new();
        let observation = inspection(&world);
        let kilobyte = video(1024);

        let one_byte = send(&world, &world.owner(), &observation, b"x").await;
        let attachment = send(&world, &world.owner(), &observation, &kilobyte)
            .await
            .unwrap()
            .data;

        assert_eq!(
            invalid_file(one_byte),
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        );
        assert_eq!(world.storage.object(&attachment.key()).unwrap(), kilobyte);
        assert_eq!(world.store.attachments().len(), 1);
    }

    #[tokio::test]
    async fn the_author_sends_a_photo_stored_with_its_preview_size_and_digest() {
        let world = World::new();
        let observation = inspection(&world);
        let jpeg = photo(2048, 1536, ImageFormat::Jpeg);

        let response = send(&world, &world.owner(), &observation, &jpeg)
            .await
            .unwrap();

        let attachment = response.data;
        assert_eq!(
            attachment.key(),
            format!("tasks/{}/{}", world.company_id, attachment.id())
        );
        assert_eq!(world.storage.object(&attachment.key()).unwrap(), jpeg);
        let preview = world
            .storage
            .object(&attachment.preview_key().unwrap())
            .unwrap();
        assert_eq!(image::load_from_memory(&preview).unwrap().width(), 320);
        assert_eq!(attachment.kind(), AttachmentKind::Photo);
        assert_eq!(attachment.content_type(), "image/jpeg");
        assert_eq!(attachment.size_bytes(), jpeg.len() as i64);
        use sha2::Digest;
        assert_eq!(
            attachment.sha256(),
            hex::encode(sha2::Sha256::digest(&jpeg))
        );
        assert_eq!(attachment.uploaded_by(), world.ana);
        assert_eq!(
            response.labels.person(world.ana).name.as_deref(),
            Some("Ana")
        );
        assert_eq!(world.store.attachments(), std::slice::from_ref(&attachment));
        let actions = world.store.actions();
        let action = actions.last().unwrap();
        assert_eq!(action.action, "tasks.attachment.send");
        let after = action.after.as_ref().unwrap();
        assert_eq!(after["sha256"], attachment.sha256());
        assert_eq!(after["kind"], "photo");
        assert!(!after.to_string().contains(&attachment.key()));
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_video_streams_to_the_bucket_without_a_preview() {
        let world = World::new();
        let observation = inspection(&world);
        let author = world.member(world.ana, &[]);
        let bytes = video(5_000);

        let attachment = send(&world, &author, &observation, &bytes)
            .await
            .unwrap()
            .data;

        assert_eq!(attachment.kind(), AttachmentKind::Video);
        assert_eq!(attachment.content_type(), "video/mp4");
        assert_eq!(world.storage.object(&attachment.key()).unwrap(), bytes);
        assert_eq!(world.storage.keys(), [attachment.key()]);
    }

    #[tokio::test]
    async fn two_photos_and_a_video_each_go_in_their_own_request() {
        let world = World::new();
        let observation = inspection(&world);
        let owner = world.owner();

        send(
            &world,
            &owner,
            &observation,
            &photo(64, 48, ImageFormat::Png),
        )
        .await
        .unwrap();
        world.storage.fail_puts(true);
        let failed = send(&world, &owner, &observation, &video(500)).await;
        world.storage.fail_puts(false);
        send(
            &world,
            &owner,
            &observation,
            &photo(64, 48, ImageFormat::WebP),
        )
        .await
        .unwrap();
        send(&world, &owner, &observation, &video(500))
            .await
            .unwrap();

        assert!(matches!(failed, Err(UseCaseError::Gateway { .. })));
        let kinds: Vec<_> = world
            .store
            .attachments()
            .iter()
            .map(|attachment| attachment.content_type().to_string())
            .collect();
        assert_eq!(kinds, ["image/png", "image/webp", "video/mp4"]);
        assert!(world.store.observation(observation.id()).is_some());
    }

    #[tokio::test]
    async fn a_file_that_is_not_a_photo_or_a_video_is_refused_and_nothing_is_stored() {
        let world = World::new();
        let observation = inspection(&world);

        let pdf = send(
            &world,
            &world.owner(),
            &observation,
            b"%PDF-1.7\n%\xe2\xe3\xcf\xd3 rest of the file",
        )
        .await;
        let empty = send(&world, &world.owner(), &observation, b"").await;

        assert_eq!(
            invalid_file(pdf),
            "Este arquivo não é uma foto nem um vídeo válido. Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM)."
        );
        assert_eq!(invalid_file(empty), "O arquivo está vazio.");
        assert!(world.storage.keys().is_empty());
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn a_video_above_60_mb_is_aborted_without_reading_past_the_limit() {
        let world = World::new();
        let observation = inspection(&world);
        let usecase = usecase(&world);
        let owner = world.owner();
        let permit = usecase.authorize(&owner, observation.id()).await.unwrap();
        let read = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = read.clone();
        let chunk = Bytes::from(video(1024 * 1024));
        let body = futures_util::stream::iter(0..75)
            .map(move |_| {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(chunk.clone())
            })
            .boxed();

        let result = usecase
            .handle(&owner, SendAttachmentRequest { permit, body })
            .await;

        assert_eq!(
            invalid_file(result),
            "O vídeo passa de 60 MB. Grave um vídeo mais curto."
        );
        assert!(read.load(std::sync::atomic::Ordering::SeqCst) <= 61);
        assert_eq!(world.storage.aborted().len(), 1);
        assert!(world.storage.keys().is_empty());
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn a_photo_above_10_mb_is_refused() {
        let world = World::new();
        let observation = inspection(&world);
        let mut big = photo(16, 16, ImageFormat::Jpeg);
        big.resize(10 * 1024 * 1024 + 1, 0);

        let result = send(&world, &world.owner(), &observation, &big).await;

        assert_eq!(invalid_file(result), "A foto passa de 10 MB.");
        assert!(world.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_photo_that_cannot_be_read_is_refused() {
        let world = World::new();
        let observation = inspection(&world);
        let mut broken = photo(64, 64, ImageFormat::Png);
        broken.truncate(80);

        let result = send(&world, &world.owner(), &observation, &broken).await;

        assert_eq!(
            invalid_file(result),
            "Não foi possível ler esta foto. Envie em JPG, PNG ou WEBP."
        );
        assert!(world.storage.keys().is_empty());
    }

    #[tokio::test]
    async fn a_body_cut_midway_stores_nothing() {
        let world = World::new();
        let observation = inspection(&world);
        let usecase = usecase(&world);
        let owner = world.owner();
        let permit = usecase.authorize(&owner, observation.id()).await.unwrap();
        let body = futures_util::stream::iter([
            Ok(Bytes::from(video(1000))),
            Err(UseCaseError::Repository(
                shared_kernel::RepositoryError::Unexpected("cut".into()),
            )),
        ])
        .boxed();

        let result = usecase
            .handle(&owner, SendAttachmentRequest { permit, body })
            .await;

        assert!(result.is_err());
        assert!(world.storage.keys().is_empty());
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn a_fourth_video_and_an_eleventh_photo_reach_the_limit() {
        let world = World::new();
        let observation = inspection(&world);
        for _ in 0..3 {
            send(&world, &world.owner(), &observation, &video(100))
                .await
                .unwrap();
        }
        let fourth = send(&world, &world.owner(), &observation, &video(100)).await;
        for _ in 0..10 {
            world.photo(&observation, world.ana);
        }
        let eleventh = send(
            &world,
            &world.owner(),
            &observation,
            &photo(8, 8, ImageFormat::Png),
        )
        .await;

        assert_eq!(limit(fourth), "Esta observação já tem 3 vídeos.");
        assert_eq!(limit(eleventh), "Esta observação já tem 10 fotos.");
        assert_eq!(world.store.attachments().len(), 13);
        assert_eq!(world.storage.aborted().len(), 0);
    }

    #[tokio::test]
    async fn photos_full_still_take_a_video() {
        let world = World::new();
        let observation = inspection(&world);
        for _ in 0..10 {
            world.photo(&observation, world.ana);
        }

        let eleventh = send(
            &world,
            &world.owner(),
            &observation,
            &photo(8, 8, ImageFormat::Png),
        )
        .await;
        let video = send(&world, &world.owner(), &observation, &video(100)).await;

        for _ in 0..2 {
            world.attachment(&observation, MediaType::Webm, world.ana);
        }
        let both_full = usecase(&world)
            .authorize(&world.owner(), observation.id())
            .await;

        assert_eq!(limit(eleventh), "Esta observação já tem 10 fotos.");
        assert!(video.is_ok());
        assert!(matches!(
            both_full,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "attachment_limit",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_removed_photo_frees_its_place() {
        let world = World::new();
        let observation = inspection(&world);
        for _ in 0..9 {
            world.photo(&observation, world.ana);
        }
        let mut removed = world.photo(&observation, world.ana);
        removed.remove(world.ana);
        world
            .store
            .mark_removed(
                &removed,
                ActionPerformed::new(&world.owner(), "x", "attachment", removed.id()),
            )
            .await
            .unwrap();

        let result = send(
            &world,
            &world.owner(),
            &observation,
            &photo(8, 8, ImageFormat::Png),
        )
        .await;

        assert!(result.is_ok());
    }

    #[derive(Clone, Copy)]
    enum Insert {
        FullMeanwhile,
        StallsBeforeCommit,
        StallsAfterCommit,
        StallsAndCannotTell,
        FailsBeforeCommit,
        FailsAfterCommit,
        FailsAndCannotTell,
    }

    struct FilledMeanwhile(
        Arc<crate::application::repositories::fakes::store::FakeStore>,
        Insert,
        Arc<tokio::sync::Notify>,
    );

    fn lost_answer() -> shared_kernel::RepositoryError {
        shared_kernel::RepositoryError::Unexpected("connection lost".into())
    }

    fn filled_meanwhile(world: &World, insert: Insert) -> Arc<FilledMeanwhile> {
        Arc::new(FilledMeanwhile(
            world.store.clone(),
            insert,
            Arc::new(tokio::sync::Notify::new()),
        ))
    }

    #[async_trait::async_trait]
    impl AttachmentRepository for FilledMeanwhile {
        async fn find(
            &self,
            company_id: Uuid,
            observation_id: Uuid,
            id: Uuid,
        ) -> Result<Option<Attachment>, shared_kernel::RepositoryError> {
            AttachmentRepository::find(&*self.0, company_id, observation_id, id).await
        }

        async fn of_observations(
            &self,
            company_id: Uuid,
            observation_ids: &[Uuid],
        ) -> Result<Vec<Attachment>, shared_kernel::RepositoryError> {
            self.0.of_observations(company_id, observation_ids).await
        }

        async fn is_saved(
            &self,
            company_id: Uuid,
            observation_id: Uuid,
            id: Uuid,
        ) -> Result<bool, shared_kernel::RepositoryError> {
            if matches!(
                self.1,
                Insert::StallsAndCannotTell | Insert::FailsAndCannotTell
            ) {
                return Err(shared_kernel::RepositoryError::Conflict(
                    "locked".to_string(),
                ));
            }
            self.0.is_saved(company_id, observation_id, id).await
        }

        async fn add(
            &self,
            attachment: &Attachment,
            action: ActionPerformed,
        ) -> Result<bool, shared_kernel::RepositoryError> {
            match self.1 {
                Insert::FullMeanwhile => Ok(false),
                Insert::StallsBeforeCommit | Insert::StallsAndCannotTell => {
                    self.2.notify_one();
                    std::future::pending().await
                }
                Insert::StallsAfterCommit => {
                    self.0.add(attachment, action).await?;
                    self.2.notify_one();
                    std::future::pending().await
                }
                Insert::FailsBeforeCommit => Err(lost_answer()),
                Insert::FailsAfterCommit | Insert::FailsAndCannotTell => {
                    self.0.add(attachment, action).await?;
                    Err(lost_answer())
                }
            }
        }

        async fn add_once(
            &self,
            attachment: &Attachment,
            action: ActionPerformed,
        ) -> Result<Added, shared_kernel::RepositoryError> {
            self.0.add_once(attachment, action).await
        }

        async fn mark_removed(
            &self,
            attachment: &Attachment,
            action: ActionPerformed,
        ) -> Result<bool, shared_kernel::RepositoryError> {
            self.0.mark_removed(attachment, action).await
        }
    }

    #[tokio::test]
    async fn the_limit_reached_meanwhile_deletes_the_stored_objects() {
        let world = World::new();
        let observation = inspection(&world);
        let mut lookups = world.lookups();
        lookups.attachments = filled_meanwhile(&world, Insert::FullMeanwhile);
        let usecase =
            SendAttachmentUseCase::new(lookups, world.store.clone(), world.storage.clone());
        let owner = world.owner();
        let permit = usecase.authorize(&owner, observation.id()).await.unwrap();

        let result = usecase
            .handle(
                &owner,
                SendAttachmentRequest {
                    permit,
                    body: chunks(&photo(8, 8, ImageFormat::Png), 7),
                },
            )
            .await;

        assert_eq!(limit(result), "Esta observação já tem 10 fotos.");
        assert!(world.storage.keys().is_empty());
        assert_eq!(world.storage.deleted().len(), 2);
    }

    async fn save_answers_an_error(world: &World, insert: Insert) {
        let observation = inspection(world);
        let mut lookups = world.lookups();
        lookups.attachments = filled_meanwhile(world, insert);
        let usecase =
            SendAttachmentUseCase::new(lookups, world.store.clone(), world.storage.clone());
        let owner = world.owner();
        let permit = usecase.authorize(&owner, observation.id()).await.unwrap();

        let result = usecase
            .handle(
                &owner,
                SendAttachmentRequest {
                    permit,
                    body: chunks(&photo(8, 8, ImageFormat::Png), 7),
                },
            )
            .await;

        assert!(matches!(
            result.err(),
            Some(UseCaseError::Repository(
                shared_kernel::RepositoryError::Unexpected(_)
            ))
        ));
    }

    #[tokio::test]
    async fn a_save_committed_that_answers_an_error_keeps_the_objects() {
        let world = World::new();

        save_answers_an_error(&world, Insert::FailsAfterCommit).await;

        let saved = world.store.attachments();
        assert_eq!(saved.len(), 1);
        assert!(world.storage.object(&saved[0].key()).is_some());
        assert!(
            world
                .storage
                .object(&saved[0].preview_key().unwrap())
                .is_some()
        );
        assert!(world.storage.deleted().is_empty());
    }

    #[tokio::test]
    async fn a_save_not_made_that_answers_an_error_deletes_the_objects() {
        let world = World::new();

        save_answers_an_error(&world, Insert::FailsBeforeCommit).await;

        assert!(world.store.attachments().is_empty());
        assert!(world.storage.keys().is_empty());
        assert_eq!(world.storage.deleted().len(), 2);
    }

    #[tokio::test]
    async fn a_save_that_answers_an_error_keeps_the_objects_when_it_cannot_tell_whether_it_was_made()
     {
        let world = World::new();

        save_answers_an_error(&world, Insert::FailsAndCannotTell).await;

        assert_eq!(world.storage.keys().len(), 2);
        assert!(world.storage.deleted().is_empty());
    }

    async fn cut(
        world: &World,
        usecase: SendAttachmentUseCase,
        body: ByteStream,
        reached: impl std::future::Future<Output = ()>,
    ) {
        let owner = world.owner();
        let permit = usecase
            .authorize(&owner, inspection(world).id())
            .await
            .unwrap();

        tokio::select! {
            _ = usecase.handle(&owner, SendAttachmentRequest { permit, body }) => {
                panic!("the request should still be running")
            }
            () = reached => {}
        }
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn a_request_dropped_while_storing_leaves_no_object() {
        let world = World::new();
        let stalled = chunks(&video(1024), 100)
            .chain(futures_util::stream::pending())
            .boxed();

        cut(
            &world,
            usecase(&world),
            stalled,
            tokio::time::sleep(std::time::Duration::from_millis(100)),
        )
        .await;

        assert!(world.storage.keys().is_empty());
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn a_request_dropped_after_storing_and_before_saving_deletes_the_objects() {
        let world = World::new();
        let mut lookups = world.lookups();
        let repository = filled_meanwhile(&world, Insert::StallsBeforeCommit);
        lookups.attachments = repository.clone();
        let usecase =
            SendAttachmentUseCase::new(lookups, world.store.clone(), world.storage.clone());

        cut(
            &world,
            usecase,
            chunks(&photo(8, 8, ImageFormat::Png), 7),
            repository.2.notified(),
        )
        .await;

        assert!(world.storage.keys().is_empty());
        assert_eq!(world.storage.deleted().len(), 2);
        assert!(world.store.attachments().is_empty());
    }

    #[tokio::test]
    async fn a_request_dropped_after_the_commit_never_deletes_the_objects() {
        let world = World::new();
        let mut lookups = world.lookups();
        let repository = filled_meanwhile(&world, Insert::StallsAfterCommit);
        lookups.attachments = repository.clone();
        let usecase =
            SendAttachmentUseCase::new(lookups, world.store.clone(), world.storage.clone());

        cut(
            &world,
            usecase,
            chunks(&photo(8, 8, ImageFormat::Png), 7),
            repository.2.notified(),
        )
        .await;

        let saved = world.store.attachments();
        assert_eq!(saved.len(), 1);
        assert!(world.storage.object(&saved[0].key()).is_some());
        assert!(
            world
                .storage
                .object(&saved[0].preview_key().unwrap())
                .is_some()
        );
        assert!(world.storage.deleted().is_empty());
    }

    #[tokio::test]
    async fn a_request_dropped_before_saving_keeps_the_objects_when_it_cannot_tell_whether_it_was_saved()
     {
        let world = World::new();
        let mut lookups = world.lookups();
        let repository = filled_meanwhile(&world, Insert::StallsAndCannotTell);
        lookups.attachments = repository.clone();
        let usecase =
            SendAttachmentUseCase::new(lookups, world.store.clone(), world.storage.clone());

        cut(
            &world,
            usecase,
            chunks(&photo(8, 8, ImageFormat::Png), 7),
            repository.2.notified(),
        )
        .await;

        assert_eq!(world.storage.keys().len(), 2);
        assert!(world.storage.deleted().is_empty());
    }

    #[test]
    fn an_unsaved_guard_dropped_outside_a_runtime_does_nothing() {
        let world = World::new();
        let observation = inspection(&world);
        let upload = AttachmentUpload::new(
            observation.company_id(),
            observation.id(),
            shared_kernel::storage::MediaType::Png,
            world.ana,
        )
        .unwrap();
        world.storage.insert(&upload.key(), b"PK");

        drop(Unsaved::new(
            world.storage.clone(),
            world.store.clone(),
            &observation,
            &upload,
        ));

        assert_eq!(world.storage.keys(), [upload.key()]);
    }

    #[tokio::test]
    async fn only_the_author_the_owner_or_observation_update_may_send() {
        let world = World::new();
        let observation = inspection(&world);
        let usecase = usecase(&world);

        let stranger_member = usecase
            .authorize(
                &world.member(world.joao, &["observation:read"]),
                observation.id(),
            )
            .await;
        let updater = usecase
            .authorize(
                &world.member(world.joao, &["observation:update"]),
                observation.id(),
            )
            .await;
        let key = usecase
            .authorize(
                &integration(world.company_id, &["observation:update"]),
                observation.id(),
            )
            .await;
        let unknown_reader = usecase
            .authorize(&world.member(world.joao, &[]), Uuid::now_v7())
            .await;
        let unknown_updater = usecase
            .authorize(
                &world.member(world.joao, &["observation:update"]),
                Uuid::now_v7(),
            )
            .await;
        let other_company = usecase.authorize(&world.stranger(), observation.id()).await;

        assert!(matches!(stranger_member, Err(UseCaseError::Forbidden(_))));
        assert!(updater.is_ok());
        assert!(matches!(key, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(unknown_reader, Err(UseCaseError::Forbidden(_))));
        assert!(matches!(
            unknown_updater,
            Err(UseCaseError::NotFound("observation"))
        ));
        assert!(matches!(
            other_company,
            Err(UseCaseError::NotFound("observation"))
        ));
    }
}
