use std::sync::LazyLock;

use typst::text::{Font, FontBook};
use typst::utils::LazyHash;

pub const FAMILY: &str = "DejaVu Sans";

const FACES: [&[u8]; 4] = [
    include_bytes!("fonts/DejaVuSans.ttf"),
    include_bytes!("fonts/DejaVuSans-Bold.ttf"),
    include_bytes!("fonts/DejaVuSans-Oblique.ttf"),
    include_bytes!("fonts/DejaVuSans-BoldOblique.ttf"),
];

const DOCUMENT_FACES: [&[u8]; 12] = [
    FACES[0],
    FACES[1],
    FACES[2],
    FACES[3],
    include_bytes!("fonts/LiberationSans-Regular.ttf"),
    include_bytes!("fonts/LiberationSans-Bold.ttf"),
    include_bytes!("fonts/LiberationSans-Italic.ttf"),
    include_bytes!("fonts/LiberationSans-BoldItalic.ttf"),
    include_bytes!("fonts/LiberationSerif-Regular.ttf"),
    include_bytes!("fonts/LiberationSerif-Bold.ttf"),
    include_bytes!("fonts/LiberationSerif-Italic.ttf"),
    include_bytes!("fonts/LiberationSerif-BoldItalic.ttf"),
];

pub const NOTICE: &str = include_str!("fonts/NOTICE");
pub const LIBERATION_NOTICE: &str = include_str!("fonts/LIBERATION-NOTICE");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSet {
    DejaVuSans,
    Documents,
}

impl FontSet {
    pub(super) fn fonts(self) -> &'static Fonts {
        match self {
            FontSet::DejaVuSans => &FONTS,
            FontSet::Documents => &DOCUMENT_FONTS,
        }
    }
}

pub(super) struct Fonts {
    pub(super) faces: Vec<Font>,
    pub(super) book: LazyHash<FontBook>,
}

pub(super) static FONTS: LazyLock<Fonts> = LazyLock::new(|| load(&FACES));
static DOCUMENT_FONTS: LazyLock<Fonts> = LazyLock::new(|| load(&DOCUMENT_FACES));

fn load(files: &[&'static [u8]]) -> Fonts {
    let faces: Vec<Font> = files
        .iter()
        .filter_map(|data| Font::new(typst::foundations::Bytes::new(*data), 0))
        .collect();
    let book = LazyHash::new(FontBook::from_fonts(&faces));
    Fonts { faces, book }
}

pub fn first_uncovered(text: &str) -> Option<usize> {
    let faces = &FONTS.faces;
    text.chars().position(|character| {
        faces.len() != FACES.len()
            || !faces
                .iter()
                .all(|face| face.info().coverage.contains(character as u32))
    })
}

pub fn covers(text: &str) -> bool {
    first_uncovered(text).is_none()
}
