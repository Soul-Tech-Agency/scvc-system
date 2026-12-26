use async_trait::async_trait;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, PrintImageDeleted};

use crate::application::usecases::image::delete_files::DeleteImageFilesUseCase;

/// Changes no table, so it records no inbox entry.
pub struct PrintImageDeletedSubscriber {
    usecase: DeleteImageFilesUseCase,
}

impl PrintImageDeletedSubscriber {
    pub fn new(usecase: DeleteImageFilesUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for PrintImageDeletedSubscriber {
    fn name(&self) -> &'static str {
        "printable_forms.PrintImageDeleted"
    }

    fn event_type(&self) -> &'static str {
        PrintImageDeleted::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: PrintImageDeleted = event
            .decode()
            .map_err(|_| "could not decode the PrintImageDeleted payload")?;
        self.usecase
            .handle(payload.company_id, payload.file_id)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bytes::Bytes;
    use futures_util::StreamExt;
    use shared_kernel::Caller;
    use shared_kernel::storage::{FileStorage, InMemoryFileStorage};
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::image::image_keys;

    async fn put(storage: &InMemoryFileStorage, key: &str) {
        let body = futures_util::stream::once(async { Ok(Bytes::from_static(b"x")) }).boxed();
        storage.put(key, body).await.unwrap();
    }

    #[tokio::test]
    async fn deletes_both_files_of_the_image_only_and_takes_the_event_twice() {
        let storage = Arc::new(InMemoryFileStorage::default());
        let (company_id, file_id) = (Uuid::now_v7(), Uuid::now_v7());
        let kept = image_keys(company_id, Uuid::now_v7());
        for key in image_keys(company_id, file_id).iter().chain(&kept) {
            put(&storage, key).await;
        }
        let subscriber =
            PrintImageDeletedSubscriber::new(DeleteImageFilesUseCase::new(storage.clone()));
        let event = EventEnvelope::new(
            &Caller::system(None),
            &PrintImageDeleted {
                company_id,
                file_id,
            },
        );

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(storage.keys(), kept);
    }
}
