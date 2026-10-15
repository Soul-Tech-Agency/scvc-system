use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;

use crate::application::gateways::message_gateway::{Message, MessageGateway};

#[derive(Default)]
pub struct FakeMessageGateway {
    sent: Mutex<Vec<Message>>,
    successes_left: Option<Mutex<usize>>,
}

impl FakeMessageGateway {
    pub fn failing_after(successes: usize) -> Self {
        Self {
            sent: Mutex::default(),
            successes_left: Some(Mutex::new(successes)),
        }
    }

    pub fn sent(&self) -> Vec<Message> {
        self.sent.lock().unwrap().clone()
    }
}

#[async_trait]
impl MessageGateway for FakeMessageGateway {
    async fn send(&self, message: &Message) -> Result<Option<String>, UseCaseError> {
        if let Some(successes_left) = &self.successes_left {
            let mut successes_left = successes_left.lock().unwrap();
            if *successes_left == 0 {
                return Err(UseCaseError::Gateway {
                    service: "fake",
                    source: "the provider is down".into(),
                });
            }
            *successes_left -= 1;
        }

        let mut sent = self.sent.lock().unwrap();
        sent.push(message.clone());
        Ok(Some(format!("provider-{}", sent.len())))
    }
}
