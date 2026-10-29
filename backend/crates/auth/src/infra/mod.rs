pub mod confirmations;
pub mod database;
pub mod events;
pub mod gateways;
pub mod http;
pub mod jobs;

use std::fmt;

use crate::application::usecases::login_code::IssuedCode;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

#[derive(Debug, Clone)]
pub struct Settings {
    pub code_secret: CodeSecret,
    pub log_codes: bool,
}

#[derive(Clone)]
pub struct AssistantSettings {
    pub issuer: String,
    pub app_url: String,
    pub resource: String,
    pub redirect_uris: Vec<String>,
    pub introspection_secret: String,
    pub multi_company: bool,
}

impl fmt::Debug for AssistantSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AssistantSettings")
            .field("issuer", &self.issuer)
            .field("app_url", &self.app_url)
            .field("resource", &self.resource)
            .field("redirect_uris", &self.redirect_uris)
            .field("multi_company", &self.multi_company)
            .finish_non_exhaustive()
    }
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
