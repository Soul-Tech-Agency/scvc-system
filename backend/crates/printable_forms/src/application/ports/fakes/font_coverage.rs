use crate::application::ports::font_coverage::FontCoverage;

#[derive(Debug, Clone, Default)]
pub struct FakeFontCoverage {
    missing: Vec<char>,
}

impl FakeFontCoverage {
    pub fn missing(characters: &[char]) -> Self {
        FakeFontCoverage {
            missing: characters.to_vec(),
        }
    }
}

impl FontCoverage for FakeFontCoverage {
    fn covers(&self, text: &str) -> Option<usize> {
        text.chars()
            .position(|character| self.missing.contains(&character))
    }
}
