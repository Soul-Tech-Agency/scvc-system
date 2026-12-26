pub mod database;
pub mod events;
pub mod http;

use std::sync::Arc;

use shared_kernel::storage::UploadPrecheck;
use sqlx::PgPool;

use crate::application::ports::member_directory::MemberDirectory;
use crate::application::ports::task_directory::TaskDirectory;
use crate::application::usecases::quote_file::QuoteFiles;
use crate::application::usecases::quote_file::precheck::QuoteFilePrecheck;
use crate::infra::database::purchase_request_repository::PgPurchaseRequestRepository;
use crate::infra::database::quote_file_repository::PgQuoteFileRepository;

fn quote_files(
    pool: &PgPool,
    members: Arc<dyn MemberDirectory>,
    tasks: Arc<dyn TaskDirectory>,
) -> QuoteFiles {
    QuoteFiles {
        requests: Arc::new(PgPurchaseRequestRepository::new(pool.clone())),
        files: Arc::new(PgQuoteFileRepository::new(pool.clone())),
        tasks,
        members,
    }
}

/// The checks of `procurement_quote_file`, for the uploads in parts.
pub fn quote_file_precheck(
    pool: PgPool,
    members: Arc<dyn MemberDirectory>,
    tasks: Arc<dyn TaskDirectory>,
) -> impl UploadPrecheck {
    QuoteFilePrecheck::new(quote_files(&pool, members, tasks))
}
