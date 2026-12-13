use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::logo_media_type::LogoMediaType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyLogo {
    company_id: Uuid,
    media_type: LogoMediaType,
    width_px: u32,
    height_px: u32,
    updated_at: DateTime<Utc>,
}

pub struct CompanyLogoRecord {
    pub company_id: Uuid,
    pub media_type: LogoMediaType,
    pub width_px: u32,
    pub height_px: u32,
    pub updated_at: DateTime<Utc>,
}

impl CompanyLogo {
    pub fn restore(record: CompanyLogoRecord) -> Result<Self, DomainError> {
        if record.width_px == 0 || record.height_px == 0 {
            return Err(DomainError::Invalid {
                field: "file",
                message: "Não foi possível ler esta imagem.".to_string(),
            });
        }
        Ok(Self {
            company_id: record.company_id,
            media_type: record.media_type,
            width_px: record.width_px,
            height_px: record.height_px,
            updated_at: record.updated_at,
        })
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn media_type(&self) -> LogoMediaType {
        self.media_type
    }

    pub fn width_px(&self) -> u32 {
        self.width_px
    }

    pub fn height_px(&self) -> u32 {
        self.height_px
    }

    pub fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(width_px: u32, height_px: u32) -> CompanyLogoRecord {
        CompanyLogoRecord {
            company_id: Uuid::now_v7(),
            media_type: LogoMediaType::Png,
            width_px,
            height_px,
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn restores_a_logo_with_its_size_in_pixels() {
        let logo = CompanyLogo::restore(record(600, 200)).unwrap();

        assert_eq!(logo.media_type(), LogoMediaType::Png);
        assert_eq!((logo.width_px(), logo.height_px()), (600, 200));
    }

    #[test]
    fn a_logo_without_width_or_height_is_refused() {
        for (width_px, height_px) in [(0, 10), (10, 0), (0, 0)] {
            assert!(CompanyLogo::restore(record(width_px, height_px)).is_err());
        }
    }
}
