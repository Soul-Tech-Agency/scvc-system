//! Receiving one file: the media from its first bytes, the size and SHA-256 while it streams
//! to the bucket, a photo's preview, and the `Unsaved` guard that deletes what was stored when
//! the save does not happen (the contract attachments' `send.rs` steps, Decision 4).
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use shared_kernel::storage::{ByteStream, FileStorage};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::usecases::contract_attachment::preview::preview;
use crate::enterprise::entities::document::VersionUpload;
use crate::enterprise::value_objects::document_media::{
    DocumentMedia, photo_has_exif, photo_has_metadata,
};

const SNIFF_BYTES: usize = 64;

#[derive(Default)]
struct Reading {
    size_bytes: u64,
    hasher: Sha256,
    over_limit: bool,
}

#[derive(Clone)]
struct Meter {
    media: DocumentMedia,
    reading: Arc<Mutex<Reading>>,
}

fn locked(reading: &Mutex<Reading>) -> MutexGuard<'_, Reading> {
    reading.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Meter {
    fn new(media: DocumentMedia) -> Self {
        Self {
            media,
            reading: Arc::default(),
        }
    }

    fn over_limit(&self) -> Option<UseCaseError> {
        let reading = locked(&self.reading);
        if !reading.over_limit {
            return None;
        }
        self.media
            .check_size(reading.size_bytes)
            .err()
            .map(Into::into)
    }

    fn finish(&self) -> (u64, String) {
        let reading = locked(&self.reading);
        (
            reading.size_bytes,
            hex::encode(reading.hasher.clone().finalize()),
        )
    }

    fn wrap(&self, body: ByteStream) -> ByteStream {
        futures_util::stream::unfold(
            (body, self.clone(), false),
            |(mut body, meter, done)| async move {
                if done {
                    return None;
                }
                let chunk = match body.next().await? {
                    Ok(chunk) => chunk,
                    Err(error) => return Some((Err(error), (body, meter, true))),
                };
                let size_bytes = {
                    let mut reading = locked(&meter.reading);
                    reading.size_bytes += chunk.len() as u64;
                    if reading.size_bytes > meter.media.limit_bytes() {
                        reading.over_limit = true;
                    } else {
                        reading.hasher.update(&chunk);
                    }
                    reading.size_bytes
                };
                if size_bytes > meter.media.limit_bytes() {
                    return Some((
                        Err(meter
                            .media
                            .check_size(size_bytes)
                            .err()
                            .map_or_else(|| UseCaseError::NotFound("file"), Into::into)),
                        (body, meter, true),
                    ));
                }
                Some((Ok(chunk), (body, meter, false)))
            },
        )
        .boxed()
    }
}

fn single(bytes: Bytes) -> ByteStream {
    futures_util::stream::once(async move { Ok(bytes) }).boxed()
}

/// The body after its first bytes were read: its media and what is left to stream.
pub struct Incoming {
    pub media: DocumentMedia,
    head: Bytes,
    rest: ByteStream,
}

pub async fn incoming(body: ByteStream) -> Result<Incoming, UseCaseError> {
    let mut body = body.fuse();
    let mut head = BytesMut::new();
    while head.len() < SNIFF_BYTES {
        match body.next().await {
            Some(chunk) => head.extend_from_slice(&chunk?),
            None => break,
        }
    }
    let media = DocumentMedia::sniff(&head)?;
    Ok(Incoming {
        media,
        head: head.freeze(),
        rest: body.boxed(),
    })
}

impl Incoming {
    fn body(self) -> ByteStream {
        single(self.head).chain(self.rest).boxed()
    }

    /// Reads a whole file of at most its media's limit (an XML before it is parsed, a photo
    /// before its preview).
    pub async fn whole(self) -> Result<Bytes, UseCaseError> {
        let media = self.media;
        let meter = Meter::new(media);
        let chunks: Vec<Bytes> = meter
            .wrap(self.body())
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<_, _>>()?;
        if let Some(error) = meter.over_limit() {
            return Err(error);
        }
        let bytes = Bytes::from(chunks.concat());
        media.check_size(bytes.len() as u64)?;
        Ok(bytes)
    }
}

/// What was stored for one upload.
pub struct Stored {
    pub size_bytes: u64,
    pub sha256: String,
}

pub enum Content {
    /// Streamed to the bucket as it arrives (a PDF, never held in memory).
    Stream(Incoming),
    /// Already read whole (an XML that was parsed, or a photo).
    Whole(DocumentMedia, Bytes),
}

/// Stores the file (and a photo's preview), counting and hashing it.
pub async fn store(
    file_storage: &dyn FileStorage,
    upload: &VersionUpload,
    content: Content,
) -> Result<Stored, UseCaseError> {
    let (media, bytes) = match content {
        Content::Stream(incoming) if incoming.media.is_photo() => {
            let media = incoming.media;
            (media, incoming.whole().await?)
        }
        Content::Stream(incoming) => {
            let meter = Meter::new(incoming.media);
            let body = meter.wrap(incoming.body());
            if let Err(error) = file_storage.put(&upload.key(), body).await {
                return Err(meter.over_limit().unwrap_or(error));
            }
            let (size_bytes, sha256) = meter.finish();
            upload.media.check_size(size_bytes)?;
            return Ok(Stored { size_bytes, sha256 });
        }
        Content::Whole(media, bytes) => (media, bytes),
    };
    media.check_size(bytes.len() as u64)?;
    if photo_has_exif(media, &bytes) {
        return Err(photo_has_metadata().into());
    }
    let sha256 = hex::encode(Sha256::digest(&bytes));
    let size_bytes = bytes.len() as u64;
    if let Some(preview_key) = upload.preview_key() {
        let preview = preview(bytes.clone()).await?;
        file_storage.put(&upload.key(), single(bytes)).await?;
        file_storage
            .put(&preview_key, single(Bytes::from(preview)))
            .await?;
    } else {
        file_storage.put(&upload.key(), single(bytes)).await?;
    }
    Ok(Stored { size_bytes, sha256 })
}

/// Deletes the stored objects of an upload that was not saved. Dropped without a verdict (a
/// request cut midway), it asks the repository, waiting for a save in flight, and deletes them
/// only when the version was not saved.
pub struct Unsaved {
    file_storage: Arc<dyn FileStorage>,
    documents: Arc<dyn DocumentRepository>,
    company_id: Uuid,
    version_id: Uuid,
    keys: Vec<String>,
    settled: bool,
}

async fn delete_unless_saved(
    file_storage: &dyn FileStorage,
    documents: &dyn DocumentRepository,
    (company_id, version_id): (Uuid, Uuid),
    keys: &[String],
) {
    match documents.version_saved(company_id, version_id).await {
        Ok(false) => delete_all(file_storage, version_id, keys).await,
        Ok(true) => {}
        Err(_) => tracing::warn!(
            %version_id,
            "could not tell whether a document version was saved; its objects are kept"
        ),
    }
}

async fn delete_all(file_storage: &dyn FileStorage, version_id: Uuid, keys: &[String]) {
    for key in keys {
        if file_storage.delete(key).await.is_err() {
            tracing::warn!(%version_id, "could not delete a discarded document version's object");
        }
    }
}

impl Unsaved {
    pub fn new(
        file_storage: Arc<dyn FileStorage>,
        documents: Arc<dyn DocumentRepository>,
        upload: &VersionUpload,
    ) -> Self {
        Self {
            file_storage,
            documents,
            company_id: upload.company_id,
            version_id: upload.id,
            keys: upload.keys(),
            settled: false,
        }
    }

    /// The version is in the database: from here on its objects are never deleted.
    pub fn mark_saved(&mut self) {
        self.settled = true;
    }

    /// Before any save, or when the repository answered that the version was not saved.
    pub async fn discard(mut self) {
        if self.settled {
            return;
        }
        self.settled = true;
        delete_all(&*self.file_storage, self.version_id, &self.keys).await;
    }

    /// After a save that answered an error, which may still have reached the database: deletes
    /// the objects only when the repository answers that the version was not saved.
    pub async fn discard_unless_saved(mut self) {
        if self.settled {
            return;
        }
        delete_unless_saved(
            &*self.file_storage,
            &*self.documents,
            (self.company_id, self.version_id),
            &self.keys,
        )
        .await;
        self.settled = true;
    }
}

impl Drop for Unsaved {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        let file_storage = self.file_storage.clone();
        let documents = self.documents.clone();
        let ids = (self.company_id, self.version_id);
        let keys = std::mem::take(&mut self.keys);
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                delete_unless_saved(&*file_storage, &*documents, ids, &keys).await;
            });
        }
    }
}

/// An XML is accepted only as a nota fiscal (Decision 4).
pub fn xml_only_as_invoice() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: "Um XML só pode ser anexado como Nota fiscal.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::storage::InMemoryFileStorage;

    use super::*;

    fn body(chunks: Vec<Vec<u8>>) -> ByteStream {
        futures_util::stream::iter(chunks.into_iter().map(|chunk| Ok(Bytes::from(chunk)))).boxed()
    }

    #[tokio::test]
    async fn a_pdf_streams_to_the_bucket_with_its_size_and_hash() {
        let storage = InMemoryFileStorage::default();
        let upload = VersionUpload::new(Uuid::now_v7(), DocumentMedia::Pdf);
        let incoming = incoming(body(vec![b"%PDF-1.7\n".to_vec(), b"abc".to_vec()]))
            .await
            .unwrap();

        let stored = store(&storage, &upload, Content::Stream(incoming))
            .await
            .unwrap();

        assert_eq!(stored.size_bytes, 12);
        assert_eq!(stored.sha256, hex::encode(Sha256::digest(b"%PDF-1.7\nabc")));
        assert_eq!(storage.object(&upload.key()).unwrap(), b"%PDF-1.7\nabc");
    }

    #[tokio::test]
    async fn an_xml_past_1_mb_stops_with_its_message() {
        let mut xml = b"<?xml version=\"1.0\"?>".to_vec();
        xml.resize(1024 * 1024 + 1, b' ');
        let incoming = incoming(body(vec![xml])).await.unwrap();

        let error = incoming.whole().await.unwrap_err();

        assert!(matches!(
            error,
            UseCaseError::Domain(DomainError::Invalid { field: "file", message }) if message == "O XML passa de 1 MB."
        ));
    }
}
