use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::ports::scale_program_source::{
    SCALE_PROGRAM_SERVICE, ScaleProgramManifest, ScaleProgramSource,
};

pub struct FakeScaleProgramSource {
    answer: Mutex<Option<ScaleProgramManifest>>,
    calls: AtomicUsize,
}

impl FakeScaleProgramSource {
    pub fn answering(answer: ScaleProgramManifest) -> Self {
        Self {
            answer: Mutex::new(Some(answer)),
            calls: AtomicUsize::new(0),
        }
    }

    pub fn failing() -> Self {
        Self {
            answer: Mutex::new(None),
            calls: AtomicUsize::new(0),
        }
    }

    pub fn published(base_url: &str, body: &str) -> Self {
        Self::answering(ScaleProgramManifest::Published {
            base_url: base_url.to_string(),
            body: body.as_bytes().to_vec(),
        })
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl ScaleProgramSource for FakeScaleProgramSource {
    async fn latest(&self) -> Result<ScaleProgramManifest, UseCaseError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.answer
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| UseCaseError::Gateway {
                service: SCALE_PROGRAM_SERVICE,
                source: "the host is down".into(),
            })
    }
}
