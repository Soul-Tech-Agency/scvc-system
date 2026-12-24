//! The stored objects of a file whose record may not have been saved, for the documents and the
//! contract attachments alike.
use shared_kernel::RepositoryError;
use shared_kernel::storage::FileStorage;
use uuid::Uuid;

/// Deletes the objects only when the repository answers that the record was not saved; when it
/// can't tell, they are kept.
pub(crate) async fn delete_unless_saved(
    file_storage: &dyn FileStorage,
    saved: impl Future<Output = Result<bool, RepositoryError>>,
    record: &'static str,
    id: Uuid,
    keys: &[String],
) {
    match saved.await {
        Ok(false) => delete_all(file_storage, record, id, keys).await,
        Ok(true) => {}
        Err(_) => tracing::warn!(
            record,
            %id,
            "could not tell whether a file's record was saved; its objects are kept"
        ),
    }
}

pub(crate) async fn delete_all(
    file_storage: &dyn FileStorage,
    record: &'static str,
    id: Uuid,
    keys: &[String],
) {
    for key in keys {
        if file_storage.delete(key).await.is_err() {
            tracing::warn!(record, %id, "could not delete a discarded file's object");
        }
    }
}
