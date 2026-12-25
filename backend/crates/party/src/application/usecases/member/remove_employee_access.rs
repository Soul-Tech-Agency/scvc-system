use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::end_membership;
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::application::usecases::require_system;
use crate::enterprise::entities::member::Member;

pub struct RemoveEmployeeAccessRequest {
    pub user_id: Option<Uuid>,
    pub terminated_on: NaiveDate,
    pub inbox: InboxEntry,
}

pub struct RemoveEmployeeAccessResponse {
    pub data: Option<Member>,
}

/// Ends the former employee's membership in the event's company, as the member `remove` does.
/// An owner, and a member added back after `terminated_on`, keep the access.
pub struct RemoveEmployeeAccessUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveEmployeeAccessUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveEmployeeAccessRequest,
    ) -> Result<RemoveEmployeeAccessResponse, UseCaseError> {
        require_system(actor.caller())?;

        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?;
        let target = company.as_ref().and_then(|company| {
            company
                .active_member_of(request.user_id?)
                .filter(|member| !member.is_owner())
                .filter(|member| member.joined_on() <= request.terminated_on)
                .cloned()
        });
        let (Some(mut company), Some(target)) = (company, target) else {
            self.company_repository.record_inbox(&request.inbox).await?;
            return Ok(RemoveEmployeeAccessResponse { data: None });
        };

        let ended = end_membership(actor, &mut company, &target)?;
        let saved = self
            .company_repository
            .save_with_inbox(
                &company,
                &ended.action,
                ended.event.as_slice(),
                &request.inbox,
            )
            .await?;

        Ok(RemoveEmployeeAccessResponse {
            data: saved.then_some(ended.member),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{DateTime, Utc};
    use shared_kernel::RepositoryError;
    use shared_kernel::events::MemberRemoved;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{company_owned_by, decode, owner_of};
    use crate::enterprise::entities::company::{Company, CompanyRecord};
    use crate::enterprise::entities::member::MemberRecord;
    use crate::enterprise::value_objects::member::role::Role;

    fn member(company: &Company, user_id: Uuid, role: Role, since: &str) -> Member {
        Member::restore(MemberRecord {
            id: Uuid::now_v7(),
            company_id: company.id(),
            user_id,
            role,
            permissions: BTreeSet::new(),
            created_at: since.parse::<DateTime<Utc>>().unwrap(),
            deleted_at: None,
        })
        .unwrap()
    }

    fn company(jose: Uuid, role: Role, since: &str) -> Company {
        let company = company_owned_by(Uuid::now_v7());
        let mut members = company.members().to_vec();
        members.push(member(&company, jose, role, since));
        Company::restore(CompanyRecord {
            id: company.id(),
            name: company.name().to_string(),
            document: company.document().clone(),
            kind: company.kind(),
            assistant_enabled: false,
            version: 1,
            created_at: company.created_at(),
            deleted_at: None,
            members,
            purge_request: None,
        })
        .unwrap()
    }

    fn entry() -> InboxEntry {
        InboxEntry {
            event_id: Uuid::now_v7(),
            subscriber: "party.EmployeeTerminated",
        }
    }

    fn request(user_id: Option<Uuid>, inbox: InboxEntry) -> RemoveEmployeeAccessRequest {
        RemoveEmployeeAccessRequest {
            user_id,
            terminated_on: "2026-09-30".parse().unwrap(),
            inbox,
        }
    }

    async fn handle(
        repository: &Arc<FakeCompanyRepository>,
        company: &Company,
        request: RemoveEmployeeAccessRequest,
    ) -> Option<Member> {
        RemoveEmployeeAccessUseCase::new(repository.clone())
            .handle(&Actor::system(Some(Uuid::now_v7()), company.id()), request)
            .await
            .unwrap()
            .data
    }

    fn only_the_inbox_was_written(repository: &FakeCompanyRepository, inbox: InboxEntry) {
        assert_eq!(repository.inbox(), [inbox]);
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn ends_the_membership_as_a_removal_with_one_member_removed() {
        let jose = Uuid::now_v7();
        let company = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let inbox = entry();

        let ended = handle(&repository, &company, request(Some(jose), inbox))
            .await
            .unwrap();

        let stored = repository.stored(company.id()).unwrap();
        assert!(stored.active_member_of(jose).is_none());
        assert_eq!(stored.owner_ids(), company.owner_ids());
        assert_eq!(repository.inbox(), [inbox]);
        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<MemberRemoved>(&events[0]),
            MemberRemoved {
                company_id: company.id(),
                user_id: jose,
                removed_at: ended.deleted_at().unwrap(),
            }
        );
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "party.member.remove");
        assert_eq!(actions[0].subject_ids, [jose]);
        assert!(actions[0].before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!actions[0].after.as_ref().unwrap()["deleted_at"].is_null());
    }

    #[tokio::test]
    async fn an_owner_keeps_the_access_even_beside_other_owners() {
        let carla = Uuid::now_v7();
        let company = company(carla, Role::Owner, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let inbox = entry();

        let ended = handle(&repository, &company, request(Some(carla), inbox)).await;

        assert!(ended.is_none());
        assert_eq!(repository.stored(company.id()), Some(company));
        only_the_inbox_was_written(&repository, inbox);
    }

    #[tokio::test]
    async fn the_last_owner_is_kept_without_reaching_the_last_owner_rule() {
        let company = company_owned_by(Uuid::now_v7());
        let owner = company.owner_ids()[0];
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let inbox = entry();

        let ended = RemoveEmployeeAccessUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, company.id()),
                RemoveEmployeeAccessRequest {
                    user_id: Some(owner),
                    terminated_on: "2999-01-01".parse().unwrap(),
                    inbox,
                },
            )
            .await
            .unwrap();

        assert!(ended.data.is_none());
        only_the_inbox_was_written(&repository, inbox);
    }

    #[tokio::test]
    async fn a_member_added_back_after_the_last_day_keeps_the_access_by_brasilias_date() {
        for (since, kept) in [
            ("2026-09-30T12:00:00Z", false),
            ("2026-10-01T02:59:59Z", false),
            ("2026-10-01T03:00:00Z", true),
            ("2026-10-05T12:00:00Z", true),
        ] {
            let jose = Uuid::now_v7();
            let company = company(jose, Role::Restricted, since);
            let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
            let inbox = entry();

            let ended = handle(&repository, &company, request(Some(jose), inbox)).await;

            assert_eq!(ended.is_none(), kept, "{since}");
            if kept {
                only_the_inbox_was_written(&repository, inbox);
            }
        }
    }

    #[tokio::test]
    async fn without_an_account_or_a_membership_only_the_inbox_is_written() {
        let jose = Uuid::now_v7();
        let mut left = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        left.remove_member_of(jose).unwrap();
        for user_id in [None, Some(jose), Some(Uuid::now_v7())] {
            let repository = Arc::new(FakeCompanyRepository::with(vec![left.clone()]));
            let inbox = entry();

            assert!(
                handle(&repository, &left, request(user_id, inbox))
                    .await
                    .is_none()
            );

            only_the_inbox_was_written(&repository, inbox);
        }
    }

    #[tokio::test]
    async fn a_removed_or_purged_company_writes_only_the_inbox() {
        let jose = Uuid::now_v7();
        let mut removed = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        removed.remove();
        for companies in [vec![removed.clone()], Vec::new()] {
            let repository = Arc::new(FakeCompanyRepository::with(companies));
            let inbox = entry();

            assert!(
                handle(&repository, &removed, request(Some(jose), inbox))
                    .await
                    .is_none()
            );

            only_the_inbox_was_written(&repository, inbox);
        }
    }

    #[tokio::test]
    async fn only_the_events_company_loses_the_member() {
        let jose = Uuid::now_v7();
        let merchant = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let farm = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            merchant.clone(),
            farm.clone(),
        ]));

        handle(&repository, &merchant, request(Some(jose), entry())).await;

        assert_eq!(repository.stored(farm.id()), Some(farm));
        assert_eq!(repository.events().len(), 1);
        assert_eq!(
            decode::<MemberRemoved>(&repository.events()[0]).company_id,
            merchant.id()
        );
    }

    #[tokio::test]
    async fn the_same_event_twice_ends_the_membership_once() {
        let jose = Uuid::now_v7();
        let company = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let inbox = entry();

        handle(&repository, &company, request(Some(jose), inbox)).await;
        let again = handle(&repository, &company, request(Some(jose), inbox)).await;

        assert!(again.is_none());
        assert_eq!(repository.events().len(), 1);
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn a_company_changed_meanwhile_is_a_conflict_to_deliver_again() {
        let jose = Uuid::now_v7();
        let company = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        repository.make_stale(company.id());

        let result = RemoveEmployeeAccessUseCase::new(repository.clone())
            .handle(
                &Actor::system(None, company.id()),
                request(Some(jose), entry()),
            )
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        assert!(repository.inbox().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_ends_an_employees_access() {
        let jose = Uuid::now_v7();
        let company = company(jose, Role::Restricted, "2026-03-01T12:00:00Z");
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let result = RemoveEmployeeAccessUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, company.owner_ids()[0]),
                request(Some(jose), entry()),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("system"))));
        assert!(repository.inbox().is_empty());
    }
}
