pub mod database;
pub mod events;
pub mod http;
pub mod jobs;

use crate::application::usecases::login_code::IssuedCode;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

#[derive(Debug, Clone)]
pub struct Settings {
    pub code_secret: CodeSecret,
    pub log_codes: bool,
}

fn log_code(settings: &Settings, issued: Option<&IssuedCode>) {
    if let (true, Some(issued)) = (settings.log_codes, issued) {
        tracing::info!(
            user_id = %issued.login_code.user_id(),
            purpose = %issued.login_code.purpose(),
            code = issued.code.as_str(),
            "development login code"
        );
    }
}
