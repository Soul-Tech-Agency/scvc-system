use axum::http::HeaderValue;
use shared_kernel::{RepositoryError, UseCaseError};

pub const SESSION_COOKIE: &str = "session";

const MAX_AGE_SECONDS: i64 = 30 * 24 * 60 * 60;

pub fn expired_session_cookie() -> HeaderValue {
    HeaderValue::from_static("session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0")
}

pub(crate) fn session_cookie(token: &str) -> Result<HeaderValue, UseCaseError> {
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={MAX_AGE_SECONDS}"
    ))
    .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_cookie_has_every_attribute() {
        assert_eq!(
            session_cookie("abc").unwrap(),
            "session=abc; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=2592000"
        );
    }

    #[test]
    fn expired_cookie_clears_the_session() {
        assert_eq!(
            expired_session_cookie(),
            "session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
        );
    }
}
