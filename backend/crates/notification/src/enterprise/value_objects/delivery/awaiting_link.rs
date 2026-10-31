use std::fmt;

use uuid::Uuid;

#[derive(Clone, PartialEq, Eq)]
pub struct Personal(String);

impl Personal {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Personal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Personal(..)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingProduct {
    pub code: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingProducer {
    pub code: Option<Personal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryReason {
    CatchUp,
    Night,
    Ceiling,
}

pub fn links_url(app_url: &str, scale_id: Uuid) -> String {
    format!(
        "{}/balanca/tickets?situacao=awaiting_links&balanca={scale_id}&periodo=todos",
        app_url.trim_end_matches('/')
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_leads_to_the_awaiting_links_of_the_scale() {
        let scale_id = Uuid::nil();

        assert_eq!(
            links_url("https://app.example.com/", scale_id),
            "https://app.example.com/balanca/tickets?situacao=awaiting_links&balanca=00000000-0000-0000-0000-000000000000&periodo=todos"
        );
    }

    #[test]
    fn a_personal_value_never_shows_in_debug() {
        let producer = MissingProducer {
            code: Some(Personal::new("12345678901")),
        };

        assert!(!format!("{producer:?}").contains("12345678901"));
    }
}
