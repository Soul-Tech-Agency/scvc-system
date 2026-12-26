use std::io::Cursor;
use std::sync::Arc;

use bytes::Bytes;
use futures_util::StreamExt;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use sha2::{Digest, Sha256};
use shared_kernel::print_image::{ImagePurpose, PrintFormat, PrintImage, StoredImage, print_image};
use shared_kernel::storage::{FileStorage, InMemoryFileStorage};
use uuid::Uuid;

use super::draw::DocumentImages;
use super::image_keys;
use crate::application::ports::company_logo_source::{CompanyLogo, FoundLogo};
use crate::application::ports::fakes::company_logo_source::FakeCompanyLogoSource;
use crate::application::repositories::fakes::image_repository::FakeImageRepository;
use crate::enterprise::entities::template_image::{ImageName, TemplateImage};
use crate::enterprise::value_objects::page_images::PageImage;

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

/// A photo-like picture: a gradient with noise, `shade` making each one different.
pub fn picture(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let mut seed = u32::from(shade) + 1;
    let pixels = RgbImage::from_fn(width, height, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 27) as u8;
        let across = (x * 160 / width) as u8;
        let down = (y * 160 / height) as u8;
        Rgb([across + noise, down + noise, shade / 2 + noise])
    });
    let mut jpeg = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(pixels)
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    jpeg.into_inner()
}

/// A picture kept as PNG for its transparency, `shade` making each one different.
pub fn see_through(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let pixels = RgbaImage::from_fn(width, height, |x, y| {
        let (across, down) = ((x * 255 / width) as u8, (y * 255 / height) as u8);
        Rgba([across, down, shade * 20, across.max(down)])
    });
    let mut png = Cursor::new(Vec::new());
    pixels.write_to(&mut png, ImageFormat::Png).unwrap();
    png.into_inner()
}

pub async fn printed(width: u32, height: u32, purpose: ImagePurpose) -> PrintImage {
    let file = picture(width, height, 40).into();
    print_image(file, purpose).await.unwrap()
}

/// The print file and the preview of the same image, as the engine takes them.
pub fn pages_of(image: &PrintImage) -> [PageImage; 2] {
    let (format, print, preview) = (image.format(), image.print(), image.preview());
    let hash = Sha256::digest(print.bytes());
    [
        StoredImage::print(format, print.bytes().clone(), &hash),
        StoredImage::preview(format, preview.bytes().clone()),
    ]
    .map(|file| PageImage {
        width_px: print.width(),
        height_px: print.height(),
        file: file.unwrap(),
    })
}

pub fn company_logo(image: &PrintImage) -> FoundLogo {
    let print = image.print();
    FoundLogo::Found(CompanyLogo {
        format: image.format(),
        width_px: print.width(),
        height_px: print.height(),
        sha256: Sha256::digest(print.bytes()).to_vec(),
        file: print.bytes().clone(),
    })
}

/// The images of the companies, with their files.
#[derive(Default)]
pub struct Library {
    pub images: Arc<FakeImageRepository>,
    pub logos: Arc<FakeCompanyLogoSource>,
    pub storage: Arc<InMemoryFileStorage>,
}

impl Library {
    pub fn document_images(&self) -> DocumentImages {
        DocumentImages::new(
            self.images.clone(),
            self.logos.clone(),
            self.storage.clone(),
        )
    }

    pub async fn put(&self, key: &str, content: Bytes) {
        let body = futures_util::stream::once(async move { Ok(content) });
        self.storage.put(key, body.boxed()).await.unwrap();
    }

    pub async fn add(&self, company_id: Uuid, id: u128, purpose: ImagePurpose) -> TemplateImage {
        let made = printed(90, 60, purpose).await;
        let print = made.print();
        let image = TemplateImage {
            id: Uuid::from_u128(id),
            purpose,
            format: made.format(),
            width_px: print.width(),
            height_px: print.height(),
            size_bytes: print.bytes().len(),
            sha256: Sha256::digest(print.bytes()).to_vec(),
            ..sample(company_id, "Fachada")
        };
        let [key, preview] = image_keys(company_id, image.file_id);
        self.put(&key, print.bytes().clone()).await;
        self.put(&preview, made.preview().bytes().clone()).await;
        self.images.images.lock().unwrap().push(image.clone());
        image
    }
}
