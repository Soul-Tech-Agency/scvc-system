use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::gateways::media_server::{LivePath, MediaServer};

#[derive(Default)]
pub struct FakeMediaServer {
    paths: Mutex<Vec<LivePath>>,
    failing: Mutex<bool>,
    failing_kicks: Mutex<bool>,
    kicked: Mutex<Vec<Uuid>>,
}

impl FakeMediaServer {
    pub fn failing() -> Self {
        let server = Self::default();
        server.fail(true);
        server
    }

    pub fn fail(&self, failing: bool) {
        *self.failing.lock().unwrap() = failing;
    }

    pub fn fail_kicks(&self, failing: bool) {
        *self.failing_kicks.lock().unwrap() = failing;
    }

    pub fn set_paths(&self, paths: Vec<LivePath>) {
        *self.paths.lock().unwrap() = paths;
    }

    pub fn kicked(&self) -> Vec<Uuid> {
        self.kicked.lock().unwrap().clone()
    }

    fn error() -> UseCaseError {
        UseCaseError::Gateway {
            service: "media_server",
            source: "unreachable".into(),
        }
    }
}

#[async_trait]
impl MediaServer for FakeMediaServer {
    async fn live_paths(&self) -> Result<Vec<LivePath>, UseCaseError> {
        if *self.failing.lock().unwrap() {
            return Err(Self::error());
        }
        Ok(self.paths.lock().unwrap().clone())
    }

    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError> {
        if *self.failing.lock().unwrap() || *self.failing_kicks.lock().unwrap() {
            return Err(Self::error());
        }
        self.kicked.lock().unwrap().push(camera_id);
        Ok(())
    }
}
