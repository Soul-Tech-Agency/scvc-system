use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use uuid::Uuid;

use super::template::NAME_UNPRINTABLE;
use crate::enterprise::services::document_validation::unprintable_offset;
use crate::enterprise::value_objects::template_limits::{TemplateLimits, pt_br_count};

pub const MAX_IMAGES: i64 = 200;
pub const NAME_MISSING: &str = "Informe o nome da imagem.";

pub fn limit_reached() -> DomainError {
    DomainError::Invalid {
        field: "file",
        message: format!(
            "A companhia já tem o máximo de {MAX_IMAGES} imagens de modelos. \
             Use uma das já enviadas ou exclua uma que nenhum modelo usa."
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageName(String);

impl ImageName {
    pub fn new(raw: &str) -> Result<Self, DomainError> {
        let value = raw.trim();
        let max = TemplateLimits::CURRENT.lengths.name;
        let message = if value.is_empty() {
            NAME_MISSING.to_string()
        } else if value.chars().count() > max {
            format!(
                "O nome pode ter no máximo {} caracteres.",
                pt_br_count(max as u64)
            )
        } else if unprintable_offset(value, &|_| None).is_some() {
            NAME_UNPRINTABLE.to_string()
        } else {
            return Ok(Self(value.to_string()));
        };
        Err(DomainError::Invalid {
            field: "name",
            message,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateImage {
    pub id: Uuid,
    pub company_id: Uuid,
    pub file_id: Uuid,
    pub name: ImageName,
    pub purpose: ImagePurpose,
    pub format: PrintFormat,
    pub width_px: u32,
    pub height_px: u32,
    pub size_bytes: usize,
    pub sha256: Vec<u8>,
    pub uploaded_by: Uuid,
    pub uploaded_at: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(raw: &str) -> String {
        match ImageName::new(raw) {
            Err(DomainError::Invalid {
                field: "name",
                message,
            }) => message,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_name_is_trimmed_and_has_1_to_60_printable_characters() {
        assert_eq!(ImageName::new("  Fachada ").unwrap().as_str(), "Fachada");
        assert!(ImageName::new(&"á".repeat(60)).is_ok());
        assert_eq!(refusal("  "), "Informe o nome da imagem.");
        assert_eq!(
            refusal(&"á".repeat(61)),
            "O nome pode ter no máximo 60 caracteres."
        );
        for name in ["Facha\u{202E}da", "Facha\u{200B}da", "Facha\nda"] {
            assert_eq!(
                refusal(name),
                "O nome tem caracteres que não podem ser usados."
            );
        }
    }
}
