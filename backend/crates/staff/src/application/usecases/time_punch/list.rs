use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use uuid::Uuid;

use super::{PunchLabels, PunchQuery, list_punches};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::enterprise::entities::time_punch::TimePunch;

pub struct ListTimePunchesRequest {
    pub employee_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub adjusted: Option<bool>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListTimePunchesResponse {
    pub data: Vec<TimePunch>,
    pub meta: PageMeta,
    pub labels: PunchLabels,
    pub server_time: DateTime<Utc>,
}

pub struct ListTimePunchesUseCase {
    time_punch_repository: Arc<dyn TimePunchRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ListTimePunchesUseCase {
    pub fn new(
        time_punch_repository: Arc<dyn TimePunchRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            time_punch_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTimePunchesRequest,
    ) -> Result<ListTimePunchesResponse, UseCaseError> {
        actor.require("time_punch:read")?;

        let found = list_punches(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            PunchQuery {
                employee_id: request.employee_id,
                from: request.from,
                to: request.to,
                adjusted: request.adjusted,
                page: request.page,
                per_page: request.per_page,
            },
            Utc::now(),
        )
        .await?;
        Ok(ListTimePunchesResponse {
            data: found.data,
            meta: found.meta,
            labels: found.labels,
            server_time: found.server_time,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, days_ago, integration, invalid_field, member, owner,
    };
    use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};

    fn usecase(world: &World) -> ListTimePunchesUseCase {
        ListTimePunchesUseCase::new(world.store.clone(), Arc::new(world.memberships()))
    }

    fn request() -> ListTimePunchesRequest {
        ListTimePunchesRequest {
            employee_id: None,
            from: None,
            to: None,
            adjusted: None,
            page: None,
            per_page: None,
        }
    }

    fn ids(response: &ListTimePunchesResponse) -> Vec<Uuid> {
        response.data.iter().map(TimePunch::id).collect()
    }

    #[tokio::test]
    async fn lists_every_employees_punches_in_time_order_with_the_servers_time() {
        let world = World::new();
        let day = days_ago(3);
        let late = world.punch(&world.jose, at(day, "17:32"));
        let early = world.punch(&world.antonio, at(day, "07:00"));
        let before = Utc::now();

        let response = usecase(&world)
            .handle(&member(world.company_id, &["time_punch:read"]), request())
            .await
            .unwrap();

        assert_eq!(ids(&response), [early.id(), late.id()]);
        assert_eq!(response.meta.total, 2);
        assert!(response.server_time >= before);
    }

    #[tokio::test]
    async fn filters_by_employee_period_and_adjusted() {
        let world = World::new();
        let day = days_ago(3);
        let jose = world.punch(&world.jose, at(day, "07:58"));
        world.punch(&world.jose, at(days_ago(5), "07:58"));
        world.punch(&world.antonio, at(day, "07:00"));
        let added = AddPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &world.manager(&["time_punch:update"]),
            AddPunchRequest {
                retry: None,
                employee_id: world.jose.id(),
                punched_at: Some(at(day, "17:30")),
                reason: Some("Esqueceu de bater a saída".to_string()),
            },
        )
        .await
        .unwrap()
        .data;
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        let in_day = usecase
            .handle(
                &actor,
                ListTimePunchesRequest {
                    employee_id: Some(world.jose.id()),
                    from: Some(day),
                    to: Some(day),
                    ..request()
                },
            )
            .await
            .unwrap();
        let adjusted = usecase
            .handle(
                &actor,
                ListTimePunchesRequest {
                    adjusted: Some(true),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(ids(&in_day), [jose.id(), added.id()]);
        assert_eq!(ids(&adjusted), [added.id()]);
        assert_eq!(
            adjusted
                .labels
                .user_name(adjusted.labels.adjustments_of(added.id())[0].adjusted_by()),
            Some("Ana Gestora")
        );
    }

    #[tokio::test]
    async fn a_period_ending_before_it_starts_is_invalid() {
        let world = World::new();

        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        ListTimePunchesRequest {
                            from: Some(days_ago(1)),
                            to: Some(days_ago(2)),
                            ..request()
                        }
                    )
                    .await
            ),
            "to"
        );
    }

    #[tokio::test]
    async fn another_company_lists_nothing_and_an_employee_is_forbidden() {
        let world = World::new();
        world.punch(&world.jose, at(days_ago(3), "07:58"));

        let elsewhere = usecase(&world)
            .handle(&owner(Uuid::now_v7()), request())
            .await
            .unwrap();

        assert_eq!(elsewhere.meta.total, 0);
        assert!(matches!(
            usecase(&world).handle(&world.jose_actor(), request()).await,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
    }

    #[tokio::test]
    async fn pages_keep_the_order_without_repeating_or_losing_a_punch() {
        let world = World::new();
        let day = days_ago(3);
        let stored: Vec<Uuid> = ["07:00", "08:00", "09:00", "10:00", "11:00"]
            .iter()
            .map(|time| world.punch(&world.jose, at(day, time)).id())
            .collect();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);
        let mut seen = Vec::new();

        for page in 1..=3 {
            let response = usecase
                .handle(
                    &actor,
                    ListTimePunchesRequest {
                        page: Some(page),
                        per_page: Some(2),
                        ..request()
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.page, page);
            assert_eq!(response.meta.per_page, 2);
            assert_eq!(response.meta.total, 5);
            seen.extend(ids(&response));
        }

        assert_eq!(seen, stored);
    }

    #[tokio::test]
    async fn the_page_and_the_per_page_have_bounds() {
        let world = World::new();
        let usecase = usecase(&world);
        let actor = owner(world.company_id);

        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(
                            &actor,
                            ListTimePunchesRequest {
                                page,
                                per_page,
                                ..request()
                            },
                        )
                        .await
                ),
                field
            );
        }
        for per_page in [1, 100] {
            assert!(
                usecase
                    .handle(
                        &actor,
                        ListTimePunchesRequest {
                            per_page: Some(per_page),
                            ..request()
                        },
                    )
                    .await
                    .is_ok()
            );
        }
    }

    #[tokio::test]
    async fn the_period_is_brasilias_days_from_midnight_to_midnight() {
        let world = World::new();
        let day = days_ago(3);
        let before_midnight =
            world.punch(&world.jose, at(day - chrono::Duration::days(1), "23:59"));
        let midnight = world.punch(&world.jose, at(day, "00:00"));
        let last_minute = world.punch(&world.jose, at(day, "23:59"));
        let next_midnight = world.punch(&world.jose, at(day + chrono::Duration::days(1), "00:00"));

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                ListTimePunchesRequest {
                    from: Some(day),
                    to: Some(day),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(ids(&response), [midnight.id(), last_minute.id()]);
        assert!(!ids(&response).contains(&before_midnight.id()));
        assert!(!ids(&response).contains(&next_midnight.id()));
    }

    #[tokio::test]
    async fn disregarded_punches_stay_in_the_list_and_a_key_with_the_permission_reads() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(3), "07:58"));
        world
            .store
            .update_punch(punch.id(), |punch| punch.disregard().unwrap());

        let response = usecase(&world)
            .handle(
                &integration(world.company_id, &["time_punch:read"]),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(ids(&response), [punch.id()]);
        assert!(response.data[0].disregarded());
    }

    #[tokio::test]
    async fn the_update_permission_alone_does_not_read() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(&member(world.company_id, &["time_punch:update"]), request())
                .await,
            Err(UseCaseError::Forbidden("time_punch:read"))
        ));
    }
}
