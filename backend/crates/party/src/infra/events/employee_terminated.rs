use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    EmployeeTerminated, Event, EventEnvelope, EventSubscriber, InboxEntry,
};

use crate::application::usecases::member::remove_employee_access::{
    RemoveEmployeeAccessRequest, RemoveEmployeeAccessUseCase,
};

pub struct EmployeeTerminatedSubscriber {
    usecase: RemoveEmployeeAccessUseCase,
}

impl EmployeeTerminatedSubscriber {
    pub fn new(usecase: RemoveEmployeeAccessUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for EmployeeTerminatedSubscriber {
    fn name(&self) -> &'static str {
        "party.EmployeeTerminated"
    }

    fn event_type(&self) -> &'static str {
        EmployeeTerminated::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: EmployeeTerminated = event
            .decode()
            .map_err(|_| "could not decode the EmployeeTerminated payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RemoveEmployeeAccessRequest {
                    user_id: payload.user_id,
                    terminated_on: payload.terminated_on,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            ended = response.data.is_some(),
            "EmployeeTerminated handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use chrono::{Duration, NaiveDate, Utc};
    use shared_kernel::Caller;
    use shared_kernel::events::MemberRemoved;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::repositories::traits::company_repository::CompanyRepository;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{ana, anonymous, bruno, company_owned_by};
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::entities::user::User;
    use crate::enterprise::value_objects::member::role::Role;
    use crate::infra::database::company_repository::PgCompanyRepository;
    use crate::infra::database::testing::{migrate, outbox_types};
    use crate::infra::database::user_repository::PgUserRepository;

    struct Setup {
        pool: PgPool,
        companies: Arc<PgCompanyRepository>,
        company: Company,
        ana: User,
    }

    fn action(id: Uuid) -> shared_kernel::events::ActionPerformed {
        shared_kernel::events::ActionPerformed::new(&anonymous(), "party.test", "test", id)
    }

    async fn setup(pool: PgPool) -> Setup {
        migrate(&pool).await;
        let (bruno, ana) = (bruno(), ana());
        let users = PgUserRepository::new(pool.clone());
        for user in [&bruno, &ana] {
            users.register(user, &action(user.id()), &[]).await.unwrap();
        }
        let companies = Arc::new(PgCompanyRepository::new(pool.clone()));
        let mut company = company_owned_by(bruno.id());
        company
            .add_member(ana.id(), Role::Restricted, BTreeSet::new())
            .unwrap();
        companies
            .register(&company, &action(company.id()))
            .await
            .unwrap();
        Setup {
            pool,
            companies,
            company,
            ana,
        }
    }

    fn terminated(s: &Setup, terminated_on: NaiveDate) -> EventEnvelope {
        EventEnvelope::new(
            &Caller::system(Some(Uuid::now_v7())),
            &EmployeeTerminated {
                company_id: s.company.id(),
                employee_id: Uuid::now_v7(),
                user_id: Some(s.ana.id()),
                terminated_on,
            },
        )
    }

    fn subscriber(s: &Setup) -> EmployeeTerminatedSubscriber {
        EmployeeTerminatedSubscriber::new(RemoveEmployeeAccessUseCase::new(s.companies.clone()))
    }

    async fn removals(pool: &PgPool) -> Vec<MemberRemoved> {
        sqlx::query_scalar::<_, serde_json::Value>(
            "SELECT payload FROM outbox.events WHERE event_type = 'MemberRemoved'",
        )
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|payload| {
            serde_json::from_value::<EventEnvelope>(payload)
                .unwrap()
                .decode()
                .unwrap()
        })
        .collect()
    }

    async fn inbox(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM party.inbox WHERE subscriber = 'party.EmployeeTerminated'",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_event_ends_the_membership_with_one_member_removed_in_the_same_transaction(
        pool: PgPool,
    ) {
        let s = setup(pool).await;
        let event = terminated(&s, Utc::now().date_naive() + Duration::days(1));

        subscriber(&s).handle(&event).await.unwrap();
        subscriber(&s).handle(&event).await.unwrap();

        let (deleted_at, sent_with_it): (chrono::DateTime<Utc>, bool) = sqlx::query_as(
            "SELECT m.deleted_at,
                    EXISTS (SELECT 1 FROM outbox.events e
                            WHERE e.event_type = 'MemberRemoved' AND e.xmin = m.xmin)
             FROM party.members m WHERE m.user_id = $1",
        )
        .bind(s.ana.id())
        .fetch_one(&s.pool)
        .await
        .unwrap();
        let removals = removals(&s.pool).await;
        assert_eq!(removals.len(), 1);
        assert_eq!(removals[0].company_id, s.company.id());
        assert_eq!(removals[0].user_id, s.ana.id());
        assert_eq!(
            removals[0].removed_at.timestamp_micros(),
            deleted_at.timestamp_micros()
        );
        assert!(sent_with_it);
        assert_eq!(inbox(&s.pool).await, 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_late_event_keeps_the_membership_added_back_and_a_newer_one_ends_it(pool: PgPool) {
        let s = setup(pool).await;
        let today = Utc::now()
            .with_timezone(&chrono_tz::America::Sao_Paulo)
            .date_naive();
        let before = outbox_types(&s.pool).await;

        subscriber(&s)
            .handle(&terminated(&s, today - Duration::days(1)))
            .await
            .unwrap();
        let kept = s
            .companies
            .find_by_id(s.company.id())
            .await
            .unwrap()
            .unwrap();
        let after_the_late_one = outbox_types(&s.pool).await;
        subscriber(&s).handle(&terminated(&s, today)).await.unwrap();

        assert!(kept.active_member_of(s.ana.id()).is_some());
        assert_eq!(after_the_late_one, before);
        assert_eq!(removals(&s.pool).await.len(), 1);
        assert_eq!(inbox(&s.pool).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn the_event_delivered_twice_at_the_same_time_publishes_one_member_removed(pool: PgPool) {
        let s = setup(pool).await;
        let event = terminated(&s, Utc::now().date_naive() + Duration::days(1));
        let subscriber = subscriber(&s);

        let (a, b) = tokio::join!(subscriber.handle(&event), subscriber.handle(&event));

        assert!(a.is_ok() || b.is_ok());
        assert_eq!(removals(&s.pool).await.len(), 1);
        assert_eq!(inbox(&s.pool).await, 1);
    }

    #[tokio::test]
    async fn a_payload_it_cannot_decode_fails_without_showing_its_values() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let subscriber =
            EmployeeTerminatedSubscriber::new(RemoveEmployeeAccessUseCase::new(repository.clone()));
        let mut event = EventEnvelope::new(
            &Caller::system(None),
            &EmployeeTerminated {
                company_id: Uuid::now_v7(),
                employee_id: Uuid::now_v7(),
                user_id: None,
                terminated_on: "2026-09-30".parse().unwrap(),
            },
        );
        event.payload = serde_json::json!({ "terminated_on": "secret-value" });

        let error = subscriber.handle(&event).await.unwrap_err().to_string();

        assert_eq!(error, "could not decode the EmployeeTerminated payload");
        assert!(repository.inbox().is_empty());
    }
}
