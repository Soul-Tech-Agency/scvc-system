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
use shared_kernel::value_objects::Email;

use super::require_system;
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
        "email": user.email().map(Email::as_str),
        "email_proven_at": user.email_proven_at(),
        "phone": user.phone().as_str(),
        "phone_proven_at": user.phone_proven_at(),
        "document": user.document().as_str(),
        "confirmed_at": user.confirmed_at(),
        "created_at": user.created_at(),
        "deleted_at": user.deleted_at(),
    })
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
    fn a_user_without_email_is_audited_with_a_null_email() {
        let json = user_json(&crate::application::usecases::fixtures::jose());

        assert!(json["email"].is_null());
        assert_eq!(json["phone"], "+5514966666666");
    }

    #[test]
    fn the_personal_fields_of_a_user_are_the_name_the_email_the_phone_and_the_document() {
        assert_eq!(PERSONAL_FIELDS, ["/name", "/email", "/phone", "/document"]);
    }
}
