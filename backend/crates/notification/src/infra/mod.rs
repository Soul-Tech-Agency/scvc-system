pub mod database;
pub mod events;
pub mod gateways;

#[derive(Debug, Clone)]
pub struct Settings {
    pub app_name: String,
    pub app_url: Option<String>,
}
