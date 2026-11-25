use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::gateways::media_server::{LivePath, MediaServer};

#[derive(Default)]
pub struct FakeMediaServer {
    paths: Mutex<Vec<LivePath>>,
    failing: Mutex<bool>,
    kicked: Mutex<Vec<Uuid>>,
    calls: Mutex<usize>,
}

impl FakeMediaServer {
    pub fn with(paths: Vec<LivePath>) -> Self {
        Self {
            paths: Mutex::new(paths),
            ..Self::default()
        }
    }

    pub fn failing() -> Self {
        let server = Self::default();
        server.fail(true);
        server
    }

    pub fn fail(&self, failing: bool) {
        *self.failing.lock().unwrap() = failing;
    }

    pub fn set_paths(&self, paths: Vec<LivePath>) {
        *self.paths.lock().unwrap() = paths;
    }

    pub fn kicked(&self) -> Vec<Uuid> {
        self.kicked.lock().unwrap().clone()
    }

    pub fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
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
        *self.calls.lock().unwrap() += 1;
        if *self.failing.lock().unwrap() {
            return Err(Self::error());
        }
        Ok(self.paths.lock().unwrap().clone())
    }

    async fn kick_publisher(&self, camera_id: Uuid) -> Result<(), UseCaseError> {
        *self.calls.lock().unwrap() += 1;
        if *self.failing.lock().unwrap() {
            return Err(Self::error());
        }
        self.kicked.lock().unwrap().push(camera_id);
        Ok(())
    }
}
