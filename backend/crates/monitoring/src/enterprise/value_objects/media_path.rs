use std::fmt;

use uuid::Uuid;

use super::publish_secret::is_secret_text;

const LIVE_PREFIX: &str = "cam/";
const INGEST_PREFIX: &str = "in/";
const UUID_LENGTH: usize = 36;

#[derive(Clone, PartialEq, Eq)]
pub enum MediaPath {
    Live(Uuid),
    Ingest {
        camera_id: Uuid,
        secret: Option<String>,
    },
}

impl MediaPath {
    pub fn parse(value: &str) -> Option<Self> {
        if let Some(rest) = value.strip_prefix(LIVE_PREFIX) {
            return camera_id(rest).map(Self::Live);
        }
        let rest = value.strip_prefix(INGEST_PREFIX)?;
        match rest.split_once('/') {
            None => camera_id(rest).map(|camera_id| Self::Ingest {
                camera_id,
                secret: None,
            }),
            Some((id, secret)) if is_secret_text(secret) => {
                camera_id(id).map(|camera_id| Self::Ingest {
                    camera_id,
                    secret: Some(secret.to_string()),
                })
            }
            Some(_) => None,
        }
    }

    pub fn camera_id(&self) -> Uuid {
        match self {
            Self::Live(camera_id) | Self::Ingest { camera_id, .. } => *camera_id,
        }
    }
}

fn camera_id(value: &str) -> Option<Uuid> {
    if value.len() != UUID_LENGTH
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte) || byte == b'-')
    {
        return None;
    }
    Uuid::parse_str(value).ok()
}

impl fmt::Debug for MediaPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Live(camera_id) => formatter.debug_tuple("Live").field(camera_id).finish(),
            Self::Ingest { camera_id, secret } => formatter
                .debug_struct("Ingest")
                .field("camera_id", camera_id)
                .field("secret", &secret.as_ref().map(|_| "[redacted]"))
                .finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789-_AbCdE";

    fn id() -> Uuid {
        Uuid::now_v7()
    }

    #[test]
    fn parses_the_live_path() {
        let id = id();

        assert_eq!(MediaPath::parse(&format!("cam/{id}")), Some(MediaPath::Live(id)));
    }

    #[test]
    fn parses_the_ingest_path_in_both_forms() {
        let id = id();

        assert_eq!(
            MediaPath::parse(&format!("in/{id}")),
            Some(MediaPath::Ingest {
                camera_id: id,
                secret: None
            })
        );
        assert_eq!(
            MediaPath::parse(&format!("in/{id}/{SECRET}")),
            Some(MediaPath::Ingest {
                camera_id: id,
                secret: Some(SECRET.to_string())
            })
        );
    }

    #[test]
    fn refuses_a_suffix_shorter_or_longer_than_the_secret() {
        let id = id();

        assert_eq!(SECRET.len(), 43);
        assert_eq!(MediaPath::parse(&format!("in/{id}/{}", &SECRET[..42])), None);
        assert_eq!(MediaPath::parse(&format!("in/{id}/{SECRET}A")), None);
        assert_eq!(MediaPath::parse(&format!("in/{id}/")), None);
        assert_eq!(MediaPath::parse(&format!("in/{id}/{SECRET}/x")), None);
    }

    #[test]
    fn refuses_anything_else() {
        let id = id();

        for path in [
            String::new(),
            format!("cam/{id}/x"),
            format!("cam/{}", id.to_string().to_uppercase()),
            format!("cam/{}", id.simple()),
            format!("live/{id}"),
            format!("/cam/{id}"),
            format!("cam/{id}/{SECRET}"),
            "cam/../in".to_string(),
        ] {
            assert_eq!(MediaPath::parse(&path), None, "{path}");
        }
    }

    #[test]
    fn debug_hides_the_secret() {
        let path = MediaPath::parse(&format!("in/{}/{SECRET}", id())).unwrap();

        assert!(!format!("{path:?}").contains(SECRET));
        assert!(format!("{path:?}").contains("[redacted]"));
    }
}
