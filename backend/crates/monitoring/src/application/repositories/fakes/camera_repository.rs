use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::repositories::traits::camera_repository::{
    CameraCredential, CameraRepository, CompanyCounts, CompanyRemovedAction,
};
use crate::application::repositories::traits::stream_event_repository::{
    EventMark, PruneAction, PruneCount, StreamEventRepository, StreamMarker, WatchedCamera,
};
use crate::enterprise::entities::camera::{Camera, CameraRecord};
use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::camera_stream::{
    CameraStream, LastRejection, LatestStart, LatestState,
};
use crate::enterprise::value_objects::publish_secret::PublishSecretHash;
use crate::enterprise::value_objects::stream_event_kind::{
    REJECTION_REASONS, StreamEventKind, StreamEventReason,
};

#[derive(Default)]
pub struct FakeCameraRepository {
    cameras: Mutex<Vec<Camera>>,
    events: Mutex<Vec<StreamEvent>>,
    actions: Mutex<Vec<ActionPerformed>>,
    inbox: Mutex<HashSet<(Uuid, &'static str)>>,
    failing_appends: Mutex<HashSet<Uuid>>,
}

fn newest(events: &[&StreamEvent]) -> Option<StreamEvent> {
    events
        .iter()
        .max_by_key(|event| (event.occurred_at(), event.id()))
        .map(|event| (*event).clone())
}

fn is_state(kind: StreamEventKind) -> bool {
    matches!(kind, StreamEventKind::Started | StreamEventKind::Stopped)
}

fn record_of(camera: &Camera) -> CameraRecord {
    CameraRecord {
        id: camera.id(),
        company_id: camera.company_id(),
        name: camera.name().to_string(),
        location: camera.location().map(str::to_string),
        retention_days: camera.retention_days(),
        publish_secret_hash: camera.publish_secret_hash().clone(),
        secret_rotated_at: camera.secret_rotated_at(),
        created_at: camera.created_at(),
        deleted_at: camera.deleted_at(),
        stream: CameraStream::default(),
    }
}

fn mark(event: &StreamEvent) -> EventMark {
    EventMark {
        id: event.id(),
        kind: event.kind(),
        occurred_at: event.occurred_at(),
    }
}

impl FakeCameraRepository {
    pub fn with(cameras: Vec<Camera>) -> Self {
        Self {
            cameras: Mutex::new(cameras),
            ..Self::default()
        }
    }

    pub fn fail_appends_of(&self, camera_id: Uuid) {
        self.failing_appends.lock().unwrap().insert(camera_id);
    }

    pub fn add_event(&self, event: StreamEvent) {
        self.events.lock().unwrap().push(event);
    }

    pub fn events(&self) -> Vec<StreamEvent> {
        self.events.lock().unwrap().clone()
    }

    pub fn events_of(&self, camera_id: Uuid) -> Vec<StreamEvent> {
        let mut events: Vec<StreamEvent> = self
            .events()
            .into_iter()
            .filter(|event| event.camera_id() == camera_id)
            .collect();
        events.sort_by_key(|event| (event.occurred_at(), event.id()));
        events
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn stored(&self, id: Uuid) -> Option<Camera> {
        let camera = self
            .cameras
            .lock()
            .unwrap()
            .iter()
            .find(|camera| camera.id() == id)
            .cloned()?;
        Some(self.with_stream(camera))
    }

    fn write(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
        change: impl FnOnce(&mut CameraRecord) -> bool,
    ) -> Result<(), RepositoryError> {
        let conflict = || RepositoryError::Conflict("monitoring.cameras".to_string());
        let mut cameras = self.cameras.lock().unwrap();
        let stored = cameras
            .iter_mut()
            .find(|stored| {
                stored.id() == camera.id()
                    && stored.company_id() == camera.company_id()
                    && !stored.is_removed()
            })
            .ok_or_else(conflict)?;
        let mut record = record_of(stored);
        if !change(&mut record) {
            return Err(conflict());
        }
        *stored = Camera::restore(record).unwrap();
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    pub fn inbox_contains(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .contains(&(entry.event_id, entry.subscriber))
    }

    fn record(&self, entry: &InboxEntry) -> bool {
        self.inbox
            .lock()
            .unwrap()
            .insert((entry.event_id, entry.subscriber))
    }

    fn stream_of(&self, camera_id: Uuid) -> CameraStream {
        let events = self.events();
        let own: Vec<&StreamEvent> = events
            .iter()
            .filter(|event| event.camera_id() == camera_id)
            .collect();
        let states: Vec<&StreamEvent> = own
            .iter()
            .copied()
            .filter(|event| is_state(event.kind()))
            .collect();
        let starts: Vec<&StreamEvent> = own
            .iter()
            .copied()
            .filter(|event| event.kind() == StreamEventKind::Started)
            .collect();
        let rejections: Vec<&StreamEvent> = own
            .iter()
            .copied()
            .filter(|event| event.kind() == StreamEventKind::Rejected)
            .collect();
        let latest_state = newest(&states).map(|event| match event.kind() {
            StreamEventKind::Started => LatestState::Started,
            _ => LatestState::Stopped {
                occurred_at: event.occurred_at(),
            },
        });
        let latest_start = newest(&starts).map(|event| LatestStart {
            occurred_at: event.occurred_at(),
            codec: event.codec().map(str::to_string),
            has_audio: event.has_audio().unwrap_or(false),
        });
        let latest_rejection = newest(&rejections).and_then(|event| {
            Some(LastRejection {
                reason: event.reason()?,
                codec: event.codec().map(str::to_string),
                occurred_at: event.occurred_at(),
            })
        });
        CameraStream::new(latest_state, latest_start, latest_rejection)
    }

    fn with_stream(&self, camera: Camera) -> Camera {
        let mut record = record_of(&camera);
        record.stream = self.stream_of(camera.id());
        Camera::restore(record).unwrap()
    }

    fn latest_of(
        &self,
        camera_id: Uuid,
        keep: impl Fn(&StreamEvent) -> bool,
    ) -> Option<StreamEvent> {
        let events = self.events();
        let matching: Vec<&StreamEvent> = events
            .iter()
            .filter(|event| event.camera_id() == camera_id && keep(event))
            .collect();
        newest(&matching)
    }

    fn marker_of(&self, camera_id: Uuid) -> StreamMarker {
        StreamMarker {
            latest_state: self
                .latest_of(camera_id, |event| is_state(event.kind()))
                .map(|event| event.id()),
            latest_codec_rejection: self
                .latest_of(camera_id, |event| {
                    event.reason() == Some(StreamEventReason::CodecNotSupported)
                })
                .map(|event| event.id()),
        }
    }
}

#[async_trait]
impl CameraRepository for FakeCameraRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Camera>, RepositoryError> {
        Ok(self
            .stored(id)
            .filter(|camera| camera.company_id() == company_id && !camera.is_removed()))
    }

    async fn find_credential(&self, id: Uuid) -> Result<Option<CameraCredential>, RepositoryError> {
        Ok(self.stored(id).map(|camera| CameraCredential {
            id: camera.id(),
            company_id: camera.company_id(),
            publish_secret_hash: camera.publish_secret_hash().clone(),
            removed: camera.is_removed(),
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Camera>, RepositoryError> {
        let mut cameras: Vec<Camera> = self
            .cameras
            .lock()
            .unwrap()
            .iter()
            .filter(|camera| camera.company_id() == company_id && !camera.is_removed())
            .cloned()
            .collect();
        cameras.sort_by_key(|camera| std::cmp::Reverse((camera.created_at(), camera.id())));
        let total = cameras.len() as i64;
        let items = cameras
            .into_iter()
            .skip(usize::try_from(page.offset()).unwrap())
            .take(usize::try_from(page.limit()).unwrap())
            .map(|camera| self.with_stream(camera))
            .collect();
        Ok(Page { items, total })
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.cameras.lock().unwrap().iter().any(|camera| {
            camera.company_id() == company_id
                && camera.name() == name
                && !camera.is_removed()
                && Some(camera.id()) != except
        }))
    }

    async fn register(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.cameras.lock().unwrap().push(camera.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }

    async fn update(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.write(camera, action, |stored| {
            stored.name = camera.name().to_string();
            stored.location = camera.location().map(str::to_string);
            stored.retention_days = camera.retention_days();
            true
        })
    }

    async fn rotate_key(
        &self,
        camera: &Camera,
        previous_hash: &PublishSecretHash,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.write(camera, action, |stored| {
            if &stored.publish_secret_hash != previous_hash {
                return false;
            }
            stored.publish_secret_hash = camera.publish_secret_hash().clone();
            stored.secret_rotated_at = camera.secret_rotated_at();
            true
        })
    }

    async fn remove(
        &self,
        camera: &Camera,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.write(camera, action, |stored| {
            stored.deleted_at = camera.deleted_at();
            true
        })
    }

    async fn active_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .cameras
            .lock()
            .unwrap()
            .iter()
            .filter(|camera| camera.company_id() == company_id && !camera.is_removed())
            .map(Camera::id)
            .collect();
        ids.sort();
        Ok(ids)
    }

    async fn remove_all(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
        removed_at: DateTime<Utc>,
        action: &CompanyRemovedAction<'_>,
        inbox: &InboxEntry,
    ) -> Result<Option<u64>, RepositoryError> {
        if !self.record(inbox) {
            return Ok(None);
        }
        let mut removed = 0;
        for camera in self.cameras.lock().unwrap().iter_mut() {
            if camera.company_id() == company_id
                && ids.contains(&camera.id())
                && !camera.is_removed()
            {
                camera.remove(removed_at);
                removed += 1;
            }
        }
        if removed > 0 {
            self.actions.lock().unwrap().push(action(removed));
        }
        Ok(Some(removed))
    }

    async fn counts_of_company(&self, company_id: Uuid) -> Result<CompanyCounts, RepositoryError> {
        Ok(CompanyCounts {
            cameras: self
                .cameras
                .lock()
                .unwrap()
                .iter()
                .filter(|camera| camera.company_id() == company_id)
                .count() as i64,
            stream_events: self
                .events
                .lock()
                .unwrap()
                .iter()
                .filter(|event| event.company_id() == company_id)
                .count() as i64,
        })
    }

    async fn purge_company(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.record(inbox) {
            return Ok(false);
        }
        let mut events = self.events.lock().unwrap();
        let mut cameras = self.cameras.lock().unwrap();
        let before = events.len() + cameras.len();
        events.retain(|event| event.company_id() != company_id);
        cameras.retain(|camera| camera.company_id() != company_id);
        if events.len() + cameras.len() < before {
            self.actions.lock().unwrap().push(action.clone());
        }
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        self.record(entry);
        Ok(())
    }
}

#[async_trait]
impl StreamEventRepository for FakeCameraRepository {
    async fn latest_rejection_at(
        &self,
        camera_id: Uuid,
        reason: StreamEventReason,
    ) -> Result<Option<DateTime<Utc>>, RepositoryError> {
        Ok(self
            .latest_of(camera_id, |event| {
                event.kind() == StreamEventKind::Rejected && event.reason() == Some(reason)
            })
            .map(|event| event.occurred_at()))
    }

    async fn record_rejection(
        &self,
        event: &StreamEvent,
        action: &ActionPerformed,
        unless_since: DateTime<Utc>,
    ) -> Result<bool, RepositoryError> {
        let mut events = self.events.lock().unwrap();
        let recent = events.iter().any(|stored| {
            stored.camera_id() == event.camera_id()
                && stored.kind() == StreamEventKind::Rejected
                && stored.reason() == event.reason()
                && stored.occurred_at() > unless_since
        });
        if recent {
            return Ok(false);
        }
        events.push(event.clone());
        self.actions.lock().unwrap().push(action.clone());
        Ok(true)
    }

    async fn live_camera_ids(&self) -> Result<Vec<Uuid>, RepositoryError> {
        let ids: Vec<Uuid> = self
            .cameras
            .lock()
            .unwrap()
            .iter()
            .map(Camera::id)
            .collect();
        let mut live: Vec<Uuid> = ids
            .into_iter()
            .filter(|id| {
                self.latest_of(*id, |event| is_state(event.kind()))
                    .is_some_and(|event| event.kind() == StreamEventKind::Started)
            })
            .collect();
        live.sort();
        Ok(live)
    }

    async fn watched(&self, ids: &[Uuid]) -> Result<Vec<WatchedCamera>, RepositoryError> {
        let cameras: Vec<Camera> = self
            .cameras
            .lock()
            .unwrap()
            .iter()
            .filter(|camera| ids.contains(&camera.id()))
            .cloned()
            .collect();
        let mut watched: Vec<WatchedCamera> = cameras
            .iter()
            .map(|camera| WatchedCamera {
                camera_id: camera.id(),
                company_id: camera.company_id(),
                removed: camera.is_removed(),
                secret_rotated_at: camera.secret_rotated_at(),
                latest_state: self
                    .latest_of(camera.id(), |event| is_state(event.kind()))
                    .map(|event| mark(&event)),
                latest_codec_rejection: self
                    .latest_of(camera.id(), |event| {
                        event.reason() == Some(StreamEventReason::CodecNotSupported)
                    })
                    .map(|event| mark(&event)),
            })
            .collect();
        watched.sort_by_key(|camera| camera.camera_id);
        Ok(watched)
    }

    async fn append(
        &self,
        camera_id: Uuid,
        expected: StreamMarker,
        writes: &[(StreamEvent, ActionPerformed)],
    ) -> Result<bool, RepositoryError> {
        if self.failing_appends.lock().unwrap().contains(&camera_id) {
            return Err(RepositoryError::Unexpected("append failed".into()));
        }
        if self.marker_of(camera_id) != expected {
            return Ok(false);
        }
        for (event, action) in writes {
            self.events.lock().unwrap().push(event.clone());
            self.actions.lock().unwrap().push(action.clone());
        }
        Ok(true)
    }

    async fn prune(
        &self,
        cutoff: DateTime<Utc>,
        action: &PruneAction,
    ) -> Result<Vec<PruneCount>, RepositoryError> {
        let events = self.events();
        let mut kept: HashSet<Uuid> = HashSet::new();
        let camera_ids: HashSet<Uuid> = events.iter().map(StreamEvent::camera_id).collect();
        for camera_id in camera_ids {
            if let Some(event) = self.latest_of(camera_id, |event| is_state(event.kind())) {
                kept.insert(event.id());
            }
            if let Some(event) =
                self.latest_of(camera_id, |event| event.kind() == StreamEventKind::Started)
            {
                kept.insert(event.id());
            }
            for reason in REJECTION_REASONS {
                if let Some(event) = self.latest_of(camera_id, |event| {
                    event.kind() == StreamEventKind::Rejected && event.reason() == Some(reason)
                }) {
                    kept.insert(event.id());
                }
            }
        }
        let mut counts: BTreeMap<Uuid, PruneCount> = BTreeMap::new();
        let mut remaining = Vec::new();
        for event in events {
            let old = event.occurred_at() < cutoff;
            let count = counts.entry(event.company_id()).or_insert(PruneCount {
                company_id: event.company_id(),
                deleted: 0,
                ips_erased: 0,
            });
            if old && !kept.contains(&event.id()) {
                count.deleted += 1;
                continue;
            }
            if old && event.remote_ip().is_some() {
                count.ips_erased += 1;
                let mut erased = event;
                erased.erase_remote_ip();
                remaining.push(erased);
                continue;
            }
            remaining.push(event);
        }
        *self.events.lock().unwrap() = remaining;
        let touched: Vec<PruneCount> = counts
            .into_values()
            .filter(|count| count.deleted > 0 || count.ips_erased > 0)
            .collect();
        for count in &touched {
            self.actions.lock().unwrap().push(action(*count));
        }
        Ok(touched)
    }
}
