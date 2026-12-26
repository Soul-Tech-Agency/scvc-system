mod company_purged;
mod print_image_deleted;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::ports::pdf_store::PdfStore;
use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::application::usecases::image::delete_files::DeleteImageFilesUseCase;
use crate::infra::database::issued_form_repository::PgIssuedFormRepository;
use company_purged::CompanyPurgedSubscriber;
use print_image_deleted::PrintImageDeletedSubscriber;

pub fn subscribers(
    pool: PgPool,
    pdfs: Arc<dyn PdfStore>,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    vec![
        Arc::new(CompanyPurgedSubscriber::new(PurgeCompanyDataUseCase::new(
            Arc::new(PgIssuedFormRepository::new(pool)),
            pdfs,
        ))),
        Arc::new(PrintImageDeletedSubscriber::new(
            DeleteImageFilesUseCase::new(file_storage),
        )),
    ]
}
