use uuid::Uuid;

use super::document_definition::{Align, Inline};
use super::variable_key::VariableKey;

macro_rules! closed_set {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text),+
                }
            }

            pub fn parse(value: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.as_str() == value)
            }
        }
    };
}

closed_set!(StylePreset {
    Classico => "classico",
    Moderno => "moderno",
    Campo => "campo",
    Formal => "formal",
});

closed_set!(DocumentFont {
    DejavuSans => "dejavu_sans",
    LiberationSans => "liberation_sans",
    LiberationSerif => "liberation_serif",
});

closed_set!(SectionLook {
    Plain => "plain",
    Ruled => "ruled",
    Boxed => "boxed",
});

closed_set!(Spacing {
    Compact => "compact",
    Normal => "normal",
    Wide => "wide",
});

closed_set!(TableLook {
    Lines => "lines",
    Grid => "grid",
    Bands => "bands",
});

closed_set!(FooterCompanyItem {
    Name => "name",
    Document => "document",
    StateRegistration => "state_registration",
    Address => "address",
});

impl FooterCompanyItem {
    pub fn variable(self) -> VariableKey {
        match self {
            FooterCompanyItem::Name => VariableKey::CompanyName,
            FooterCompanyItem::Document => VariableKey::CompanyDocument,
            FooterCompanyItem::StateRegistration => VariableKey::CompanyStateRegistration,
            FooterCompanyItem::Address => VariableKey::CompanyAddress,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccentColor([u8; 3]);

impl AccentColor {
    pub const TEXT: AccentColor = AccentColor([17, 17, 17]);

    pub fn parse(value: &str) -> Option<Self> {
        let digits = value.strip_prefix('#')?;
        let upper_hex = digits
            .bytes()
            .all(|digit| matches!(digit, b'0'..=b'9' | b'A'..=b'F'));
        if digits.len() != 6 || !upper_hex {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        Some(AccentColor([channel(0)?, channel(2)?, channel(4)?]))
    }

    pub fn hex(self) -> String {
        let [red, green, blue] = self.0;
        format!("#{red:02X}{green:02X}{blue:02X}")
    }

    pub fn contrast_on_white(self) -> f64 {
        let [red, green, blue] = self.0.map(|channel| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        1.05 / (0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentStyle {
    pub preset: StylePreset,
    pub accent: AccentColor,
    pub font: DocumentFont,
    pub section: SectionLook,
    pub spacing: Spacing,
}

impl StylePreset {
    pub fn style(self) -> DocumentStyle {
        let (accent, font, section, spacing) = match self {
            StylePreset::Classico => return DocumentStyle::CLASSICO,
            StylePreset::Moderno => (
                AccentColor([31, 78, 140]),
                DocumentFont::LiberationSans,
                SectionLook::Ruled,
                Spacing::Normal,
            ),
            StylePreset::Campo => (
                AccentColor([31, 107, 58]),
                DocumentFont::DejavuSans,
                SectionLook::Boxed,
                Spacing::Normal,
            ),
            StylePreset::Formal => (
                AccentColor([122, 31, 53]),
                DocumentFont::LiberationSerif,
                SectionLook::Ruled,
                Spacing::Wide,
            ),
        };
        DocumentStyle {
            preset: self,
            accent,
            font,
            section,
            spacing,
        }
    }

    pub fn table_look(self) -> TableLook {
        match self {
            StylePreset::Classico => TableLook::Lines,
            StylePreset::Moderno | StylePreset::Campo => TableLook::Bands,
            StylePreset::Formal => TableLook::Grid,
        }
    }
}

impl DocumentStyle {
    pub const CLASSICO: DocumentStyle = DocumentStyle {
        preset: StylePreset::Classico,
        accent: AccentColor::TEXT,
        font: DocumentFont::DejavuSans,
        section: SectionLook::Plain,
        spacing: Spacing::Normal,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderLogo {
    Company,
    Template(Option<Uuid>),
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentHeader {
    pub logo: HeaderLogo,
    pub title: String,
    pub subtitle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentFooter {
    pub company: Vec<FooterCompanyItem>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentDesign {
    pub style: DocumentStyle,
    pub header: Option<DocumentHeader>,
    pub footer: Option<DocumentFooter>,
}

impl DocumentDesign {
    pub const CLASSICO: DocumentDesign = DocumentDesign {
        style: DocumentStyle::CLASSICO,
        header: None,
        footer: None,
    };

    pub fn chars(&self) -> usize {
        let header = self
            .header
            .iter()
            .flat_map(|header| [Some(&header.title), header.subtitle.as_ref()]);
        let footer = self.footer.iter().map(|footer| footer.text.as_ref());
        header
            .chain(footer)
            .flatten()
            .map(|text| text.chars().count())
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBlock {
    pub image_id: Uuid,
    pub width_mm: u32,
    pub align: Align,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableColumn {
    pub width: u32,
    pub align: Align,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableBlock {
    pub look: TableLook,
    pub header_row: bool,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

impl TableBlock {
    pub fn cells(&self) -> usize {
        self.rows.iter().map(Vec::len).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_is_six_upper_case_hex_digits_after_a_hash() {
        for accepted in ["#1F6B3A", "#000000", "#FFFFFF"] {
            assert_eq!(AccentColor::parse(accepted).unwrap().hex(), accepted);
        }
        for refused in [
            "1F6B3A", "#1f6b3a", "#1F6B3", "#1F6B3A0", "#1F6B3G", "#ÇÇÇ", "",
        ] {
            assert_eq!(AccentColor::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn the_contrast_follows_the_wcag_formula() {
        let contrast = |color: &str| AccentColor::parse(color).unwrap().contrast_on_white();
        assert!((contrast("#000000") - 21.0).abs() < 0.001);
        assert!((contrast("#FFFFFF") - 1.0).abs() < 0.001);
        assert!(contrast("#767676") >= 4.5);
        assert!(contrast("#777777") < 4.5);
    }

    #[test]
    fn the_four_ready_made_styles_are_the_ones_of_the_screen() {
        let styles: Vec<_> = StylePreset::ALL
            .iter()
            .map(|preset| {
                let style = preset.style();
                assert_eq!(style.preset, *preset);
                assert!(style.accent.contrast_on_white() >= 4.5);
                (
                    preset.as_str(),
                    style.accent.hex(),
                    style.font.as_str(),
                    style.section.as_str(),
                    preset.table_look().as_str(),
                    style.spacing.as_str(),
                )
            })
            .collect();
        let expected = [
            (
                "classico",
                "#111111",
                "dejavu_sans",
                "plain",
                "lines",
                "normal",
            ),
            (
                "moderno",
                "#1F4E8C",
                "liberation_sans",
                "ruled",
                "bands",
                "normal",
            ),
            (
                "campo",
                "#1F6B3A",
                "dejavu_sans",
                "boxed",
                "bands",
                "normal",
            ),
            (
                "formal",
                "#7A1F35",
                "liberation_serif",
                "ruled",
                "grid",
                "wide",
            ),
        ];
        assert_eq!(
            styles,
            expected.map(|(preset, accent, font, section, look, spacing)| {
                (preset, accent.to_string(), font, section, look, spacing)
            })
        );
    }

    #[test]
    fn classico_uses_the_text_color_of_the_first_layout() {
        assert_eq!(DocumentStyle::CLASSICO.accent.hex(), "#111111");
    }
}
