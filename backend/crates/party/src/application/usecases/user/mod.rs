pub mod apply_contact_change;
pub mod confirm;
pub mod get;
pub mod purge;
pub mod purge_unconfirmed;
pub mod register;
pub mod remove;
pub mod request_contact_change;
pub mod update;

use serde_json::json;
use shared_kernel::{Caller, CallerKind, UseCaseError};

use crate::enterprise::entities::contact_change::ContactChange;
use crate::enterprise::entities::user::User;

const PERSONAL_FIELDS: [&str; 4] = ["/name", "/email", "/phone", "/document"];

const CONTACT_CHANGE_PERSONAL_FIELDS: [&str; 1] = ["/destination"];

fn contact_change_json(change: &ContactChange) -> serde_json::Value {
    json!({
        "id": change.id(),
        "user_id": change.user_id(),
        "channel": change.channel().as_str(),
        "destination": change.destination(),
        "created_at": change.created_at(),
    })
}

fn user_json(user: &User) -> serde_json::Value {
    json!({
        "id": user.id(),
        "name": user.name(),
        "email": user.email().as_str(),
        "phone": user.phone().as_str(),
        "document": user.document().as_str(),
        "confirmed_at": user.confirmed_at(),
        "created_at": user.created_at(),
        "deleted_at": user.deleted_at(),
    })
}

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    match caller.kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::ana;

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_user() {
        let json = user_json(&ana());

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn the_only_personal_field_of_a_contact_change_is_its_destination() {
        let change = crate::enterprise::entities::contact_change::ContactChange::new(
            uuid::Uuid::now_v7(),
            crate::enterprise::value_objects::contact::Contact::parse("nova@example.com").unwrap(),
        )
        .unwrap();
        let json = contact_change_json(&change);

        assert_eq!(CONTACT_CHANGE_PERSONAL_FIELDS, ["/destination"]);
        assert_eq!(json.pointer("/destination").unwrap(), "nova@example.com");
        assert_eq!(json["channel"], "email");
    }

    #[test]
    fn the_personal_fields_of_a_user_are_the_name_the_email_the_phone_and_the_document() {
        assert_eq!(PERSONAL_FIELDS, ["/name", "/email", "/phone", "/document"]);
    }

    #[test]
    fn only_the_system_passes_require_system() {
        use shared_kernel::{Caller, CallerKind};

        assert!(require_system(&Caller::system(None)).is_ok());
        for kind in [
            CallerKind::Anonymous,
            CallerKind::User(uuid::Uuid::now_v7()),
            CallerKind::Integration(uuid::Uuid::now_v7()),
        ] {
            assert!(matches!(
                require_system(&Caller::new(None, kind)),
                Err(UseCaseError::Forbidden("system"))
            ));
        }
    }
}
