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

pub const NOTICE: &str = include_str!("fonts/NOTICE");

pub(super) struct Fonts {
    pub(super) faces: Vec<Font>,
    pub(super) book: LazyHash<FontBook>,
}

pub(super) static FONTS: LazyLock<Fonts> = LazyLock::new(|| {
    let faces: Vec<Font> = FACES
        .iter()
        .filter_map(|data| Font::new(typst::foundations::Bytes::new(*data), 0))
        .collect();
    let book = LazyHash::new(FontBook::from_fonts(&faces));
    Fonts { faces, book }
});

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
