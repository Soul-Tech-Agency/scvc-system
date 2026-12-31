use std::collections::HashMap;
use std::sync::Arc;

use chrono::Duration;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::day::{DayToCheck, GetTimeSheetDayRequest, GetTimeSheetDayUseCase};
use super::{SheetSources, told_of_absences};
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_punch_repository::OwnAdjustment;
use crate::application::repositories::traits::work_schedule_repository::OwnExpectedChange;
use crate::application::usecases::unique;
use crate::enterprise::entities::time_sheet_closing::TimeSheetClosing;

const DAYS_SHOWN: i64 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSheetNotices {
    pub incomplete: Vec<DayToCheck>,
    pub own_adjustments: Vec<OwnAdjustment>,
    pub own_closings: Vec<TimeSheetClosing>,
    pub own_expected_changes: Vec<OwnExpectedChange>,
    pub names: HashMap<Uuid, String>,
}

pub struct ListTimeSheetNoticesResponse {
    pub data: TimeSheetNotices,
}

pub struct ListTimeSheetNoticesUseCase {
    day: GetTimeSheetDayUseCase,
    sources: SheetSources,
}

impl ListTimeSheetNoticesUseCase {
    pub fn new(employee_repository: Arc<dyn EmployeeRepository>, sources: SheetSources) -> Self {
        Self {
            day: GetTimeSheetDayUseCase::new(employee_repository, sources.clone()),
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
    ) -> Result<ListTimeSheetNoticesResponse, UseCaseError> {
        actor.require("time_punch:update")?;
        // shortcut: reads the whole day view for its days to check, split it if the bell gets slow.
        let day = self
            .day
            .handle(actor, GetTimeSheetDayRequest { date: None })
            .await?;
        let company_id = actor.company_id();
        let since = day.server_time - Duration::days(DAYS_SHOWN);
        let by_another = |by: Uuid| actor.user_id() != Some(by);

        let mut incomplete = day.data.to_check;
        incomplete.retain(|check| check.incomplete);
        let mut own_adjustments = self
            .sources
            .punches
            .own_adjustments(company_id, since)
            .await?;
        own_adjustments.retain(|own| by_another(own.adjustment.adjusted_by()));
        let mut own_closings = self
            .sources
            .closings
            .own_closings(company_id, since)
            .await?;
        own_closings.retain(|closing| by_another(closing.closed_by()));
        let mut own_expected_changes = self
            .sources
            .schedules
            .own_changes(company_id, since)
            .await?;
        own_expected_changes
            .retain(|change| told_of_absences(actor) && by_another(change.changed_by));

        let users = unique(
            own_adjustments
                .iter()
                .map(|own| own.adjustment.adjusted_by())
                .chain(own_closings.iter().map(TimeSheetClosing::closed_by))
                .chain(own_expected_changes.iter().map(|change| change.changed_by)),
        );
        let names = if users.is_empty() {
            HashMap::new()
        } else {
            self.sources.memberships.user_names(&users).await?
        };
        Ok(ListTimeSheetNoticesResponse {
            data: TimeSheetNotices {
                incomplete,
                own_adjustments,
                own_closings,
                own_expected_changes,
                names,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{
        World, date, days_ago, integration, member, owner, user,
    };
    use crate::enterprise::entities::time_punch_adjustment::{
        TimePunchAdjustment, TimePunchAdjustmentRecord,
    };
    use crate::enterprise::entities::time_sheet_closing::TimeSheetClosingRecord;
    use crate::enterprise::value_objects::adjustment_kind::AdjustmentKind;
    use crate::enterprise::value_objects::month::Month;

    const BOTH: &[&str] = &["time_punch:read", "time_punch:update"];

    async fn notices(world: &World, actor: &Actor) -> Result<TimeSheetNotices, UseCaseError> {
        ListTimeSheetNoticesUseCase::new(world.store.clone(), world.sources())
            .handle(actor)
            .await
            .map(|response| response.data)
    }

    fn adjust(world: &World, by: Uuid, days: i64) -> Uuid {
        let punch = world
            .punches(&world.jose, days_ago(days), &["07:58"])
            .remove(0);
        let id = Uuid::now_v7();
        world.store.add_adjustment(
            TimePunchAdjustment::restore(TimePunchAdjustmentRecord {
                id,
                company_id: world.company_id,
                punch_id: punch.id(),
                kind: AdjustmentKind::Change,
                before: Some(punch.punched_at() - Duration::minutes(10)),
                after: Some(punch.punched_at()),
                reason: "Relógio adiantado".to_string(),
                adjusted_by: by,
                created_at: Utc::now() - Duration::days(days),
            })
            .unwrap(),
        );
        id
    }

    fn close(world: &World, by: Uuid) {
        let month = Month::of(days_ago(40));
        world.store.add_closing(
            TimeSheetClosing::restore(TimeSheetClosingRecord {
                id: Uuid::now_v7(),
                company_id: world.company_id,
                employee_id: world.jose.id(),
                month: month.first_day(),
                signed_on: month.next().first_day(),
                closed_by: by,
                created_at: Utc::now(),
                reopened_at: None,
                reopened_by: None,
                reopen_reason: None,
            })
            .unwrap(),
        );
    }

    fn change_schedule(
        world: &World,
        employee_id: Uuid,
        starts_on: &str,
        by: Uuid,
        days: i64,
    ) -> OwnExpectedChange {
        let change = OwnExpectedChange {
            removed: false,
            starts_on: date(starts_on),
            ends_on: None,
            changed_by: by,
            changed_at: Utc::now() - Duration::days(days),
        };
        world
            .store
            .add_expected_change(world.company_id, employee_id, change);
        change
    }

    #[tokio::test]
    async fn an_entrada_without_saida_warns_once_for_the_day_only_after_24_hours() {
        let world = World::new();
        world.punches(&world.jose, days_ago(3), &["07:58", "11:30", "13:00"]);
        world.punch(&world.maria, Utc::now() - Duration::hours(2));

        let data = notices(&world, &member(world.company_id, BOTH))
            .await
            .unwrap();

        assert_eq!(data.incomplete.len(), 1);
        assert_eq!(data.incomplete[0].employee_id, world.jose.id());
        assert_eq!(data.incomplete[0].date, days_ago(3));
    }

    #[tokio::test]
    async fn a_pair_over_twelve_hours_is_not_an_incomplete_punch() {
        let world = World::new();
        world.punches(&world.jose, days_ago(3), &["06:00", "20:00"]);

        let data = notices(&world, &owner(world.company_id)).await.unwrap();

        assert!(data.incomplete.is_empty());
    }

    #[tokio::test]
    async fn tells_who_adjusted_or_closed_his_own_punches_in_the_last_week() {
        let world = World::new();
        let own = adjust(&world, world.jose_user, 2);
        adjust(&world, world.manager_user, 2);
        adjust(&world, world.jose_user, 9);
        close(&world, world.jose_user);

        let data = notices(&world, &world.manager(BOTH)).await.unwrap();

        assert_eq!(data.own_adjustments.len(), 1);
        assert_eq!(data.own_adjustments[0].adjustment.id(), own);
        assert_eq!(data.own_closings.len(), 1);
        assert_eq!(data.names[&world.jose_user], "José");
    }

    #[tokio::test]
    async fn tells_who_changed_his_own_schedule_or_absences_in_the_last_week() {
        let world = World::new();
        let (jose, maria) = (world.jose.id(), world.maria.id());
        let own = change_schedule(&world, jose, "2026-10-01", world.jose_user, 2);
        change_schedule(&world, jose, "2026-11-01", world.manager_user, 2);
        change_schedule(&world, jose, "2026-09-01", world.jose_user, 9);
        change_schedule(&world, maria, "2026-10-01", world.jose_user, 2);

        let data = notices(&world, &world.manager(BOTH)).await.unwrap();
        let key = notices(&world, &integration(world.company_id, BOTH)).await;

        assert_eq!(data.own_expected_changes, [own]);
        assert_eq!(data.names[&world.jose_user], "José");
        assert!(key.unwrap().own_expected_changes.is_empty());
    }

    #[tokio::test]
    async fn never_tells_the_person_who_made_the_change() {
        let world = World::new();
        adjust(&world, world.jose_user, 2);
        close(&world, world.jose_user);
        change_schedule(&world, world.jose.id(), "2026-10-01", world.jose_user, 2);

        let data = notices(&world, &user(world.company_id, world.jose_user, BOTH))
            .await
            .unwrap();

        assert!(data.own_adjustments.is_empty());
        assert!(data.own_closings.is_empty());
        assert!(data.own_expected_changes.is_empty());
    }

    #[tokio::test]
    async fn needs_to_read_and_to_edit_the_punches() {
        let world = World::new();
        for (granted, missing) in [
            (&["time_punch:read"][..], "time_punch:update"),
            (&["time_punch:update"][..], "time_punch:read"),
        ] {
            let refused = notices(&world, &member(world.company_id, granted)).await;

            assert!(matches!(refused, Err(UseCaseError::Forbidden(code)) if code == missing));
        }
    }

    #[tokio::test]
    async fn another_companys_changes_are_not_told() {
        let world = World::new();
        adjust(&world, world.jose_user, 2);
        close(&world, world.jose_user);
        change_schedule(&world, world.jose.id(), "2026-10-01", world.jose_user, 2);
        world.punches(&world.jose, days_ago(3), &["07:58"]);

        let data = notices(&world, &owner(Uuid::now_v7())).await.unwrap();

        assert!(data.incomplete.is_empty());
        assert!(data.own_adjustments.is_empty());
        assert!(data.own_closings.is_empty());
        assert!(data.own_expected_changes.is_empty());
    }
}
