pub mod camera;
pub mod company;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod media;
pub mod stream_event;
pub mod viewer_token;

use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller, CallerKind, RepositoryError, UseCaseError};

use crate::enterprise::entities::stream_event::StreamEvent;
use crate::enterprise::value_objects::publish_secret::PublishSecret;

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn random_secret() -> Result<PublishSecret, UseCaseError> {
    PublishSecret::generate(getrandom::fill)
        .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))
}

pub(crate) fn stream_event_action(actor: &Actor, event: &StreamEvent) -> ActionPerformed {
    ActionPerformed::new(
        actor,
        "monitoring.camera_stream_event.register",
        "camera_stream_event",
        event.id(),
    )
    .after(json!({
        "id": event.id(),
        "camera_id": event.camera_id(),
        "kind": event.kind().as_str(),
        "reason": event.reason().map(|reason| reason.as_str()),
        "codec": event.codec(),
        "has_audio": event.has_audio(),
        "occurred_at": event.occurred_at(),
    }))
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::value_objects::stream_event_kind::StreamEventReason;

    #[test]
    fn only_the_system_passes_require_system() {
        assert!(require_system(&Caller::system(None)).is_ok());
        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(Uuid::now_v7()),
            CallerKind::Integration(Uuid::now_v7()),
        ] {
            assert!(require_system(&Caller::new(None, kind)).is_err());
        }
    }

    #[test]
    fn random_secrets_differ() {
        assert_ne!(random_secret().unwrap(), random_secret().unwrap());
    }

    #[test]
    fn the_stream_event_action_never_carries_the_remote_ip() {
        let company_id = Uuid::now_v7();
        let ip = "198.51.100.77";
        for event in [
            StreamEvent::started(
                company_id,
                Uuid::now_v7(),
                Some("H264"),
                true,
                Some(ip),
                shared_kernel::now(),
            ),
            StreamEvent::rejected(
                company_id,
                Uuid::now_v7(),
                StreamEventReason::InvalidCredential,
                None,
                Some(ip),
                shared_kernel::now(),
            )
            .unwrap(),
        ] {
            let action = stream_event_action(&Actor::system(None, company_id), &event);
            let json = serde_json::to_string(&action).unwrap();

            assert!(!json.contains(ip), "{json}");
            assert!(!json.contains("remote_ip"), "{json}");
            assert_eq!(action.action, "monitoring.camera_stream_event.register");
        }
    }
}
