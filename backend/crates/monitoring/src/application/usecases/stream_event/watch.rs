use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use chrono::TimeDelta;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, UseCaseError};
use uuid::Uuid;

use crate::application::gateways::media_server::{LivePath, MediaServer};
use crate::application::ports::clock::Clock;
use crate::application::repositories::traits::stream_event_repository::{
    StreamEventRepository, WatchedCamera,
};
use crate::application::usecases::{require_system, stream_event_action};
use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::codec_policy::CodecPolicy;
use crate::enterprise::value_objects::stream_event_kind::StreamEventReason;

pub const ROTATION_MARGIN_SECONDS: i64 = 30;
pub const FAILURES_BEFORE_UNREACHABLE: u32 = 3;

pub struct WatchStreamsRequest;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WatchSummary {
    pub started: usize,
    pub stopped: usize,
    pub rejected: usize,
    pub kicked: usize,
}

pub struct WatchStreamsResponse {
    pub data: WatchSummary,
}

pub struct WatchStreamsUseCase {
    stream_event_repository: Arc<dyn StreamEventRepository>,
    media_server: Arc<dyn MediaServer>,
    codecs: CodecPolicy,
    clock: Arc<dyn Clock>,
    failures: AtomicU32,
}

impl WatchStreamsUseCase {
    pub fn new(
        stream_event_repository: Arc<dyn StreamEventRepository>,
        media_server: Arc<dyn MediaServer>,
        codecs: CodecPolicy,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            stream_event_repository,
            media_server,
            codecs,
            clock,
            failures: AtomicU32::new(0),
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        _request: WatchStreamsRequest,
    ) -> Result<WatchStreamsResponse, UseCaseError> {
        require_system(caller)?;

        let paths = match self.media_server.live_paths().await {
            Ok(paths) => {
                self.failures.store(0, Ordering::Relaxed);
                paths
            }
            Err(error) => {
                let failures = self.failures.fetch_add(1, Ordering::Relaxed) + 1;
                if failures >= FAILURES_BEFORE_UNREACHABLE {
                    self.stop_all(caller).await?;
                }
                return Err(error);
            }
        };

        let paths: HashMap<Uuid, LivePath> = paths
            .into_iter()
            .map(|path| (path.camera_id, path))
            .collect();
        let mut ids: BTreeSet<Uuid> = paths.keys().copied().collect();
        ids.extend(self.stream_event_repository.live_camera_ids().await?);
        let ids: Vec<Uuid> = ids.into_iter().collect();

        let mut summary = WatchSummary::default();
        let mut first_error = None;
        for camera in self.stream_event_repository.watched(&ids).await? {
            if let Err(error) = self
                .watch(caller, &camera, paths.get(&camera.camera_id), &mut summary)
                .await
            {
                tracing::warn!(camera_id = %camera.camera_id, %error, "stream watch failed for a camera");
                first_error.get_or_insert(error);
            }
        }
        match first_error {
            Some(error) => Err(error),
            None => Ok(WatchStreamsResponse { data: summary }),
        }
    }

    async fn stop_all(&self, caller: &Caller) -> Result<(), UseCaseError> {
        let ids = self.stream_event_repository.live_camera_ids().await?;
        for camera in self.stream_event_repository.watched(&ids).await? {
            if !camera.is_live() {
                continue;
            }
            let event =
                StreamEvent::stopped(camera.company_id, camera.camera_id, true, self.clock.now());
            let writes = vec![self.with_action(caller, &camera, event)];
            self.stream_event_repository
                .append(camera.camera_id, camera.marker(), &writes)
                .await?;
        }
        Ok(())
    }

    fn with_action(
        &self,
        caller: &Caller,
        camera: &WatchedCamera,
        event: StreamEvent,
    ) -> (StreamEvent, ActionPerformed) {
        let actor = Actor::system(caller.request_id(), camera.company_id);
        let action = stream_event_action(&actor, &event);
        (event, action)
    }

    fn must_kick(camera: &WatchedCamera, path: &LivePath) -> bool {
        if path.publisher_conn_id.is_none() && path.publisher_since.is_none() {
            return false;
        }
        camera.removed
            || path.publisher_since.is_some_and(|created| {
                created <= camera.secret_rotated_at + TimeDelta::seconds(ROTATION_MARGIN_SECONDS)
            })
    }

    async fn watch(
        &self,
        caller: &Caller,
        camera: &WatchedCamera,
        path: Option<&LivePath>,
        summary: &mut WatchSummary,
    ) -> Result<(), UseCaseError> {
        let now = self.clock.now();
        let mut outcome = WatchSummary::default();

        let must_kick = path.is_some_and(|path| Self::must_kick(camera, path));
        let mut kicked = must_kick && self.kick(camera.camera_id).await;
        if kicked {
            outcome.kicked += 1;
        }

        let refused_codec = path
            .filter(|_| !must_kick)
            .and_then(|path| path.video_codec.as_deref())
            .filter(|codec| !self.codecs.allows(codec));

        let mut writes = Vec::new();
        if let (Some(codec), Some(path)) = (refused_codec, path) {
            if self.kick(camera.camera_id).await {
                outcome.kicked += 1;
                kicked = true;
            }
            let already = match (camera.latest_codec_rejection, path.publisher_since) {
                (Some(latest), Some(created)) => latest.occurred_at >= created,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if !already {
                let event = StreamEvent::rejected(
                    camera.company_id,
                    camera.camera_id,
                    StreamEventReason::CodecNotSupported,
                    Some(codec),
                    path.remote_ip.as_deref(),
                    now,
                )?;
                writes.push(self.with_action(caller, camera, event));
                outcome.rejected += 1;
            }
        }

        let online = path.filter(|path| path.online_since.is_some());
        let startable = online.filter(|path| {
            !must_kick
                && refused_codec.is_none()
                && !camera.removed
                && path
                    .video_codec
                    .as_deref()
                    .is_some_and(|codec| self.codecs.allows(codec))
        });

        if let Some(path) = startable.filter(|_| !camera.is_live()) {
            let event = StreamEvent::started(
                camera.company_id,
                camera.camera_id,
                path.video_codec.as_deref(),
                path.has_audio,
                path.remote_ip.as_deref(),
                now,
            );
            writes.push(self.with_action(caller, camera, event));
            outcome.started += 1;
        } else if camera.is_live() && (online.is_none() || kicked || (camera.removed && !must_kick))
        {
            let event = StreamEvent::stopped(camera.company_id, camera.camera_id, false, now);
            writes.push(self.with_action(caller, camera, event));
            outcome.stopped += 1;
        }

        summary.kicked += outcome.kicked;
        if writes.is_empty() {
            return Ok(());
        }
        if self
            .stream_event_repository
            .append(camera.camera_id, camera.marker(), &writes)
            .await?
        {
            summary.started += outcome.started;
            summary.stopped += outcome.stopped;
            summary.rejected += outcome.rejected;
        }
        Ok(())
    }

    async fn kick(&self, camera_id: Uuid) -> bool {
        match self.media_server.kick_publisher(camera_id).await {
            Ok(()) => true,
            Err(_) => {
                tracing::warn!(%camera_id, operation = "kick_publisher", "kick failed; retried on the next poll");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::gateways::fakes::media_server::FakeMediaServer;
    use crate::application::ports::fakes::clock::FixedClock;
    use crate::application::repositories::fakes::camera_repository::FakeCameraRepository;
    use crate::application::repositories::traits::camera_repository::CameraRepository;
    use crate::application::usecases::fixtures::{camera_at, live, secret};
    use crate::enterprise::entities::camera::Camera;
    use crate::enterprise::value_objects::camera_stream::StreamState;
    use crate::enterprise::value_objects::stream_event_kind::StreamEventKind;

    struct Setup {
        repository: Arc<FakeCameraRepository>,
        media_server: Arc<FakeMediaServer>,
        clock: Arc<FixedClock>,
        camera: Camera,
        usecase: WatchStreamsUseCase,
    }

    fn setup_with(h265: bool, camera: Camera) -> Setup {
        let clock = Arc::new(FixedClock::at(camera.created_at() + TimeDelta::hours(1)));
        let repository = Arc::new(FakeCameraRepository::with(vec![camera.clone()]));
        let media_server = Arc::new(FakeMediaServer::default());
        let usecase = WatchStreamsUseCase::new(
            repository.clone(),
            media_server.clone(),
            CodecPolicy::new(h265),
            clock.clone(),
        );
        Setup {
            repository,
            media_server,
            clock,
            camera,
            usecase,
        }
    }

    fn setup() -> Setup {
        let created = shared_kernel::now() - TimeDelta::days(2);
        setup_with(
            false,
            camera_at(Uuid::now_v7(), "Portaria", &secret(1), created),
        )
    }

    fn path(setup: &Setup) -> LivePath {
        let mut path = live(setup.camera.id());
        path.online_since = Some(setup.clock.now() - TimeDelta::seconds(3));
        path.publisher_since = Some(setup.clock.now() - TimeDelta::seconds(4));
        path
    }

    async fn poll(setup: &Setup) -> Result<WatchSummary, UseCaseError> {
        setup
            .usecase
            .handle(&Caller::system(None), WatchStreamsRequest)
            .await
            .map(|response| response.data)
    }

    fn kinds(setup: &Setup) -> Vec<(StreamEventKind, Option<StreamEventReason>)> {
        setup
            .repository
            .events_of(setup.camera.id())
            .iter()
            .map(|event| (event.kind(), event.reason()))
            .collect()
    }

    fn status(setup: &Setup) -> StreamState {
        setup
            .repository
            .stored(setup.camera.id())
            .unwrap()
            .status()
            .state
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let setup = setup();

        assert!(matches!(
            setup
                .usecase
                .handle(
                    &Caller::new(None, shared_kernel::CallerKind::Anonymous),
                    WatchStreamsRequest
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn a_live_path_with_an_allowed_codec_starts_the_camera_with_its_codec_audio_and_ip() {
        let setup = setup();
        let mut path = path(&setup);
        path.has_audio = true;
        setup.media_server.set_paths(vec![path]);

        let summary = poll(&setup).await.unwrap();

        assert_eq!(summary.started, 1);
        let events = setup.repository.events_of(setup.camera.id());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind(), StreamEventKind::Started);
        assert_eq!(events[0].codec(), Some("H264"));
        assert_eq!(events[0].has_audio(), Some(true));
        assert_eq!(events[0].remote_ip(), Some("198.51.100.20"));
        let camera = setup.repository.stored(setup.camera.id()).unwrap();
        assert_eq!(camera.status().state, StreamState::Online);
        assert!(camera.audio_detected());
        assert!(setup.media_server.kicked().is_empty());
    }

    #[tokio::test]
    async fn every_write_is_a_stream_event_with_its_action_and_no_ip_in_the_audit() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        poll(&setup).await.unwrap();
        setup.media_server.set_paths(vec![]);
        poll(&setup).await.unwrap();

        let events = setup.repository.events();
        let actions = setup.repository.actions();
        assert_eq!(events.len(), 2);
        assert_eq!(actions.len(), 2);
        for (event, action) in events.iter().zip(&actions) {
            assert_eq!(action.entity_id, event.id());
            assert_eq!(action.action, "monitoring.camera_stream_event.register");
            assert!(
                !serde_json::to_string(action)
                    .unwrap()
                    .contains("198.51.100.20")
            );
        }
    }

    #[tokio::test]
    async fn a_second_poll_with_the_same_path_writes_nothing() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);

        poll(&setup).await.unwrap();
        let second = poll(&setup).await.unwrap();

        assert_eq!(second, WatchSummary::default());
        assert_eq!(setup.repository.events().len(), 1);
    }

    #[tokio::test]
    async fn the_path_gone_stops_the_camera() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        poll(&setup).await.unwrap();
        setup.media_server.set_paths(vec![]);

        let summary = poll(&setup).await.unwrap();

        assert_eq!(summary.stopped, 1);
        assert_eq!(
            kinds(&setup),
            vec![
                (StreamEventKind::Started, None),
                (StreamEventKind::Stopped, None)
            ]
        );
        assert_eq!(status(&setup), StreamState::Offline);
        assert!(
            !setup
                .repository
                .stored(setup.camera.id())
                .unwrap()
                .audio_detected()
        );
    }

    #[tokio::test]
    async fn a_stop_after_a_rejection_is_still_recorded() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        poll(&setup).await.unwrap();
        setup.repository.add_event(
            StreamEvent::rejected(
                setup.camera.company_id(),
                setup.camera.id(),
                StreamEventReason::InvalidCredential,
                None,
                None,
                setup.clock.now(),
            )
            .unwrap(),
        );
        assert_eq!(status(&setup), StreamState::Online);
        setup.clock.advance(TimeDelta::seconds(5));
        setup.media_server.set_paths(vec![]);

        poll(&setup).await.unwrap();

        assert_eq!(
            kinds(&setup).last(),
            Some(&(StreamEventKind::Stopped, None))
        );
        assert_eq!(status(&setup), StreamState::Offline);
    }

    #[tokio::test]
    async fn a_refused_codec_with_the_live_path_online_is_kicked_and_rejected_never_started() {
        let setup = setup();
        let mut path = path(&setup);
        path.video_codec = Some("H265".to_string());
        setup.media_server.set_paths(vec![path]);

        let summary = poll(&setup).await.unwrap();

        assert_eq!(summary.rejected, 1);
        assert_eq!(summary.started, 0);
        assert_eq!(setup.media_server.kicked(), vec![setup.camera.id()]);
        let events = setup.repository.events_of(setup.camera.id());
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].reason(),
            Some(StreamEventReason::CodecNotSupported)
        );
        assert_eq!(events[0].codec(), Some("H265"));

        poll(&setup).await.unwrap();
        assert_eq!(setup.repository.events().len(), 1);
    }

    #[tokio::test]
    async fn h265_starts_when_enabled() {
        let created = shared_kernel::now() - TimeDelta::days(2);
        let setup = setup_with(
            true,
            camera_at(Uuid::now_v7(), "Portaria", &secret(1), created),
        );
        let mut path = path(&setup);
        path.video_codec = Some("H265".to_string());
        setup.media_server.set_paths(vec![path]);

        poll(&setup).await.unwrap();

        assert_eq!(kinds(&setup), vec![(StreamEventKind::Started, None)]);
        assert!(setup.media_server.kicked().is_empty());
    }

    fn rotated(setup: &Setup) -> Setup {
        let mut camera = setup.camera.clone();
        camera.rotate_key(&secret(2), setup.clock.now());
        let created = setup.clock.now();
        let mut next = setup_with(false, camera);
        next.clock = Arc::new(FixedClock::at(created + TimeDelta::seconds(5)));
        next.usecase = WatchStreamsUseCase::new(
            next.repository.clone(),
            next.media_server.clone(),
            CodecPolicy::new(false),
            next.clock.clone(),
        );
        next
    }

    #[tokio::test]
    async fn a_publisher_older_than_the_rotation_is_kicked_whatever_its_audio_and_not_started() {
        let setup = rotated(&setup());
        let mut path = path(&setup);
        path.publisher_since = Some(setup.camera.secret_rotated_at() - TimeDelta::minutes(10));
        path.online_since = Some(setup.camera.secret_rotated_at() + TimeDelta::seconds(1));
        path.has_audio = true;
        setup.media_server.set_paths(vec![path]);

        let summary = poll(&setup).await.unwrap();

        assert_eq!(summary.kicked, 1);
        assert_eq!(setup.media_server.kicked(), vec![setup.camera.id()]);
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_live_camera_whose_old_publisher_is_kicked_is_stopped() {
        let setup = rotated(&setup());
        setup.repository.add_event(StreamEvent::started(
            setup.camera.company_id(),
            setup.camera.id(),
            Some("H264"),
            false,
            None,
            setup.camera.secret_rotated_at() - TimeDelta::minutes(5),
        ));
        let mut path = path(&setup);
        path.publisher_since = Some(setup.camera.secret_rotated_at() - TimeDelta::minutes(10));
        setup.media_server.set_paths(vec![path]);

        poll(&setup).await.unwrap();

        assert_eq!(
            kinds(&setup).last(),
            Some(&(StreamEventKind::Stopped, None))
        );
    }

    #[tokio::test]
    async fn a_failed_kick_blocks_the_start_but_stops_nothing_until_a_kick_succeeds() {
        let setup = rotated(&setup());
        setup.repository.add_event(StreamEvent::started(
            setup.camera.company_id(),
            setup.camera.id(),
            Some("H264"),
            false,
            None,
            setup.camera.secret_rotated_at() - TimeDelta::minutes(5),
        ));
        let mut path = path(&setup);
        path.publisher_since = Some(setup.camera.secret_rotated_at() - TimeDelta::minutes(10));
        setup.media_server.set_paths(vec![path]);
        setup.media_server.fail_kicks(true);

        poll(&setup).await.unwrap();
        assert_eq!(kinds(&setup), vec![(StreamEventKind::Started, None)]);

        setup.media_server.fail_kicks(false);
        poll(&setup).await.unwrap();
        assert_eq!(
            kinds(&setup).last(),
            Some(&(StreamEventKind::Stopped, None))
        );
    }

    #[tokio::test]
    async fn one_camera_failing_does_not_stop_the_others() {
        let setup = setup();
        let created = setup.camera.created_at();
        let other = camera_at(setup.camera.company_id(), "Silo", &secret(1), created);
        let action = ActionPerformed::new(
            &Caller::system(None),
            "monitoring.camera.test",
            "camera",
            other.id(),
        );
        setup.repository.register(&other, &action).await.unwrap();
        let mut other_path = path(&setup);
        other_path.camera_id = other.id();
        setup.media_server.set_paths(vec![path(&setup), other_path]);
        setup.repository.fail_appends_of(setup.camera.id());

        assert!(poll(&setup).await.is_err());

        assert!(setup.repository.events_of(setup.camera.id()).is_empty());
        assert_eq!(setup.repository.events_of(other.id()).len(), 1);
    }

    #[tokio::test]
    async fn the_rotation_margin_is_30_seconds() {
        for (offset, kicked) in [(30, true), (31, false)] {
            let setup = rotated(&setup());
            let mut path = path(&setup);
            path.publisher_since =
                Some(setup.camera.secret_rotated_at() + TimeDelta::seconds(offset));
            setup.media_server.set_paths(vec![path]);

            poll(&setup).await.unwrap();

            assert_eq!(!setup.media_server.kicked().is_empty(), kicked, "{offset}");
        }
    }

    #[tokio::test]
    async fn a_removed_live_camera_without_a_listed_publisher_is_stopped() {
        let created = shared_kernel::now() - TimeDelta::days(2);
        let mut camera = camera_at(Uuid::now_v7(), "Portaria", &secret(1), created);
        camera.remove(created + TimeDelta::days(1));
        let setup = setup_with(false, camera);
        setup.repository.add_event(StreamEvent::started(
            setup.camera.company_id(),
            setup.camera.id(),
            Some("H264"),
            false,
            None,
            created,
        ));
        let mut path = path(&setup);
        path.publisher_since = None;
        path.publisher_conn_id = None;
        setup.media_server.set_paths(vec![path]);

        poll(&setup).await.unwrap();

        assert_eq!(
            kinds(&setup).last(),
            Some(&(StreamEventKind::Stopped, None))
        );
        assert!(setup.media_server.kicked().is_empty());
    }

    #[tokio::test]
    async fn a_removed_camera_connection_is_kicked_and_never_started() {
        let created = shared_kernel::now() - TimeDelta::days(2);
        let mut camera = camera_at(Uuid::now_v7(), "Portaria", &secret(1), created);
        camera.remove(created);
        let setup = setup_with(false, camera);
        setup.media_server.set_paths(vec![path(&setup)]);

        poll(&setup).await.unwrap();

        assert_eq!(setup.media_server.kicked(), vec![setup.camera.id()]);
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn three_failed_polls_in_a_row_stop_the_live_cameras_as_unreachable() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        poll(&setup).await.unwrap();
        setup.media_server.fail(true);

        assert!(poll(&setup).await.is_err());
        assert!(poll(&setup).await.is_err());
        assert_eq!(status(&setup), StreamState::Online);
        assert!(poll(&setup).await.is_err());

        assert_eq!(
            kinds(&setup).last(),
            Some(&(
                StreamEventKind::Stopped,
                Some(StreamEventReason::MediaServerUnreachable)
            ))
        );
        assert!(poll(&setup).await.is_err());
        assert_eq!(setup.repository.events().len(), 2);

        setup.media_server.fail(false);
        poll(&setup).await.unwrap();
        assert_eq!(status(&setup), StreamState::Online);
    }

    #[tokio::test]
    async fn a_success_resets_the_failure_count() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        poll(&setup).await.unwrap();
        for _ in 0..2 {
            setup.media_server.fail(true);
            assert!(poll(&setup).await.is_err());
            assert!(poll(&setup).await.is_err());
            setup.media_server.fail(false);
            poll(&setup).await.unwrap();
        }

        assert_eq!(status(&setup), StreamState::Online);
        assert_eq!(setup.repository.events().len(), 1);
    }

    #[tokio::test]
    async fn a_concurrent_change_makes_the_poll_write_nothing_for_that_camera() {
        let setup = setup();
        setup.media_server.set_paths(vec![path(&setup)]);
        let watched = setup
            .repository
            .watched(&[setup.camera.id()])
            .await
            .unwrap();
        setup.repository.add_event(StreamEvent::stopped(
            setup.camera.company_id(),
            setup.camera.id(),
            false,
            setup.clock.now(),
        ));

        let written = setup
            .repository
            .append(
                setup.camera.id(),
                watched[0].marker(),
                &[setup.usecase.with_action(
                    &Caller::system(None),
                    &watched[0],
                    StreamEvent::stopped(
                        setup.camera.company_id(),
                        setup.camera.id(),
                        false,
                        setup.clock.now(),
                    ),
                )],
            )
            .await
            .unwrap();

        assert!(!written);
    }

    #[tokio::test]
    async fn a_failing_kick_does_not_fail_the_poll_and_is_retried_on_the_next_one() {
        let setup = rotated(&setup());
        let mut path = path(&setup);
        path.publisher_since = Some(setup.camera.secret_rotated_at() - TimeDelta::minutes(10));
        setup.media_server.set_paths(vec![path]);
        setup.media_server.fail_kicks(true);

        let first = poll(&setup).await.unwrap();

        assert_eq!(first.kicked, 0);
        assert!(setup.media_server.kicked().is_empty());
        assert!(setup.repository.events().is_empty());

        setup.media_server.fail_kicks(false);
        let second = poll(&setup).await.unwrap();

        assert_eq!(second.kicked, 1);
        assert_eq!(setup.media_server.kicked(), vec![setup.camera.id()]);
        assert!(setup.repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_live_path_of_an_unknown_camera_is_ignored() {
        let setup = setup();
        setup.media_server.set_paths(vec![live(Uuid::now_v7())]);

        let summary = poll(&setup).await.unwrap();

        assert_eq!(summary, WatchSummary::default());
        assert!(setup.repository.events().is_empty());
        assert!(setup.media_server.kicked().is_empty());
    }

    #[tokio::test]
    async fn a_refused_codec_on_a_removed_camera_is_kicked_and_never_recorded_as_a_start() {
        let mut camera = camera_at(
            Uuid::now_v7(),
            "Portaria",
            &secret(1),
            shared_kernel::now() - TimeDelta::days(2),
        );
        camera.remove(shared_kernel::now() - TimeDelta::hours(1));
        let setup = setup_with(false, camera);
        let mut path = path(&setup);
        path.video_codec = Some("MPEG-4 Video".to_string());
        setup.media_server.set_paths(vec![path]);

        poll(&setup).await.unwrap();

        assert_eq!(setup.media_server.kicked(), vec![setup.camera.id()]);
        assert!(
            kinds(&setup)
                .iter()
                .all(|(kind, _)| *kind != StreamEventKind::Started)
        );
    }
}
