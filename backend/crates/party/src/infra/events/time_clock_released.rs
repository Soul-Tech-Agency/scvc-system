use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, InboxEntry, TimeClockReleased};

use crate::application::usecases::member::add_employee_access::{
    AddEmployeeAccessRequest, AddEmployeeAccessUseCase,
};

pub struct TimeClockReleasedSubscriber {
    usecase: AddEmployeeAccessUseCase,
}

impl TimeClockReleasedSubscriber {
    pub fn new(usecase: AddEmployeeAccessUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for TimeClockReleasedSubscriber {
    fn name(&self) -> &'static str {
        "party.TimeClockReleased"
    }

    fn event_type(&self) -> &'static str {
        TimeClockReleased::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: TimeClockReleased = event
            .decode()
            .map_err(|_| "could not decode the TimeClockReleased payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                AddEmployeeAccessRequest {
                    employee_id: payload.employee_id,
                    user_id: payload.user_id,
                    released_at: event.occurred_at,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            added = response.data.is_some(),
            "TimeClockReleased handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use shared_kernel::Caller;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, bruno, company_owned_by};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::migrate;
    use crate::infra::database::user_repository::PgUserRepository;

    struct Setup {
        pool: PgPool,
        users: Arc<PgUserRepository>,
        companies: Arc<PgCompanyRepository>,
        company: Company,
        ana_id: Uuid,
    }

    fn action(id: Uuid) -> shared_kernel::events::ActionPerformed {
        shared_kernel::events::ActionPerformed::new(&anonymous(), "party.test", "test", id)
    }

    async fn setup(pool: PgPool, ana_is: Option<Role>) -> Setup {
        migrate(&pool).await;
        let (bruno, ana) = (bruno(), ana());
        let users = Arc::new(PgUserRepository::new(pool.clone()));
        for user in [&bruno, &ana] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let companies = Arc::new(PgCompanyRepository::new(pool.clone()));
        let mut company = company_owned_by(bruno.id());
        if let Some(role) = ana_is {
            company.add_member(ana.id(), role, BTreeSet::new()).unwrap();
        }
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        Setup {
            pool,
            users,
            companies,
            company,
            ana_id: ana.id(),
        }
    }

    fn released(company_id: Uuid, user_id: Uuid) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &TimeClockReleased {
                company_id,
                employee_id: Uuid::now_v7(),
                user_id,
            },
        )
    }

    fn subscriber(s: &Setup) -> TimeClockReleasedSubscriber {
        subscriber_when(s, true)
    }

    fn subscriber_when(s: &Setup, linked: bool) -> TimeClockReleasedSubscriber {
        TimeClockReleasedSubscriber::new(AddEmployeeAccessUseCase::new(
            s.users.clone(),
            s.companies.clone(),
            Arc::new(FakeEmployeeDirectory(linked)),
        ))
    }

    async fn added(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM outbox.events WHERE event_type = 'MemberAdded'")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn inbox(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM party.inbox WHERE subscriber = 'party.TimeClockReleased'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_event_delivered_twice_adds_one_member_without_permissions(pool: PgPool) {
        let s = setup(pool, None).await;
        let event = released(s.company.id(), s.ana_id);

        subscriber(&s).handle(&event).await.unwrap();
        subscriber(&s).handle(&event).await.unwrap();

        let company = s
            .companies
            .find_by_id(s.company.id())
            .await
            .unwrap()
            .unwrap();
        let member = company.active_member_of(s.ana_id).unwrap();
        assert_eq!(member.role(), Role::Restricted);
        assert!(member.permissions().is_empty());
        assert_eq!(added(&s.pool).await, 1);
        assert_eq!(inbox(&s.pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn someone_who_is_already_a_member_keeps_the_role(pool: PgPool) {
        let s = setup(pool, Some(Role::Owner)).await;

        subscriber(&s)
            .handle(&released(s.company.id(), s.ana_id))
            .await
            .unwrap();

        let company = s
            .companies
            .find_by_id(s.company.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            company.active_member_of(s.ana_id).unwrap().role(),
            Role::Owner
        );
        assert_eq!(added(&s.pool).await, 0);
        assert_eq!(inbox(&s.pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn an_account_or_a_company_that_is_gone_records_only_the_inbox(pool: PgPool) {
        let s = setup(pool, None).await;

        for event in [
            released(s.company.id(), Uuid::now_v7()),
            released(Uuid::now_v7(), s.ana_id),
        ] {
            subscriber(&s).handle(&event).await.unwrap();
        }

        assert_eq!(added(&s.pool).await, 0);
        assert_eq!(inbox(&s.pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn an_employee_no_longer_linked_records_only_the_inbox(pool: PgPool) {
        let s = setup(pool, None).await;

        subscriber_when(&s, false)
            .handle(&released(s.company.id(), s.ana_id))
            .await
            .unwrap();

        assert_eq!(added(&s.pool).await, 0);
        assert_eq!(inbox(&s.pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_membership_ended_after_the_release_stays_ended_and_one_before_does_not_matter(
        pool: PgPool,
    ) {
        let mut s = setup(pool, Some(Role::Restricted)).await;
        let before = released(s.company.id(), s.ana_id);
        let member_id = s.company.active_member_of(s.ana_id).unwrap().id();
        s.company.remove_member(member_id).unwrap();
        s.companies
            .save(&s.company, &action(member_id), &[])
            .await
            .unwrap();
        let after = released(s.company.id(), s.ana_id);

        subscriber(&s).handle(&before).await.unwrap();
        assert_eq!(added(&s.pool).await, 0);
        assert_eq!(inbox(&s.pool).await, 1);

        subscriber(&s).handle(&after).await.unwrap();
        assert_eq!(added(&s.pool).await, 1);
        assert_eq!(inbox(&s.pool).await, 2);
    }
}
