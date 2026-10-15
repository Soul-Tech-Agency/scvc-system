pub mod end_of_user;
pub mod list;
pub mod register;
pub mod remove;
pub mod remove_all;

use serde_json::json;

use crate::enterprise::entities::session::Session;

const PERSONAL_FIELDS: [&str; 2] = ["/ip", "/user_agent"];

fn session_json(session: &Session) -> serde_json::Value {
    json!({
        "id": session.id(),
        "user_id": session.user_id(),
        "ip": session.ip(),
        "user_agent": session.user_agent(),
        "created_at": session.created_at(),
        "expires_at": session.expires_at(),
        "ended_at": session.ended_at(),
    })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::value_objects::secret::SecretHash;

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_session() {
        let session = Session::new(
            Uuid::now_v7(),
            SecretHash::of("token"),
            Some("203.0.113.7"),
            Some("Mozilla/5.0"),
        )
        .unwrap();
        let json = session_json(&session);

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
        assert!(!json.to_string().contains(session.token_hash().as_str()));
    }
}
