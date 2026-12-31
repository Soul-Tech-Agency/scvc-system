pub mod get_file;
pub mod precheck;
pub mod remove;
pub mod send;
pub mod send_staged;
#[cfg(test)]
pub(crate) mod test_photo;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::storage::{ByteStream, MediaType};
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::attachment_repository::AttachmentRepository;
use crate::enterprise::entities::attachment::Attachment;
use crate::enterprise::value_objects::attachment_kind::AttachmentKind;

fn attachment_state(attachment: &Attachment) -> Value {
    let removal = attachment.removal();
    json!({
        "observation_id": attachment.observation_id(),
        "kind": attachment.kind().as_str(),
        "content_type": attachment.content_type(),
        "size_bytes": attachment.size_bytes(),
        "sha256": attachment.sha256(),
        "uploaded_by": attachment.uploaded_by(),
        "uploaded_at": attachment.uploaded_at(),
        "removed_by": removal.map(|removal| removal.removed_by),
        "removed_at": removal.map(|removal| removal.removed_at),
    })
}

async fn taken(
    attachments: &dyn AttachmentRepository,
    company_id: Uuid,
    observation_id: Uuid,
    kind: AttachmentKind,
) -> Result<usize, RepositoryError> {
    Ok(attachments
        .of_observations(company_id, &[observation_id])
        .await?
        .iter()
        .filter(|attachment| attachment.kind() == kind && !attachment.is_removed())
        .count())
}

#[derive(Default)]
struct Reading {
    size_bytes: u64,
    hasher: Sha256,
    over_limit: bool,
}

#[derive(Clone)]
struct Meter {
    media: MediaType,
    reading: Arc<Mutex<Reading>>,
}

fn locked(reading: &Mutex<Reading>) -> MutexGuard<'_, Reading> {
    reading.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Meter {
    fn new(media: MediaType) -> Self {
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
                match meter.media.check_size(size_bytes) {
                    Ok(()) => Some((Ok(chunk), (body, meter, false))),
                    Err(error) => Some((Err(error.into()), (body, meter, true))),
                }
            },
        )
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use super::*;

    fn body(chunks: Vec<Vec<u8>>) -> ByteStream {
        futures_util::stream::iter(chunks.into_iter().map(|chunk| Ok(Bytes::from(chunk)))).boxed()
    }

    #[tokio::test]
    async fn measures_and_hashes_what_passes() {
        let meter = Meter::new(MediaType::Jpeg);

        let read: Vec<_> = meter
            .wrap(body(vec![b"ab".to_vec(), b"c".to_vec()]))
            .collect()
            .await;

        assert!(read.iter().all(Result::is_ok));
        assert_eq!(
            meter.finish(),
            (
                3,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string()
            )
        );
        assert!(meter.over_limit().is_none());
    }

    #[tokio::test]
    async fn stops_with_an_error_at_the_first_byte_past_the_limit() {
        let meter = Meter::new(MediaType::Png);
        let chunk = vec![0; 4 * 1024 * 1024];

        let read: Vec<_> = meter
            .wrap(body(vec![
                chunk.clone(),
                chunk.clone(),
                chunk.clone(),
                chunk,
            ]))
            .collect()
            .await;

        assert_eq!(read.len(), 3);
        assert!(matches!(
            read.last(),
            Some(Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field: "file", message })))
                if message == "A foto passa de 10 MB."
        ));
        assert!(meter.over_limit().is_some());
    }
}
