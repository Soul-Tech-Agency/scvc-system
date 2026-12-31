mod company_export_ready;
mod company_purge_confirmed;
mod contact_change_confirmed;
mod employee_terminated;
mod time_clock_released;
mod user_confirmed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::usecases::company::confirm_purge::ConfirmCompanyPurgeUseCase;
use crate::application::usecases::company::purge::PurgeCompanyUseCase;
use crate::application::usecases::member::add_employee_access::AddEmployeeAccessUseCase;
use crate::application::usecases::member::remove_employee_access::RemoveEmployeeAccessUseCase;
use crate::application::usecases::user::apply_contact_change::ApplyContactChangeUseCase;
use crate::application::usecases::user::confirm::ConfirmUserUseCase;
use crate::infra::database::company_repository::PgCompanyRepository;
use crate::infra::database::contact_change_repository::PgContactChangeRepository;
use crate::infra::database::user_repository::PgUserRepository;
use company_export_ready::CompanyExportReadySubscriber;
use company_purge_confirmed::CompanyPurgeConfirmedSubscriber;
use contact_change_confirmed::ContactChangeConfirmedSubscriber;
use employee_terminated::EmployeeTerminatedSubscriber;
use time_clock_released::TimeClockReleasedSubscriber;
use user_confirmed::UserConfirmedSubscriber;

pub fn subscribers(
    pool: PgPool,
    employees: Arc<dyn EmployeeDirectory>,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let users = Arc::new(PgUserRepository::new(pool.clone()));
    let contact_changes = Arc::new(PgContactChangeRepository::new(pool.clone()));
    let companies = Arc::new(PgCompanyRepository::new(pool));
    vec![
        Arc::new(UserConfirmedSubscriber::new(ConfirmUserUseCase::new(
            users.clone(),
        ))),
        Arc::new(ContactChangeConfirmedSubscriber::new(
            ApplyContactChangeUseCase::new(users.clone(), contact_changes),
        )),
        Arc::new(CompanyPurgeConfirmedSubscriber::new(
            ConfirmCompanyPurgeUseCase::new(companies.clone()),
        )),
        Arc::new(CompanyExportReadySubscriber::new(PurgeCompanyUseCase::new(
            companies.clone(),
            file_storage,
        ))),
        Arc::new(EmployeeTerminatedSubscriber::new(
            RemoveEmployeeAccessUseCase::new(companies.clone()),
        )),
        Arc::new(TimeClockReleasedSubscriber::new(
            AddEmployeeAccessUseCase::new(users, companies, employees),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory;
    use crate::application::usecases::fixtures::no_files;

    #[tokio::test]
    async fn registers_one_subscriber_per_event_party_consumes_in_this_release() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        let registered: Vec<(&str, &str)> =
            subscribers(pool, Arc::new(FakeEmployeeDirectory(true)), no_files())
                .iter()
                .map(|subscriber| (subscriber.name(), subscriber.event_type()))
                .collect();

        assert_eq!(
            registered,
            [
                ("party.UserConfirmed", "UserConfirmed"),
                ("party.ContactChangeConfirmed", "ContactChangeConfirmed"),
                ("party.CompanyPurgeConfirmed", "CompanyPurgeConfirmed"),
                ("party.CompanyExportReady", "CompanyExportReady"),
                ("party.EmployeeTerminated", "EmployeeTerminated"),
                ("party.TimeClockReleased", "TimeClockReleased"),
            ]
        );
    }

    #[tokio::test]
    async fn every_subscriber_is_named_after_the_module_and_its_event() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();

        for subscriber in subscribers(pool, Arc::new(FakeEmployeeDirectory(true)), no_files()) {
            assert_eq!(
                subscriber.name(),
                format!("party.{}", subscriber.event_type())
            );
        }
    }
}
