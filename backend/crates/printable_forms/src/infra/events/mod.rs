mod company_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::ports::pdf_store::PdfStore;
use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::infra::database::issued_form_repository::PgIssuedFormRepository;
use company_purged::CompanyPurgedSubscriber;

pub fn subscribers(pool: PgPool, pdfs: Arc<dyn PdfStore>) -> Vec<Arc<dyn EventSubscriber>> {
    vec![Arc::new(CompanyPurgedSubscriber::new(
        PurgeCompanyDataUseCase::new(Arc::new(PgIssuedFormRepository::new(pool)), pdfs),
    ))]
}
