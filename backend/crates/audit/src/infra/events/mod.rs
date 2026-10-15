mod action_performed;
mod company_purged;
mod partner_purged;
mod request_handled;
mod user_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::anonymize_records::AnonymizeRecordsUseCase;
use crate::application::usecases::change_record::register::RegisterChangeRecordUseCase;
use crate::application::usecases::request_record::register::RegisterRequestRecordUseCase;
use crate::infra::database::change_record_repository::PgChangeRecordRepository;
use crate::infra::database::purged_subject_repository::PgPurgedSubjectRepository;
use crate::infra::database::request_record_repository::PgRequestRecordRepository;
use action_performed::ActionPerformedSubscriber;
use company_purged::CompanyPurgedSubscriber;
use partner_purged::PartnerPurgedSubscriber;
use request_handled::RequestHandledSubscriber;
use user_purged::UserPurgedSubscriber;

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let requests = Arc::new(PgRequestRecordRepository::new(pool.clone()));
    let changes = Arc::new(PgChangeRecordRepository::new(pool.clone()));
    let subjects = Arc::new(PgPurgedSubjectRepository::new(pool));

    vec![
        Arc::new(RequestHandledSubscriber::new(
            RegisterRequestRecordUseCase::new(requests),
        )),
        Arc::new(ActionPerformedSubscriber::new(
            RegisterChangeRecordUseCase::new(changes),
        )),
        Arc::new(UserPurgedSubscriber::new(AnonymizeRecordsUseCase::new(
            subjects.clone(),
        ))),
        Arc::new(PartnerPurgedSubscriber::new(AnonymizeRecordsUseCase::new(
            subjects.clone(),
        ))),
        Arc::new(CompanyPurgedSubscriber::new(AnonymizeRecordsUseCase::new(
            subjects,
        ))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn registers_one_subscriber_per_event_audit_consumes() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        let registered: Vec<(&str, &str)> = subscribers(pool)
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("audit.RequestHandled", "RequestHandled"),
                ("audit.ActionPerformed", "ActionPerformed"),
                ("audit.UserPurged", "UserPurged"),
                ("audit.PartnerPurged", "PartnerPurged"),
                ("audit.CompanyPurged", "CompanyPurged"),
            ]
        );
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        for subscriber in subscribers(pool) {
            assert_eq!(
                subscriber.name(),
                format!("audit.{}", subscriber.event_type())
            );
        }
    }
}
