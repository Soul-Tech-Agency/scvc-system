pub mod delete;
pub mod delete_files;
pub mod draw;
pub mod list;
#[cfg(test)]
pub(crate) mod testing;
pub mod thumbnail;
pub mod upload;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::pdf_store::company_folder;

pub fn not_found() -> UseCaseError {
    UseCaseError::NotFound("image")
}

/// The print file's key and the preview's.
pub fn image_keys(company_id: Uuid, file_id: Uuid) -> [String; 2] {
    let key = format!("{}{file_id}", company_folder(company_id));
    let preview = format!("{key}.preview");
    [key, preview]
}
