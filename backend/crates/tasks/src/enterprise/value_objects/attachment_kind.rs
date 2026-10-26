use shared_kernel::DomainError;
use shared_kernel::storage::MediaKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    Photo,
    Video,
}

text_enum!(AttachmentKind, "kind", "Escolha uma foto ou um vídeo.", {
    Photo => "photo",
    Video => "video",
});

impl AttachmentKind {
    pub fn limit(self) -> usize {
        match self {
            AttachmentKind::Photo => 10,
            AttachmentKind::Video => 3,
        }
    }

    pub fn limit_reached(self) -> DomainError {
        DomainError::Rule {
            code: "attachment_limit",
            message: match self {
                AttachmentKind::Photo => "Esta observação já tem 10 fotos.",
                AttachmentKind::Video => "Esta observação já tem 3 vídeos.",
            }
            .to_string(),
        }
    }
}

impl From<MediaKind> for AttachmentKind {
    fn from(kind: MediaKind) -> Self {
        match kind {
            MediaKind::Photo => AttachmentKind::Photo,
            MediaKind::Video => AttachmentKind::Video,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_stored_text() {
        for kind in AttachmentKind::ALL {
            assert_eq!(kind.as_str().parse::<AttachmentKind>().unwrap(), *kind);
        }
    }

    #[test]
    fn an_observation_takes_ten_photos_and_three_videos() {
        assert_eq!(AttachmentKind::Photo.limit(), 10);
        assert_eq!(AttachmentKind::Video.limit(), 3);
    }

    #[test]
    fn the_limit_says_which_kind_is_full() {
        for (kind, message) in [
            (AttachmentKind::Photo, "Esta observação já tem 10 fotos."),
            (AttachmentKind::Video, "Esta observação já tem 3 vídeos."),
        ] {
            assert!(matches!(
                kind.limit_reached(),
                DomainError::Rule { code: "attachment_limit", message: found } if found == message
            ));
        }
    }
}
