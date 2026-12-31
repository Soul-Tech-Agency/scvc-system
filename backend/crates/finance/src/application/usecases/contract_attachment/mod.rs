pub mod get_file;
pub mod parent;
pub mod remove;
pub mod send;
#[cfg(test)]
pub(crate) mod test_photo;
#[cfg(test)]
mod usecase_tests;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures_util::StreamExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::storage::{ByteStream, FileStorage, MediaType};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::contract_attachment_repository::AttachmentRemoved;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_attachment::{ContractAttachment, POLICY, position_of};

pub fn system_name(
    contract: &Contract,
    all: &[ContractAttachment],
    attachment: &ContractAttachment,
) -> String {
    attachment.file_name(contract.number(), position_of(all, attachment.id()))
}

pub fn attachment_state(attachment: &ContractAttachment, file_name: &str) -> Value {
    let removal = attachment.removal();
    json!({
        "id": attachment.id(),
        "contract_id": attachment.contract_id(),
        "file_name": file_name,
        "kind": attachment.kind().as_str(),
        "content_type": attachment.content_type(),
        "size_bytes": attachment.size_bytes(),
        "sha256": attachment.sha256(),
        "uploaded_by": attachment.uploaded_by(),
        "uploaded_at": attachment.uploaded_at(),
        "removed_by": removal.map(|removal| removal.removed_by),
        "removed_at": removal.map(|removal| removal.removed_at),
        "original_name": attachment.original_name().map(|name| name.as_str()),
    })
}

pub fn removal_action(
    actor: &Actor,
    contract: &Contract,
    all: &[ContractAttachment],
    before: &ContractAttachment,
    after: &ContractAttachment,
) -> ActionPerformed {
    let file_name = system_name(contract, all, before);
    ActionPerformed::new(
        actor,
        "finance.contract_attachment.remove",
        "contract_attachment",
        after.id(),
    )
    .before(attachment_state(before, &file_name))
    .after(attachment_state(after, &file_name))
    .personal_fields(["/original_name"])
    .subject_ids([contract.partner_id()])
}

pub async fn delete_objects(file_storage: &dyn FileStorage, attachment: &ContractAttachment) {
    for key in attachment.keys() {
        if file_storage.delete(&key).await.is_err() {
            tracing::warn!(attachment_id = %attachment.id(), "could not delete a removed contract attachment's object");
        }
    }
}

pub fn remover(actor: &Actor) -> Result<Uuid, UseCaseError> {
    match actor.caller().kind() {
        shared_kernel::CallerKind::User(id) | shared_kernel::CallerKind::Integration(id) => Ok(*id),
        shared_kernel::CallerKind::Anonymous => Err(UseCaseError::Unauthenticated),
        shared_kernel::CallerKind::System => Err(UseCaseError::Forbidden("user")),
    }
}

/// Only the owner, in person, takes a signed copy from a closed contract (user, 2026-11-27,
/// P-114).
pub fn removes_from_closed(actor: &Actor) -> bool {
    let caller = actor.caller();
    actor.is_owner() && caller.user_id().is_some() && caller.assistant_connection_id().is_none()
}

pub fn only_the_owner(message: &str) -> UseCaseError {
    UseCaseError::ForbiddenBecause {
        permission: "owner",
        message: message.to_string(),
    }
}

pub fn check_removed(outcome: AttachmentRemoved) -> Result<(), UseCaseError> {
    match outcome {
        AttachmentRemoved::Removed => Ok(()),
        AttachmentRemoved::Gone => Err(UseCaseError::NotFound("attachment")),
        AttachmentRemoved::ContractClosed => Err(only_the_owner(
            "Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato.",
        )),
    }
}

#[derive(Default)]
struct Reading {
    size_bytes: u64,
    hasher: Sha256,
    over_limit: bool,
}

#[derive(Clone)]
pub(crate) struct Meter {
    media: MediaType,
    reading: Arc<Mutex<Reading>>,
}

fn locked(reading: &Mutex<Reading>) -> MutexGuard<'_, Reading> {
    reading.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Meter {
    pub(crate) fn new(media: MediaType) -> Self {
        Self {
            media,
            reading: Arc::default(),
        }
    }

    pub(crate) fn over_limit(&self) -> Option<UseCaseError> {
        let reading = locked(&self.reading);
        if !reading.over_limit {
            return None;
        }
        POLICY
            .check_size(self.media, reading.size_bytes)
            .err()
            .map(Into::into)
    }

    pub(crate) fn finish(&self) -> (u64, String) {
        let reading = locked(&self.reading);
        (
            reading.size_bytes,
            hex::encode(reading.hasher.clone().finalize()),
        )
    }

    pub(crate) fn wrap(&self, body: ByteStream) -> ByteStream {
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
                    if reading.size_bytes > POLICY.limit_bytes(meter.media) {
                        reading.over_limit = true;
                    } else {
                        reading.hasher.update(&chunk);
                    }
                    reading.size_bytes
                };
                match POLICY.check_size(meter.media, size_bytes) {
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
        let meter = Meter::new(MediaType::Pdf);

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
    async fn a_pdf_stops_with_an_error_at_the_first_byte_past_20_mb() {
        let meter = Meter::new(MediaType::Pdf);
        let chunk = vec![0; 4 * 1024 * 1024];

        let read: Vec<_> = meter.wrap(body(vec![chunk.clone(); 6])).collect().await;

        assert_eq!(read.len(), 6);
        assert!(matches!(
            read.last(),
            Some(Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid { field: "file", message })))
                if message == "O arquivo passa de 20 MB."
        ));
        assert!(meter.over_limit().is_some());
    }
}
