use crate::application::ports::font_coverage::FontCoverage;

#[derive(Debug, Clone, Copy, Default)]
pub struct TypesetFontCoverage;

impl FontCoverage for TypesetFontCoverage {
    fn covers(&self, text: &str) -> Option<usize> {
        shared_kernel::typeset::first_uncovered(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_fonts_draw_portuguese_and_refuse_a_cjk_character_at_its_index() {
        assert_eq!(
            TypesetFontCoverage.covers("Ação, coração e pão: R$ 1.234,56 — Nº 1º"),
            None
        );
        assert_eq!(TypesetFontCoverage.covers("ok 漢"), Some(3));
    }
}
