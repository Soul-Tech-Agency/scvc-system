use axum::http::HeaderValue;

pub const SESSION_COOKIE: &str = "session";

pub fn expired_session_cookie() -> HeaderValue {
    HeaderValue::from_static("session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0")
}
