use shared_kernel::print_image::{ImagePurpose, PrintFormat};
use uuid::Uuid;

use crate::enterprise::entities::template_image::{ImageName, TemplateImage};

pub fn sample(company_id: Uuid, name: &str) -> TemplateImage {
    TemplateImage {
        id: Uuid::now_v7(),
        company_id,
        file_id: Uuid::now_v7(),
        name: ImageName::new(name).unwrap(),
        purpose: ImagePurpose::Image,
        format: PrintFormat::Jpeg,
        width_px: 1_600,
        height_px: 900,
        size_bytes: 1_234,
        sha256: vec![7; 32],
        uploaded_by: Uuid::from_u128(0xA0),
        uploaded_at: shared_kernel::now(),
    }
}
