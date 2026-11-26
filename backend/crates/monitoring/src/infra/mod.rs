pub mod clock;
pub mod database;
pub mod events;
pub mod gateways;
pub mod http;
pub mod jobs;

use std::fmt;
use std::net::IpAddr;

use shared_kernel::DomainError;

use crate::application::usecases::camera::PublishEndpoint;
use crate::application::usecases::media::authorize::{InternalReader, MediaAccess};
use crate::application::usecases::viewer_token::ViewerKey;
use crate::enterprise::value_objects::codec_policy::CodecPolicy;

pub struct InternalReaderSettings {
    pub token: String,
    pub networks: Vec<IpAddr>,
}

#[derive(Clone)]
pub struct MediaSettings {
    public_url: String,
    endpoint: PublishEndpoint,
    viewer_key: ViewerKey,
    access: MediaAccess,
    codecs: CodecPolicy,
}

impl MediaSettings {
    pub fn new(
        public_url: &str,
        rtmp_url: &str,
        viewer_token_secret: &str,
        remux_secret: &str,
        h265_enabled: bool,
        internal_reader: Option<InternalReaderSettings>,
    ) -> Result<Self, DomainError> {
        if remux_secret.is_empty() {
            return Err(DomainError::Invalid {
                field: "remux_secret",
                message: "Informe o segredo do remux.".to_string(),
            });
        }
        if internal_reader
            .as_ref()
            .is_some_and(|reader| reader.token.is_empty())
        {
            return Err(DomainError::Invalid {
                field: "internal_reader_token",
                message: "Informe o token do leitor interno.".to_string(),
            });
        }
        Ok(Self {
            public_url: public_url.trim_end_matches('/').to_string(),
            endpoint: PublishEndpoint::new(rtmp_url),
            viewer_key: ViewerKey::new(viewer_token_secret.as_bytes())?,
            access: MediaAccess {
                remux_secret: remux_secret.to_string(),
                internal_reader: internal_reader.map(|reader| InternalReader {
                    token: reader.token,
                    networks: reader.networks,
                }),
            },
            codecs: CodecPolicy::new(h265_enabled),
        })
    }
}

impl fmt::Debug for MediaSettings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MediaSettings")
            .field("public_url", &self.public_url)
            .field("endpoint", &self.endpoint)
            .field("viewer_key", &self.viewer_key)
            .field("access", &self.access)
            .field("codecs", &self.codecs)
            .finish()
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::application::usecases::fixtures::{PUBLIC_URL, REMUX_SECRET, RTMP_URL};

    pub const VIEWER_SECRET: &str =
        "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";

    pub fn settings() -> MediaSettings {
        MediaSettings::new(
            PUBLIC_URL,
            RTMP_URL,
            VIEWER_SECRET,
            REMUX_SECRET,
            false,
            None,
        )
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{PUBLIC_URL, REMUX_SECRET, RTMP_URL};

    #[test]
    fn refuses_a_short_viewer_secret_and_an_empty_remux_secret() {
        assert!(
            MediaSettings::new(PUBLIC_URL, RTMP_URL, "short", REMUX_SECRET, false, None).is_err()
        );
        assert!(
            MediaSettings::new(
                PUBLIC_URL,
                RTMP_URL,
                testing::VIEWER_SECRET,
                "",
                false,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn debug_shows_no_secret() {
        let debug = format!(
            "{:?}",
            MediaSettings::new(
                PUBLIC_URL,
                RTMP_URL,
                testing::VIEWER_SECRET,
                REMUX_SECRET,
                false,
                Some(InternalReaderSettings {
                    token: "reader-token-value".to_string(),
                    networks: Vec::new()
                })
            )
            .unwrap()
        );

        assert!(!debug.contains(testing::VIEWER_SECRET));
        assert!(!debug.contains(REMUX_SECRET));
        assert!(!debug.contains("reader-token-value"));
    }
}
