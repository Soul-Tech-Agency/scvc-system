pub(crate) mod end_user_sessions;
pub(crate) mod list;
pub(crate) mod purge_user_data;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod remove_all;

use serde_json::{Value, json};

use crate::enterprise::entities::session::Session;

pub(crate) const PERSONAL_FIELDS: [&str; 2] = ["/ip", "/user_agent"];

pub(crate) fn session_json(session: &Session) -> Value {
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
pub(crate) mod test_support {
    use chrono::{DateTime, Utc};
    use shared_kernel::{Caller, CallerKind};
    use uuid::Uuid;

    use crate::enterprise::entities::session::Session;

    pub(crate) fn user(user_id: Uuid) -> Caller {
        Caller::new(Some(Uuid::now_v7()), CallerKind::User(user_id))
    }

    pub(crate) fn session(user_id: Uuid, now: DateTime<Utc>) -> Session {
        Session::new(user_id, Uuid::now_v7().to_string(), None, None, now).unwrap()
    }
}
