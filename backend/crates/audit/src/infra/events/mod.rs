mod action_performed;
mod partner_purged;
mod request_handled;
mod user_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::change_record::register::RegisterChangeRecordUseCase;
use crate::application::usecases::records::anonymize::AnonymizeRecordsUseCase;
use crate::application::usecases::request_record::register::RegisterRequestRecordUseCase;
use crate::infra::database::{
    PgChangeRecordRepository, PgPurgedSubjectRepository, PgRequestRecordRepository,
};

pub(crate) fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let requests = Arc::new(PgRequestRecordRepository::new(pool.clone()));
    let changes = Arc::new(PgChangeRecordRepository::new(pool.clone()));
    let purged = Arc::new(PgPurgedSubjectRepository::new(pool));
    let anonymize =
        || AnonymizeRecordsUseCase::new(requests.clone(), changes.clone(), purged.clone());
    vec![
        Arc::new(request_handled::RequestHandledSubscriber::new(
            RegisterRequestRecordUseCase::new(requests.clone(), purged.clone()),
        )),
        Arc::new(action_performed::ActionPerformedSubscriber::new(
            RegisterChangeRecordUseCase::new(changes.clone(), purged.clone()),
        )),
        Arc::new(user_purged::UserPurgedSubscriber::new(anonymize())),
        Arc::new(partner_purged::PartnerPurgedSubscriber::new(anonymize())),
    ]
}
