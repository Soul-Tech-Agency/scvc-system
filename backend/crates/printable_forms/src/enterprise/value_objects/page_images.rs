use shared_kernel::print_image::StoredImage;
use uuid::Uuid;

/// An image ready to be drawn, with the pixels of its print file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageImage {
    pub width_px: u32,
    pub height_px: u32,
    pub file: StoredImage,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum PageLogo {
    /// Nobody looked for it: a header with a logo doesn't render.
    #[default]
    NotLoaded,
    /// The company has none, or the template's isn't chosen yet: the header prints without a logo.
    Empty,
    Printed(PageImage),
}

/// The files a designed document draws. An image that isn't here fails the render, so no document
/// comes out with a hole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageImages {
    pub logo: PageLogo,
    pub company_logo_sha256: Option<Vec<u8>>,
    pub body: Vec<(Uuid, PageImage)>,
}

impl PageImages {
    fn printed_logo(&self) -> Option<&PageImage> {
        match &self.logo {
            PageLogo::Printed(image) => Some(image),
            PageLogo::NotLoaded | PageLogo::Empty => None,
        }
    }

    /// In the order of the positions `find` answers; the logo is the first.
    pub fn files(&self) -> Vec<StoredImage> {
        self.printed_logo()
            .into_iter()
            .chain(self.body.iter().map(|(_, image)| image))
            .map(|image| image.file.clone())
            .collect()
    }

    pub fn find(&self, id: Uuid) -> Option<(usize, &PageImage)> {
        let logo = usize::from(self.printed_logo().is_some());
        self.body
            .iter()
            .enumerate()
            .find(|(_, (image, _))| *image == id)
            .map(|(index, (_, image))| (index + logo, image))
    }
}
