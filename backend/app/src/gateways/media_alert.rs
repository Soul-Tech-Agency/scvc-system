use std::time::Duration;

use reqwest::Client;
use reqwest::redirect::Policy;

use crate::BoxError;

#[derive(Clone)]
pub struct MediaAlert {
    client: Client,
    fail_url: String,
}

impl MediaAlert {
    pub fn new(url: &str) -> Result<Self, BoxError> {
        let client = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "the media alert client could not start")?;
        Ok(Self {
            client,
            fail_url: format!("{}/fail", url.trim_end_matches('/')),
        })
    }

    pub async fn fail(&self) {
        match self.client.get(&self.fail_url).send().await {
            Ok(response) if response.status().is_success() => {}
            Ok(response) => tracing::warn!(
                operation = "media_alert",
                status = response.status().as_u16(),
                "the media alert was not accepted"
            ),
            Err(_) => tracing::warn!(
                operation = "media_alert",
                "the media alert could not be sent"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings_the_fail_address_of_the_monitor() {
        assert_eq!(
            MediaAlert::new("https://monitor.example.com/ping/abc/")
                .unwrap()
                .fail_url,
            "https://monitor.example.com/ping/abc/fail"
        );
    }
}
