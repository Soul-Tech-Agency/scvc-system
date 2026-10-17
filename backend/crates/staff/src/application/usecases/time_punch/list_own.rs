use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::{PunchLabels, PunchQuery, list_punches};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::own_employee;
use crate::enterprise::entities::time_punch::{TimePunch, not_an_employee};
use crate::enterprise::value_objects::calendar::date_of;

pub struct ListOwnTimePunchesRequest {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListOwnTimePunchesResponse {
    pub data: Vec<TimePunch>,
    pub meta: PageMeta,
    pub labels: PunchLabels,
    pub server_time: DateTime<Utc>,
}

pub struct ListOwnTimePunchesUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl ListOwnTimePunchesUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            membership_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOwnTimePunchesRequest,
    ) -> Result<ListOwnTimePunchesResponse, UseCaseError> {
        let now = Utc::now();
        let employee = own_employee(actor, self.employee_repository.as_ref(), date_of(now))
            .await?
            .ok_or_else(not_an_employee)?;

        let found = list_punches(
            self.time_punch_repository.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            PunchQuery {
                employee_id: Some(employee.id()),
                from: request.from,
                to: request.to,
                adjusted: None,
                page: request.page,
                per_page: request.per_page,
            },
            now,
        )
        .await?;
        Ok(ListOwnTimePunchesResponse {
            data: found.data,
            meta: found.meta,
            labels: found.labels,
            server_time: found.server_time,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, days_ago, integration, invalid_field, member, rule_code,
    };
    use crate::application::usecases::time_punch::disregard::{
        DisregardPunchRequest, DisregardPunchUseCase,
    };

    fn usecase(world: &World) -> ListOwnTimePunchesUseCase {
        ListOwnTimePunchesUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
    }

    fn request() -> ListOwnTimePunchesRequest {
        ListOwnTimePunchesRequest {
            from: None,
            to: None,
            page: None,
            per_page: None,
        }
    }

    #[tokio::test]
    async fn the_employee_sees_only_his_own_punches() {
        let world = World::new();
        let own = world.punch(&world.jose, at(days_ago(1), "07:58"));
        world.punch(&world.antonio, at(days_ago(1), "07:00"));

        let response = usecase(&world)
            .handle(&world.jose_actor(), request())
            .await
            .unwrap();

        assert_eq!(
            response
                .data
                .iter()
                .map(TimePunch::id)
                .collect::<Vec<Uuid>>(),
            [own.id()]
        );
    }

    #[tokio::test]
    async fn someone_who_is_not_a_current_employee_is_refused() {
        let world = World::new();

        for actor in [
            member(world.company_id, &["time_punch:read"]),
            integration(world.company_id, &["time_punch:read"]),
        ] {
            assert_eq!(
                rule_code(usecase(&world).handle(&actor, request()).await),
                "not_an_employee"
            );
        }
    }

    #[tokio::test]
    async fn a_period_pages_and_the_servers_time_cover_only_his_own_punches() {
        let world = World::new();
        for time in ["07:00", "11:00", "13:00", "17:00"] {
            world.punch(&world.jose, at(days_ago(3), time));
        }
        world.punch(&world.jose, at(days_ago(8), "07:00"));
        world.punch(&world.antonio, at(days_ago(3), "07:30"));
        let before = Utc::now();

        let first = usecase(&world)
            .handle(
                &world.jose_actor(),
                ListOwnTimePunchesRequest {
                    from: Some(days_ago(3)),
                    to: Some(days_ago(3)),
                    page: Some(1),
                    per_page: Some(3),
                },
            )
            .await
            .unwrap();
        let second = usecase(&world)
            .handle(
                &world.jose_actor(),
                ListOwnTimePunchesRequest {
                    from: Some(days_ago(3)),
                    to: Some(days_ago(3)),
                    page: Some(2),
                    per_page: Some(3),
                },
            )
            .await
            .unwrap();

        assert_eq!(first.data.len(), 3);
        assert_eq!(second.data.len(), 1);
        assert_eq!(first.meta.total, 4);
        assert_eq!(second.data[0].punched_at(), at(days_ago(3), "17:00"));
        assert!(first.server_time >= before);
    }

    #[tokio::test]
    async fn the_page_and_the_period_are_checked() {
        let world = World::new();
        let actor = world.jose_actor();

        for (page, per_page, field) in [
            (Some(0), None, "page"),
            (None, Some(0), "per_page"),
            (None, Some(101), "per_page"),
        ] {
            assert_eq!(
                invalid_field(
                    usecase(&world)
                        .handle(
                            &actor,
                            ListOwnTimePunchesRequest {
                                page,
                                per_page,
                                ..request()
                            }
                        )
                        .await
                ),
                field
            );
        }
        assert_eq!(
            invalid_field(
                usecase(&world)
                    .handle(
                        &actor,
                        ListOwnTimePunchesRequest {
                            from: Some(days_ago(1)),
                            to: Some(days_ago(2)),
                            ..request()
                        }
                    )
                    .await
            ),
            "to"
        );
        assert!(
            usecase(&world)
                .handle(
                    &actor,
                    ListOwnTimePunchesRequest {
                        per_page: Some(100),
                        ..request()
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn he_sees_the_mark_the_reason_and_who_adjusted_and_the_disregarded_stay_listed() {
        let world = World::new();
        let punch = world.punch(&world.jose, at(days_ago(2), "07:58"));
        DisregardPunchUseCase::new(
            world.store.clone(),
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.memberships()),
        )
        .handle(
            &world.manager(&["time_punch:update"]),
            DisregardPunchRequest {
                id: punch.id(),
                reason: Some("Marcação em duplicidade".to_string()),
            },
        )
        .await
        .unwrap();

        let response = usecase(&world)
            .handle(&world.jose_actor(), request())
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert!(response.data[0].disregarded());
        let adjustment = &response.labels.adjustments_of(punch.id())[0];
        assert_eq!(adjustment.reason(), "Marcação em duplicidade");
        assert_eq!(
            response.labels.user_name(adjustment.adjusted_by()),
            Some("Ana Gestora")
        );
    }
}
