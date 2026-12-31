use std::sync::Arc;

use chrono::{DateTime, Days, NaiveDate, TimeZone, Utc};
use chrono_tz::America::Sao_Paulo;
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Actor, Caller, UseCaseError, root_cause};

use crate::application::repositories::traits::ticket_repository::TicketRepository;
use crate::application::usecases::require_system_caller;
use shared_kernel::events::ScaleAutoReversalsSummarized;

pub struct SummarizeAutoReversalsRequest {
    pub day: NaiveDate,
}

pub struct SummarizeAutoReversalsResponse {
    pub data: Vec<ScaleAutoReversalsSummarized>,
    /// The failures the run went on after.
    pub failures: Vec<UseCaseError>,
}

pub struct SummarizeAutoReversalsUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
}

fn start_of(day: NaiveDate) -> Option<DateTime<Utc>> {
    Sao_Paulo
        .from_local_datetime(&day.and_hms_opt(0, 0, 0)?)
        .earliest()
        .map(|start| start.with_timezone(&Utc))
}

/// The days a run summarizes, the oldest first: the previous one, and the one before it in case
/// its own run was lost. A day already summarized sends nothing again.
pub fn days_to_summarize(now: DateTime<Utc>) -> Vec<NaiveDate> {
    let today = now.with_timezone(&Sao_Paulo).date_naive();
    [2, 1]
        .into_iter()
        .filter_map(|days| today.checked_sub_days(Days::new(days)))
        .collect()
}

impl SummarizeAutoReversalsUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>) -> Self {
        Self { ticket_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: SummarizeAutoReversalsRequest,
    ) -> Result<SummarizeAutoReversalsResponse, UseCaseError> {
        require_system_caller(caller)?;
        let day = request.day;
        let (Some(from), Some(to)) = (
            start_of(day),
            day.checked_add_days(Days::new(1)).and_then(start_of),
        ) else {
            return Ok(SummarizeAutoReversalsResponse {
                data: Vec::new(),
                failures: Vec::new(),
            });
        };

        let mut sent = Vec::new();
        let mut failures = Vec::new();
        for digest in self
            .ticket_repository
            .auto_reversals_between(day, from, to)
            .await?
        {
            let actor = Actor::system(caller.request_id(), digest.company_id);
            let summary = ScaleAutoReversalsSummarized {
                company_id: digest.company_id,
                scale_id: digest.scale_id,
                scale_name: digest.scale_name.clone(),
                responsible_user_id: digest.responsible_user_id,
                day,
                ticket_count: digest.tickets.len() as i64,
                scale_codes: digest
                    .tickets
                    .iter()
                    .map(|(_, code)| code.clone())
                    .collect(),
            };
            let action = ActionPerformed::new(
                &actor,
                "weighing.scale.auto_reversals_summarized",
                "scale",
                digest.scale_id,
            )
            .after(json!({
                "day": day,
                "ticket_count": summary.ticket_count,
                "ticket_ids": digest.tickets.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            }));
            let event = EventEnvelope::new(&actor, &summary);
            match self
                .ticket_repository
                .record_auto_reversal_summary(digest.scale_id, day, &action, &event)
                .await
            {
                Ok(true) => sent.push(summary),
                Ok(false) => {}
                Err(error) => {
                    tracing::error!(
                        scale_id = %digest.scale_id,
                        company_id = %digest.company_id,
                        error = %root_cause(&error),
                        "the scale's daily summary could not be recorded; the other scales go on"
                    );
                    failures.push(error.into());
                }
            }
        }
        Ok(SummarizeAutoReversalsResponse {
            data: sent,
            failures,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, moment, owner, system_caller};
    use crate::enterprise::entities::scale_removal::ScaleRemoval;
    use crate::enterprise::value_objects::deletion_reason::DeletionReason;
    use crate::enterprise::value_objects::scale_review::{RemovalOrigin, ReviewReason};

    fn usecase(world: &World) -> SummarizeAutoReversalsUseCase {
        SummarizeAutoReversalsUseCase::new(world.store.clone())
    }

    async fn summarize(world: &World, day: &str) -> Vec<ScaleAutoReversalsSummarized> {
        run(world, day).await.data
    }

    async fn run(world: &World, day: &str) -> SummarizeAutoReversalsResponse {
        usecase(world)
            .handle(
                &system_caller(),
                SummarizeAutoReversalsRequest {
                    day: day.parse().unwrap(),
                },
            )
            .await
            .unwrap()
    }

    async fn reversed(world: &World, external_id: &str, automatic: bool, at: &str) -> String {
        let mut request = world.request();
        request.external_id = external_id.to_string();
        request.scale_code = format!("C{external_id}");
        let ticket = world.import_request(request).await;
        let at = moment(at);
        let detected_at = at - chrono::Duration::minutes(5);
        world.store.update_ticket(ticket.id(), |ticket| {
            ticket.record_posted(Uuid::now_v7(), None);
            let reasons = if automatic {
                Vec::new()
            } else {
                vec![ReviewReason::AutoOff]
            };
            ticket.push_scale_removal_for_test(ScaleRemoval::detected(
                detected_at,
                None,
                RemovalOrigin::AppReport,
                reasons,
                detected_at,
            ));
            if automatic {
                ticket
                    .resolve_scale_removal(Vec::new(), &[], detected_at)
                    .unwrap();
            } else {
                let user = Uuid::now_v7();
                ticket
                    .set_scale_removal_reason(
                        DeletionReason::chosen("test", None).unwrap(),
                        user,
                        detected_at,
                    )
                    .unwrap();
                ticket.revert_scale_removal(user, detected_at).unwrap();
            }
            ticket.record_reversed();
            ticket.settle_scale_removal_reversal(None, at);
        });
        world.store.forget_writes();
        format!("C{external_id}")
    }

    #[tokio::test]
    async fn one_summary_per_scale_with_the_count_and_codes_of_the_previous_day() {
        let world = World::new().linked();
        let first = reversed(&world, "801", true, "2026-12-10T10:00:00-03:00").await;
        let second = reversed(&world, "802", true, "2026-12-10T23:30:00-03:00").await;
        reversed(&world, "803", true, "2026-12-11T00:30:00-03:00").await;
        reversed(&world, "804", false, "2026-12-10T12:00:00-03:00").await;

        let sent = summarize(&world, "2026-12-10").await;

        assert_eq!(
            sent,
            [ScaleAutoReversalsSummarized {
                company_id: world.company_id,
                scale_id: world.scale.id(),
                scale_name: "Balança da matriz".to_string(),
                responsible_user_id: world.scale.responsible_user_id(),
                day: "2026-12-10".parse().unwrap(),
                ticket_count: 2,
                scale_codes: vec![first, second],
            }]
        );
        assert_eq!(
            world.store.published::<ScaleAutoReversalsSummarized>(),
            sent
        );
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "weighing.scale.auto_reversals_summarized");
        assert!(action.personal_fields.is_empty());
    }

    #[tokio::test]
    async fn a_day_is_summarized_once_and_a_day_without_reversals_sends_nothing() {
        let world = World::new().linked();
        reversed(&world, "801", true, "2026-12-10T10:00:00-03:00").await;

        assert_eq!(summarize(&world, "2026-12-10").await.len(), 1);
        assert!(summarize(&world, "2026-12-10").await.is_empty());
        assert!(summarize(&world, "2026-12-09").await.is_empty());
        assert_eq!(
            world
                .store
                .published::<ScaleAutoReversalsSummarized>()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn a_scale_that_fails_is_logged_and_the_run_goes_on_and_retries_later() {
        let world = World::new().linked();
        reversed(&world, "801", true, "2026-12-10T10:00:00-03:00").await;
        world.store.fail_saves_of(world.scale.id());

        let failed = run(&world, "2026-12-10").await;
        assert!(failed.data.is_empty());
        assert_eq!(failed.failures.len(), 1);
        assert!(world.store.events().is_empty());

        world.store.failing_saves_clear_for_test();
        assert_eq!(summarize(&world, "2026-12-10").await.len(), 1);
    }

    #[test]
    fn a_run_summarizes_the_two_previous_days_in_brasilia_time() {
        let days = |dates: [&str; 2]| dates.map(|date| date.parse::<NaiveDate>().unwrap());

        assert_eq!(
            days_to_summarize(moment("2026-12-11T07:00:00-03:00")),
            days(["2026-12-09", "2026-12-10"])
        );
        assert_eq!(
            days_to_summarize(moment("2026-12-11T02:00:00Z")),
            days(["2026-12-08", "2026-12-09"])
        );
    }

    #[tokio::test]
    async fn the_run_after_a_lost_one_sends_the_lost_day_and_sends_no_day_twice() {
        let world = World::new().linked();
        reversed(&world, "801", true, "2026-12-08T10:00:00-03:00").await;
        reversed(&world, "802", true, "2026-12-09T10:00:00-03:00").await;
        reversed(&world, "803", true, "2026-12-10T10:00:00-03:00").await;

        let mut sent = Vec::new();
        for now in [
            "2026-12-09T07:00:00-03:00",
            "2026-12-11T07:00:00-03:00",
            "2026-12-11T07:01:00-03:00",
            "2026-12-12T07:00:00-03:00",
        ] {
            for day in days_to_summarize(moment(now)) {
                sent.extend(
                    summarize(&world, &day.to_string())
                        .await
                        .into_iter()
                        .map(|summary| (now, summary.day.to_string())),
                );
            }
        }

        assert_eq!(
            sent,
            [
                ("2026-12-09T07:00:00-03:00", "2026-12-08".to_string()),
                ("2026-12-11T07:00:00-03:00", "2026-12-09".to_string()),
                ("2026-12-11T07:00:00-03:00", "2026-12-10".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn only_the_system_summarizes() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    owner(world.company_id).caller(),
                    SummarizeAutoReversalsRequest {
                        day: "2026-12-10".parse().unwrap()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
