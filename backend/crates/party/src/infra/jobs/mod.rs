use std::sync::Arc;

use shared_kernel::{Caller, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::usecases::company::start_scheduled_purges::{
    StartScheduledCompanyPurgesRequest, StartScheduledCompanyPurgesUseCase,
};
use crate::application::usecases::user::purge_unconfirmed::{
    PurgeUnconfirmedUsersRequest, PurgeUnconfirmedUsersUseCase,
};
use crate::infra::database::company_repository::PgCompanyRepository;
use crate::infra::database::user_repository::PgUserRepository;

pub async fn purge_unconfirmed_users(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = PurgeUnconfirmedUsersUseCase::new(Arc::new(PgUserRepository::new(pool)));
    let response = usecase
        .handle(&Caller::system(request_id), PurgeUnconfirmedUsersRequest)
        .await?;
    Ok(response.data.len())
}

pub async fn start_scheduled_company_purges(
    pool: PgPool,
    request_id: Option<Uuid>,
) -> Result<usize, UseCaseError> {
    let usecase = StartScheduledCompanyPurgesUseCase::new(Arc::new(PgCompanyRepository::new(pool)));
    let response = usecase
        .handle(
            &Caller::system(request_id),
            StartScheduledCompanyPurgesRequest,
        )
        .await?;
    Ok(response.data.len())
}

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use shared_kernel::events::ActionPerformed;
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::user_repository::UserRepository;
    use crate::application::usecases::fixtures::{anonymous, unconfirmed_user};
    use crate::enterprise::entities::user::{User, UserRecord};
    use crate::infra::database::testing::migrate;

    fn created_hours_ago(user: &User, hours: i64, confirmed: bool) -> User {
        let created_at = Utc::now() - TimeDelta::hours(hours);
        User::restore(UserRecord {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().cloned(),
            email_proven_at: user.email_proven_at(),
            phone: user.phone().clone(),
            phone_proven_at: user.phone_proven_at(),
            document: user.document().clone(),
            confirmation_channel: user.confirmation_channel(),
            confirmed_at: confirmed.then_some(created_at),
            created_at,
            deleted_at: None,
            replacements: Vec::new(),
        })
        .unwrap()
    }

    async fn register(pool: &PgPool, user: &User) {
        PgUserRepository::new(pool.clone())
            .register(
                user,
                &ActionPerformed::new(&anonymous(), "party.user.register", "user", user.id()),
                &[],
            )
            .await
            .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purges_only_the_users_not_confirmed_within_24_hours(pool: PgPool) {
        migrate(&pool).await;
        let old = created_hours_ago(
            &unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725"),
            25,
            false,
        );
        let recent = created_hours_ago(
            &unconfirmed_user("Bia", "bia@example.com", "+5514988888888", "11144477735"),
            23,
            false,
        );
        let confirmed = created_hours_ago(
            &unconfirmed_user("Cia", "cia@example.com", "+5514977777777", "12345678909"),
            72,
            true,
        );
        for user in [&old, &recent, &confirmed] {
            register(&pool, user).await;
        }

        let purged = purge_unconfirmed_users(pool.clone(), None).await.unwrap();
        let again = purge_unconfirmed_users(pool.clone(), None).await.unwrap();

        assert_eq!(purged, 1);
        assert_eq!(again, 0);
        let left: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM party.users ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let mut expected = vec![recent.id(), confirmed.id()];
        expected.sort();
        assert_eq!(left, expected);
        let events: Vec<serde_json::Value> =
            sqlx::query_scalar("SELECT payload FROM outbox.events WHERE event_type = 'UserPurged'")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["payload"]["user_id"], serde_json::json!(old.id()));
        assert_eq!(events[0]["actor"], serde_json::json!({ "kind": "system" }));
    }

    #[sqlx::test(migrations = false)]
    async fn frees_the_email_the_phone_and_the_document_of_a_purged_user(pool: PgPool) {
        migrate(&pool).await;
        let old = created_hours_ago(
            &unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725"),
            30,
            false,
        );
        register(&pool, &old).await;

        purge_unconfirmed_users(pool.clone(), None).await.unwrap();

        let again = unconfirmed_user("Ana", "ana@example.com", "+5514999999999", "52998224725");
        register(&pool, &again).await;
    }

    async fn company_scheduled_at(
        pool: &PgPool,
        owner: &User,
        confirmed_at: chrono::DateTime<Utc>,
    ) -> crate::enterprise::entities::company::Company {
        use crate::application::repositories::traits::company_repository::CompanyRepository;

        let repository = PgCompanyRepository::new(pool.clone());
        let company = crate::application::usecases::fixtures::company_owned_by(owner.id());
        let action = ActionPerformed::new(&anonymous(), "party.test", "company", company.id());
        repository.register(&company, &action).await.unwrap();
        let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
        let request_id = loaded
            .request_purge(owner.id(), shared_kernel::value_objects::Channel::Email)
            .unwrap()
            .id();
        loaded
            .confirm_purge(request_id, owner.id(), confirmed_at)
            .unwrap();
        repository.save(&loaded, &action, &[]).await.unwrap();
        loaded
    }

    async fn outbox_payloads(pool: &PgPool, event_type: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar("SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id")
            .bind(event_type)
            .fetch_all(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn ac9_ac10_a_due_purge_removes_the_company_and_the_ready_export_purges_it(pool: PgPool) {
        migrate(&pool).await;
        let owner = crate::application::usecases::fixtures::bruno();
        register(&pool, &owner).await;
        let company = company_scheduled_at(&pool, &owner, Utc::now() - TimeDelta::hours(25)).await;

        let started = start_scheduled_company_purges(pool.clone(), None)
            .await
            .unwrap();
        let again = start_scheduled_company_purges(pool.clone(), None)
            .await
            .unwrap();

        assert_eq!((started, again), (1, 0));
        assert!(
            crate::infra::database::queries::find_membership(&pool, company.id(), owner.id())
                .await
                .unwrap()
                .is_none()
        );
        let removed = outbox_payloads(&pool, "CompanyRemoved").await;
        assert_eq!(
            removed[0]["payload"]["company_id"],
            serde_json::json!(company.id())
        );
        let export = outbox_payloads(&pool, "CompanyExportRequested").await;
        assert_eq!(
            export[0]["payload"]["owner_ids"],
            serde_json::json!([owner.id()])
        );
        assert_eq!(export[0]["actor"], serde_json::json!({ "kind": "system" }));

        let ready = shared_kernel::events::EventEnvelope::new(
            &Caller::system(None),
            &shared_kernel::events::CompanyExportReady {
                export_id: Uuid::now_v7(),
                company_id: company.id(),
                company_name: company.name().to_string(),
                requested_by: owner.id(),
                owner_ids: vec![owner.id()],
                expires_at: Utc::now() + TimeDelta::days(30),
                owners_can_download: true,
            },
        );
        let subscribers = crate::infra::events::subscribers(
            pool.clone(),
            std::sync::Arc::new(
                crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory(true),
            ),
            crate::application::usecases::fixtures::no_files(),
        );
        let subscriber = subscribers
            .iter()
            .find(|subscriber| subscriber.name() == "party.CompanyExportReady")
            .unwrap();
        subscriber.handle(&ready).await.unwrap();
        subscriber.handle(&ready).await.unwrap();

        let companies_left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM party.companies WHERE id = $1")
                .bind(company.id())
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(companies_left, 0);
        assert_eq!(outbox_payloads(&pool, "CompanyPurged").await.len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_not_yet_due_waits(pool: PgPool) {
        migrate(&pool).await;
        let owner = crate::application::usecases::fixtures::bruno();
        register(&pool, &owner).await;
        let company = company_scheduled_at(&pool, &owner, Utc::now()).await;

        let started = start_scheduled_company_purges(pool.clone(), None)
            .await
            .unwrap();

        assert_eq!(started, 0);
        assert!(
            crate::infra::database::queries::find_membership(&pool, company.id(), owner.id())
                .await
                .unwrap()
                .is_some()
        );
    }

    mod purge_flow {
        use serde_json::Value;
        use shared_kernel::events::{
            CompanyExportReady, CompanyPurgeConfirmed, EventEnvelope, EventSubscriber,
        };
        use shared_kernel::value_objects::{Channel, CompanyKind, Document};
        use shared_kernel::{DomainError, RepositoryError};

        use super::*;
        use crate::application::repositories::traits::company_repository::CompanyRepository;
        use crate::application::usecases::company::cancel_purge::{
            CancelCompanyPurgeRequest, CancelCompanyPurgeUseCase,
        };
        use crate::application::usecases::company::request_purge::{
            RequestCompanyPurgeRequest, RequestCompanyPurgeUseCase,
        };
        use crate::application::usecases::fixtures::{ana, bruno, owner_of};
        use crate::enterprise::entities::company::Company;
        use crate::enterprise::entities::user::User;
        use crate::enterprise::value_objects::member::role::Role;

        fn cpf(seed: u32) -> String {
            let mut digits: Vec<u32> = format!("{:09}", 100_000_000 + seed)
                .chars()
                .filter_map(|character| character.to_digit(10))
                .collect();
            for weight in [10, 11] {
                let sum: u32 = digits
                    .iter()
                    .enumerate()
                    .map(|(index, digit)| digit * (weight - index as u32))
                    .sum();
                digits.push((sum * 10) % 11 % 10);
            }
            digits.iter().map(u32::to_string).collect()
        }

        /// Created two days ago: a person creates only five a day.
        async fn farm(pool: &PgPool, owner: &User, seed: u32) -> Company {
            let company = Company::new(
                "Fazenda",
                Document::new(&cpf(seed)).unwrap(),
                CompanyKind::Farm,
                owner.id(),
            )
            .unwrap();
            PgCompanyRepository::new(pool.clone())
                .register(
                    &company,
                    &ActionPerformed::new(&anonymous(), "party.test", "company", company.id()),
                )
                .await
                .unwrap();
            sqlx::query(
                "UPDATE party.companies SET created_at = created_at - INTERVAL '2 days' WHERE id = $1",
            )
            .bind(company.id())
            .execute(pool)
            .await
            .unwrap();
            company
        }

        async fn add_owner(pool: &PgPool, company: &Company, user: &User) {
            let repository = PgCompanyRepository::new(pool.clone());
            let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
            loaded
                .add_member(user.id(), Role::Owner, std::collections::BTreeSet::new())
                .unwrap();
            repository
                .save(
                    &loaded,
                    &ActionPerformed::new(&anonymous(), "party.test", "company", company.id()),
                    &[],
                )
                .await
                .unwrap();
        }

        async fn schedule(
            pool: &PgPool,
            company: &Company,
            owner: &User,
            confirmed_at: chrono::DateTime<Utc>,
        ) -> Uuid {
            let repository = PgCompanyRepository::new(pool.clone());
            let mut loaded = repository.find_by_id(company.id()).await.unwrap().unwrap();
            let request_id = loaded
                .request_purge(owner.id(), Channel::Email)
                .unwrap()
                .id();
            loaded
                .confirm_purge(request_id, owner.id(), confirmed_at)
                .unwrap();
            repository
                .save(
                    &loaded,
                    &ActionPerformed::new(&anonymous(), "party.test", "company", company.id()),
                    &[],
                )
                .await
                .unwrap();
            request_id
        }

        fn confirmation(purge_request_id: Uuid, user_id: Uuid) -> EventEnvelope {
            EventEnvelope::new(
                &Caller::system(None),
                &CompanyPurgeConfirmed {
                    purge_request_id,
                    user_id,
                },
            )
        }

        fn export_ready(company: &Company, owner: &User) -> EventEnvelope {
            EventEnvelope::new(
                &Caller::system(None),
                &CompanyExportReady {
                    export_id: Uuid::now_v7(),
                    company_id: company.id(),
                    company_name: company.name().to_string(),
                    requested_by: owner.id(),
                    owner_ids: vec![owner.id()],
                    expires_at: Utc::now() + TimeDelta::days(30),
                    owners_can_download: true,
                },
            )
        }

        fn subscriber(pool: &PgPool, name: &str) -> Arc<dyn EventSubscriber> {
            crate::infra::events::subscribers(
                pool.clone(),
                std::sync::Arc::new(
                    crate::application::ports::fakes::employee_directory::FakeEmployeeDirectory(
                        true,
                    ),
                ),
                crate::application::usecases::fixtures::no_files(),
            )
            .into_iter()
            .find(|subscriber| subscriber.name() == name)
            .unwrap()
        }

        async fn deliver(subscriber: &Arc<dyn EventSubscriber>, event: &EventEnvelope) {
            if subscriber.handle(event).await.is_err() {
                subscriber.handle(event).await.unwrap();
            }
        }

        async fn events_of(pool: &PgPool, event_type: &str, company: &Company) -> Vec<Value> {
            outbox_payloads(pool, event_type)
                .await
                .into_iter()
                .filter(|event| event["payload"]["company_id"] == serde_json::json!(company.id()))
                .collect()
        }

        async fn active_requests(pool: &PgPool, company: &Company) -> Vec<(Uuid, String)> {
            sqlx::query_as(
                "SELECT id, status FROM party.company_purge_requests
                 WHERE company_id = $1 AND status IN ('awaiting_code', 'scheduled', 'exporting')",
            )
            .bind(company.id())
            .fetch_all(pool)
            .await
            .unwrap()
        }

        async fn status_of(pool: &PgPool, company: &Company) -> Vec<(String, Option<Uuid>)> {
            sqlx::query_as(
                "SELECT status, canceled_by FROM party.company_purge_requests
                 WHERE company_id = $1 ORDER BY created_at, id",
            )
            .bind(company.id())
            .fetch_all(pool)
            .await
            .unwrap()
        }

        #[sqlx::test(migrations = false)]
        async fn a_cancel_racing_the_job_leaves_exactly_one_outcome(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;
            let cancel =
                CancelCompanyPurgeUseCase::new(Arc::new(PgCompanyRepository::new(pool.clone())));

            for round in 0..12 {
                let company = farm(&pool, &owner, round).await;
                schedule(&pool, &company, &owner, Utc::now() - TimeDelta::hours(25)).await;
                let actor = owner_of(&company, owner.id());

                let (canceled, started) = tokio::join!(
                    cancel.handle(&actor, CancelCompanyPurgeRequest),
                    start_scheduled_company_purges(pool.clone(), None)
                );

                let started = started.unwrap();
                let stored = PgCompanyRepository::new(pool.clone())
                    .find_any(company.id())
                    .await
                    .unwrap()
                    .unwrap();
                let exports = events_of(&pool, "CompanyExportRequested", &company).await;
                let notices = events_of(&pool, "CompanyPurgeCanceled", &company).await;
                match canceled {
                    Ok(_) => {
                        assert_eq!(started, 0, "round {round}");
                        assert_eq!(
                            status_of(&pool, &company).await,
                            [("canceled".to_string(), Some(owner.id()))],
                            "round {round}"
                        );
                        assert!(stored.deleted_at().is_none(), "round {round}");
                        assert_eq!((exports.len(), notices.len()), (0, 1), "round {round}");
                    }
                    Err(error) => {
                        assert!(
                            matches!(
                                error,
                                shared_kernel::UseCaseError::Repository(RepositoryError::Conflict(
                                    _
                                )) | shared_kernel::UseCaseError::NotFound("company")
                                    | shared_kernel::UseCaseError::Domain(DomainError::Rule {
                                        code: "purge_not_cancelable",
                                        ..
                                    })
                            ),
                            "round {round}: {error:?}"
                        );
                        assert_eq!(started, 1, "round {round}");
                        assert_eq!(
                            status_of(&pool, &company).await,
                            [("exporting".to_string(), None)],
                            "round {round}"
                        );
                        assert!(stored.deleted_at().is_some(), "round {round}");
                        assert_eq!((exports.len(), notices.len()), (1, 0), "round {round}");
                    }
                }
            }
        }

        #[sqlx::test(migrations = false)]
        async fn two_runs_of_the_job_at_once_start_a_purge_once(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;

            for round in 0..8 {
                let company = farm(&pool, &owner, round).await;
                schedule(&pool, &company, &owner, Utc::now() - TimeDelta::hours(25)).await;

                let (first, second) = tokio::join!(
                    start_scheduled_company_purges(pool.clone(), None),
                    start_scheduled_company_purges(pool.clone(), None)
                );

                assert_eq!(first.unwrap() + second.unwrap(), 1, "round {round}");
                assert_eq!(
                    events_of(&pool, "CompanyExportRequested", &company)
                        .await
                        .len(),
                    1,
                    "round {round}"
                );
                assert_eq!(
                    events_of(&pool, "CompanyRemoved", &company).await.len(),
                    1,
                    "round {round}"
                );
                assert_eq!(
                    status_of(&pool, &company).await,
                    [("exporting".to_string(), None)],
                    "round {round}"
                );
            }
        }

        #[sqlx::test(migrations = false)]
        async fn a_confirmation_racing_a_new_request_never_leaves_two_live_requests(pool: PgPool) {
            migrate(&pool).await;
            let (first, second) = (bruno(), ana());
            register(&pool, &first).await;
            register(&pool, &second).await;
            let confirmed = subscriber(&pool, "party.CompanyPurgeConfirmed");
            let companies = Arc::new(PgCompanyRepository::new(pool.clone()));
            let users = Arc::new(PgUserRepository::new(pool.clone()));
            let request = RequestCompanyPurgeUseCase::new(users, companies);

            for round in 0..12 {
                sqlx::query(
                    "UPDATE party.company_purge_requests SET created_at = created_at - interval '1 day'",
                )
                .execute(&pool)
                .await
                .unwrap();
                let company = farm(&pool, &first, round).await;
                add_owner(&pool, &company, &second).await;
                let asked = request
                    .handle(
                        &owner_of(&company, first.id()),
                        RequestCompanyPurgeRequest {
                            channel: Channel::Email,
                        },
                    )
                    .await
                    .unwrap()
                    .data;
                let event = confirmation(asked.id(), first.id());
                let other_owner = owner_of(&company, second.id());

                let (confirm, replace) = tokio::join!(
                    confirmed.handle(&event),
                    request.handle(
                        &other_owner,
                        RequestCompanyPurgeRequest {
                            channel: Channel::WhatsApp,
                        },
                    )
                );
                if confirm.is_err() {
                    confirmed.handle(&event).await.unwrap();
                }

                let live = active_requests(&pool, &company).await;
                let scheduled = events_of(&pool, "CompanyPurgeScheduled", &company).await;
                assert_eq!(live.len(), 1, "round {round}");
                let (live_id, live_status) = &live[0];
                if live_status == "scheduled" {
                    assert_eq!(*live_id, asked.id(), "round {round}");
                    assert!(replace.is_err(), "round {round}");
                    assert_eq!(scheduled.len(), 1, "round {round}");
                } else {
                    assert_eq!(live_status, "awaiting_code", "round {round}");
                    assert_ne!(*live_id, asked.id(), "round {round}");
                    assert!(replace.is_ok(), "round {round}");
                    assert!(scheduled.is_empty(), "round {round}");
                }
                if let Err(error) = replace {
                    assert!(
                        matches!(
                            error,
                            shared_kernel::UseCaseError::Domain(DomainError::Rule {
                                code: "purge_already_scheduled",
                                ..
                            }) | shared_kernel::UseCaseError::Repository(
                                RepositoryError::Conflict(_)
                            )
                        ),
                        "round {round}: {error:?}"
                    );
                }
            }
        }

        #[sqlx::test(migrations = false)]
        async fn two_owners_confirming_schedule_only_the_request_still_current(pool: PgPool) {
            migrate(&pool).await;
            let (first, second) = (bruno(), ana());
            register(&pool, &first).await;
            register(&pool, &second).await;
            let company = farm(&pool, &first, 1).await;
            add_owner(&pool, &company, &second).await;
            let companies = Arc::new(PgCompanyRepository::new(pool.clone()));
            let request = RequestCompanyPurgeUseCase::new(
                Arc::new(PgUserRepository::new(pool.clone())),
                companies,
            );
            let ask = |user: &User, channel| {
                let actor = owner_of(&company, user.id());
                let request = &request;
                async move {
                    request
                        .handle(&actor, RequestCompanyPurgeRequest { channel })
                        .await
                        .unwrap()
                        .data
                }
            };
            let replaced = ask(&first, Channel::Email).await;
            let current = ask(&second, Channel::WhatsApp).await;
            let confirmed = subscriber(&pool, "party.CompanyPurgeConfirmed");
            let late = confirmation(replaced.id(), first.id());
            let right = confirmation(current.id(), second.id());

            let (stale, fresh) = tokio::join!(confirmed.handle(&late), confirmed.handle(&right));

            stale.unwrap();
            fresh.unwrap();
            let live = active_requests(&pool, &company).await;
            assert_eq!(live, [(current.id(), "scheduled".to_string())]);
            let scheduled = events_of(&pool, "CompanyPurgeScheduled", &company).await;
            assert_eq!(scheduled.len(), 1);
            assert_eq!(
                scheduled[0]["payload"]["requested_by"],
                serde_json::json!(second.id())
            );
            assert_eq!(status_of(&pool, &company).await.len(), 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_confirmation_repeated_on_the_database_schedules_once(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;
            let company = farm(&pool, &owner, 1).await;
            let request = RequestCompanyPurgeUseCase::new(
                Arc::new(PgUserRepository::new(pool.clone())),
                Arc::new(PgCompanyRepository::new(pool.clone())),
            )
            .handle(
                &owner_of(&company, owner.id()),
                RequestCompanyPurgeRequest {
                    channel: Channel::Email,
                },
            )
            .await
            .unwrap()
            .data;
            let confirmed = subscriber(&pool, "party.CompanyPurgeConfirmed");
            let event = confirmation(request.id(), owner.id());
            let mut later = confirmation(request.id(), owner.id());
            later.occurred_at += TimeDelta::hours(2);

            confirmed.handle(&event).await.unwrap();
            let scheduled_at = PgCompanyRepository::new(pool.clone())
                .find_by_id(company.id())
                .await
                .unwrap()
                .unwrap()
                .purge_request()
                .unwrap()
                .purge_at();
            confirmed.handle(&event).await.unwrap();
            confirmed.handle(&later).await.unwrap();

            let stored = PgCompanyRepository::new(pool.clone())
                .find_by_id(company.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(stored.purge_request().unwrap().purge_at(), scheduled_at);
            assert_eq!(
                events_of(&pool, "CompanyPurgeScheduled", &company)
                    .await
                    .len(),
                1
            );
            let inbox: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM party.inbox WHERE subscriber = 'party.CompanyPurgeConfirmed'",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(inbox, 2);
        }

        #[sqlx::test(migrations = false)]
        async fn two_deliveries_of_the_export_ready_event_purge_the_company_once(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;
            let ready = subscriber(&pool, "party.CompanyExportReady");

            for round in 0..8 {
                let company = farm(&pool, &owner, round).await;
                schedule(&pool, &company, &owner, Utc::now() - TimeDelta::hours(25)).await;
                start_scheduled_company_purges(pool.clone(), None)
                    .await
                    .unwrap();
                let (first, second) = (
                    export_ready(&company, &owner),
                    export_ready(&company, &owner),
                );

                let (one, two) = tokio::join!(ready.handle(&first), ready.handle(&second));
                if one.is_err() {
                    deliver(&ready, &first).await;
                }
                if two.is_err() {
                    deliver(&ready, &second).await;
                }

                assert!(
                    PgCompanyRepository::new(pool.clone())
                        .find_any(company.id())
                        .await
                        .unwrap()
                        .is_none(),
                    "round {round}"
                );
                assert_eq!(
                    events_of(&pool, "CompanyPurged", &company).await.len(),
                    1,
                    "round {round}"
                );
                assert!(status_of(&pool, &company).await.is_empty(), "round {round}");
            }
        }

        #[sqlx::test(migrations = false)]
        async fn an_export_ready_event_of_one_company_purges_nothing_of_the_others(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;
            let exporting = farm(&pool, &owner, 1).await;
            let waiting = farm(&pool, &owner, 2).await;
            let removed_only = farm(&pool, &owner, 3).await;
            for company in [&exporting, &waiting] {
                schedule(&pool, company, &owner, Utc::now() - TimeDelta::hours(25)).await;
            }
            let repository = PgCompanyRepository::new(pool.clone());
            let mut removed = repository
                .find_by_id(removed_only.id())
                .await
                .unwrap()
                .unwrap();
            removed.remove();
            repository
                .save(
                    &removed,
                    &ActionPerformed::new(&anonymous(), "party.test", "company", removed.id()),
                    &[],
                )
                .await
                .unwrap();
            let mut still_waiting = repository.find_by_id(waiting.id()).await.unwrap().unwrap();
            still_waiting.cancel_purge(owner.id()).unwrap().unwrap();
            repository
                .save(
                    &still_waiting,
                    &ActionPerformed::new(&anonymous(), "party.test", "company", waiting.id()),
                    &[],
                )
                .await
                .unwrap();
            start_scheduled_company_purges(pool.clone(), None)
                .await
                .unwrap();
            let ready = subscriber(&pool, "party.CompanyExportReady");

            deliver(&ready, &export_ready(&exporting, &owner)).await;
            deliver(&ready, &export_ready(&waiting, &owner)).await;
            deliver(&ready, &export_ready(&removed_only, &owner)).await;

            assert!(repository.find_any(exporting.id()).await.unwrap().is_none());
            assert!(repository.find_any(waiting.id()).await.unwrap().is_some());
            assert!(
                repository
                    .find_any(removed_only.id())
                    .await
                    .unwrap()
                    .is_some()
            );
            assert_eq!(outbox_payloads(&pool, "CompanyPurged").await.len(), 1);
        }

        #[sqlx::test(migrations = false)]
        async fn a_corrupt_company_row_does_not_stop_the_other_purges(pool: PgPool) {
            migrate(&pool).await;
            let owner = bruno();
            register(&pool, &owner).await;
            let corrupt = farm(&pool, &owner, 1).await;
            let healthy = farm(&pool, &owner, 2).await;
            schedule(&pool, &corrupt, &owner, Utc::now() - TimeDelta::hours(26)).await;
            schedule(&pool, &healthy, &owner, Utc::now() - TimeDelta::hours(25)).await;
            sqlx::query("UPDATE party.companies SET name = ' ' WHERE id = $1")
                .bind(corrupt.id())
                .execute(&pool)
                .await
                .unwrap();

            let started = start_scheduled_company_purges(pool.clone(), None)
                .await
                .unwrap();

            assert_eq!(started, 1);
            assert_eq!(
                status_of(&pool, &healthy).await,
                [("exporting".to_string(), None)]
            );
            assert_eq!(
                status_of(&pool, &corrupt).await,
                [("scheduled".to_string(), None)]
            );
            assert!(
                events_of(&pool, "CompanyExportRequested", &corrupt)
                    .await
                    .is_empty()
            );
        }
    }
}
