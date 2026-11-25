use std::sync::Arc;

use chrono::TimeDelta;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, UseCaseError};

use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::stream_event_repository::{
    PruneCount, StreamEventRepository,
};
use crate::application::usecases::require_system;

pub const RETENTION_DAYS: i64 = 90;

pub struct PruneStreamEventsRequest;

pub struct PruneStreamEventsResponse {
    pub data: Vec<PruneCount>,
}

pub struct PruneStreamEventsUseCase {
    stream_event_repository: Arc<dyn StreamEventRepository>,
    clock: Arc<dyn Clock>,
}

impl PruneStreamEventsUseCase {
    pub fn new(
        stream_event_repository: Arc<dyn StreamEventRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            stream_event_repository,
            clock,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: PruneStreamEventsRequest,
    ) -> Result<PruneStreamEventsResponse, UseCaseError> {
        require_system(caller)?;

        let request_id = caller.request_id();
        let action = move |count: PruneCount| {
            ActionPerformed::new(
                &Actor::system(request_id, count.company_id),
                "monitoring.camera_stream_event.prune",
                "company",
                count.company_id,
            )
            .after(json!({ "deleted": count.deleted, "ips_erased": count.ips_erased }))
        };
        let counts = self
            .stream_event_repository
            .prune(self.clock.now() - TimeDelta::days(RETENTION_DAYS), &action)
            .await?;

        Ok(PruneStreamEventsResponse { data: counts })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::usecases::fixtures::camera;
    use crate::enterprise::entities::stream_event::StreamEvent;
    use crate::enterprise::value_objects::stream_event_kind::StreamEventReason;

    const IP: &str = "198.51.100.20";

    #[tokio::test]
    async fn keeps_the_latest_state_start_and_rejection_per_reason_erases_their_old_ip_and_deletes_the_rest()
     {
        let company_id = Uuid::now_v7();
        let stored = camera(company_id, "Portaria");
        let other_company = camera(Uuid::now_v7(), "Silo");
        let repository = Arc::new(FakeCameraRepository::with(vec![
            stored.clone(),
            other_company.clone(),
        ]));
        let clock = Arc::new(FixedClock::default());
        let now = clock.now();
        let days = |n: i64| now - TimeDelta::days(n);
        let id = stored.id();
        let old_start =
            StreamEvent::started(company_id, id, Some("H264"), false, Some(IP), days(200));
        let latest_state = StreamEvent::stopped(company_id, id, false, days(100));
        let old_invalid = StreamEvent::rejected(
            company_id,
            id,
            StreamEventReason::InvalidCredential,
            None,
            Some(IP),
            days(150),
        )
        .unwrap();
        let latest_invalid = StreamEvent::rejected(
            company_id,
            id,
            StreamEventReason::InvalidCredential,
            None,
            Some(IP),
            days(120),
        )
        .unwrap();
        let latest_codec = StreamEvent::rejected(
            company_id,
            id,
            StreamEventReason::CodecNotSupported,
            Some("H265"),
            Some(IP),
            days(95),
        )
        .unwrap();
        let recent = StreamEvent::rejected(
            company_id,
            id,
            StreamEventReason::CameraRemoved,
            None,
            Some(IP),
            days(10),
        )
        .unwrap();
        let older_recent = StreamEvent::rejected(
            company_id,
            id,
            StreamEventReason::CameraRemoved,
            None,
            Some(IP),
            days(20),
        )
        .unwrap();
        let untouched = StreamEvent::started(
            other_company.company_id(),
            other_company.id(),
            Some("H264"),
            false,
            Some(IP),
            days(5),
        );
        for event in [
            &old_start,
            &latest_state,
            &old_invalid,
            &latest_invalid,
            &latest_codec,
            &recent,
            &older_recent,
            &untouched,
        ] {
            repository.add_event(event.clone());
        }

        let counts = PruneStreamEventsUseCase::new(repository.clone(), clock)
            .handle(&Caller::system(None), PruneStreamEventsRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(
            counts,
            vec![PruneCount {
                company_id,
                deleted: 1,
                ips_erased: 3
            }]
        );
        let remaining = repository.events_of(id);
        let ids: Vec<Uuid> = remaining.iter().map(StreamEvent::id).collect();
        assert_eq!(
            ids,
            vec![
                old_start.id(),
                latest_invalid.id(),
                latest_state.id(),
                latest_codec.id(),
                older_recent.id(),
                recent.id()
            ]
        );
        for event in &remaining {
            let old = event.occurred_at() < days(90);
            assert_eq!(
                event.remote_ip().is_none(),
                old || event.kind().as_str() == "publish_stopped"
            );
        }
        assert_eq!(repository.events_of(other_company.id()).len(), 1);
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "monitoring.camera_stream_event.prune");
        assert_eq!(actions[0].company_id, Some(company_id));
        assert_eq!(
            actions[0].after.as_ref().unwrap(),
            &json!({ "deleted": 1, "ips_erased": 3 })
        );
    }

    #[tokio::test]
    async fn nothing_old_writes_no_action() {
        let repository = Arc::new(FakeCameraRepository::default());

        let counts =
            PruneStreamEventsUseCase::new(repository.clone(), Arc::new(FixedClock::default()))
                .handle(&Caller::system(None), PruneStreamEventsRequest)
                .await
                .unwrap()
                .data;

        assert!(counts.is_empty());
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        assert!(matches!(
            PruneStreamEventsUseCase::new(
                Arc::new(FakeCameraRepository::default()),
                Arc::new(FixedClock::default())
            )
            .handle(
                &Caller::new(None, shared_kernel::CallerKind::Anonymous),
                PruneStreamEventsRequest
            )
            .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
