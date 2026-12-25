use shared_kernel::value_objects::MONEY_CAP_CENTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountRange {
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountRangeWithDefault {
    pub min: u32,
    pub max: u32,
    pub default: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberLimits {
    pub max_decimals: u32,
    pub default_decimals: u32,
    pub min: i64,
    pub max: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderWeights {
    pub char: u64,
    pub line_break: u64,
    pub block: u64,
    pub list_item: u64,
    pub signature_line: u64,
    pub blank: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderBudget {
    pub weighted_chars: u64,
    pub weights: RenderWeights,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentLimits {
    pub chars: usize,
    pub chips: usize,
    pub body_blocks: usize,
    pub pages: u32,
    pub page_breaks: usize,
    pub free_fields: usize,
    pub free_field_label: usize,
    pub short_text_max_chars: CountRangeWithDefault,
    pub long_text_max_chars: CountRangeWithDefault,
    pub number: NumberLimits,
    pub money_max_cents: i64,
    pub signature_lines: CountRange,
    pub signature_label: usize,
    pub signature_caption: usize,
    pub long_text_line_feeds: usize,
    pub render_budget: RenderBudget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesignedWeights {
    pub table_cell: u64,
    pub image: u64,
    pub header: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesignedLimits {
    pub header_title: usize,
    pub header_subtitle: usize,
    pub footer_text: usize,
    pub images: usize,
    pub image_width_mm: CountRange,
    pub table_columns: usize,
    pub table_rows: usize,
    pub table_cells: usize,
    pub document_cells: usize,
    pub pages: u32,
    pub page_breaks: usize,
    pub render_budget: RenderBudget,
    pub weights: DesignedWeights,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lengths {
    pub name: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateLimits {
    pub lengths: Lengths,
    pub document: DocumentLimits,
    pub designed: DesignedLimits,
}

impl TemplateLimits {
    pub const CURRENT: TemplateLimits = TemplateLimits {
        lengths: Lengths { name: 60 },
        document: DocumentLimits {
            chars: 50_000,
            chips: 300,
            body_blocks: 1_000,
            pages: 10,
            page_breaks: 9,
            free_fields: 30,
            free_field_label: 40,
            short_text_max_chars: CountRangeWithDefault {
                min: 1,
                max: 200,
                default: 60,
            },
            long_text_max_chars: CountRangeWithDefault {
                min: 1,
                max: 1_000,
                default: 1_000,
            },
            number: NumberLimits {
                max_decimals: 3,
                default_decimals: 2,
                min: 0,
                max: 100_000_000_000,
            },
            money_max_cents: MONEY_CAP_CENTS,
            signature_lines: CountRange { min: 1, max: 4 },
            signature_label: 40,
            signature_caption: 60,
            long_text_line_feeds: 50,
            render_budget: RenderBudget {
                weighted_chars: 60_000,
                weights: RenderWeights {
                    char: 1,
                    line_break: 40,
                    block: 80,
                    list_item: 80,
                    signature_line: 200,
                    blank: 12,
                },
            },
        },
        designed: DesignedLimits {
            header_title: 60,
            header_subtitle: 120,
            footer_text: 120,
            images: 10,
            image_width_mm: CountRange { min: 10, max: 160 },
            table_columns: 6,
            table_rows: 60,
            table_cells: 200,
            document_cells: 400,
            pages: 10,
            page_breaks: 9,
            render_budget: RenderBudget {
                weighted_chars: 60_000,
                weights: RenderWeights {
                    char: 1,
                    line_break: 40,
                    block: 80,
                    list_item: 80,
                    signature_line: 200,
                    blank: 12,
                },
            },
            weights: DesignedWeights {
                table_cell: 60,
                image: 500,
                header: 200,
            },
        },
    };
}

pub fn pt_br_count(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_limits_are_the_initial_values_of_the_adr() {
        let limits = TemplateLimits::CURRENT.document;
        assert_eq!(
            (
                limits.chars,
                limits.chips,
                limits.body_blocks,
                limits.pages,
                limits.free_fields,
                limits.free_field_label,
            ),
            (50_000, 300, 1_000, 10, 30, 40)
        );
        assert_eq!(
            (
                limits.signature_lines,
                limits.signature_label,
                limits.signature_caption
            ),
            (CountRange { min: 1, max: 4 }, 40, 60)
        );
        assert_eq!(limits.long_text_line_feeds, 50);
        assert_eq!(limits.money_max_cents, 10_000_000_000_000);
        assert_eq!(limits.number.max, 100_000_000_000);
    }

    #[test]
    fn more_than_nine_page_breaks_is_more_than_ten_pages() {
        let limits = TemplateLimits::CURRENT.document;
        assert_eq!(limits.page_breaks + 1, limits.pages as usize);
    }

    #[test]
    fn the_render_budget_is_sixty_thousand_weighted_characters() {
        assert_eq!(
            TemplateLimits::CURRENT.document.render_budget,
            RenderBudget {
                weighted_chars: 60_000,
                weights: RenderWeights {
                    char: 1,
                    line_break: 40,
                    block: 80,
                    list_item: 80,
                    signature_line: 200,
                    blank: 12,
                },
            }
        );
    }

    #[test]
    fn free_field_settings_have_the_editor_defaults_inside_their_ranges() {
        let limits = TemplateLimits::CURRENT.document;
        for range in [limits.short_text_max_chars, limits.long_text_max_chars] {
            assert!((range.min..=range.max).contains(&range.default));
        }
        assert_eq!(
            (
                limits.short_text_max_chars.max,
                limits.long_text_max_chars.max
            ),
            (200, 1_000)
        );
        assert!(limits.number.default_decimals <= limits.number.max_decimals);
    }

    #[test]
    fn the_designed_limits_are_the_initial_values_of_the_adr() {
        assert_eq!(
            TemplateLimits::CURRENT.designed,
            DesignedLimits {
                header_title: 60,
                header_subtitle: 120,
                footer_text: 120,
                images: 10,
                image_width_mm: CountRange { min: 10, max: 160 },
                table_columns: 6,
                table_rows: 60,
                table_cells: 200,
                document_cells: 400,
                pages: 10,
                page_breaks: 9,
                render_budget: RenderBudget {
                    weighted_chars: 60_000,
                    weights: RenderWeights {
                        char: 1,
                        line_break: 40,
                        block: 80,
                        list_item: 80,
                        signature_line: 200,
                        blank: 12,
                    },
                },
                weights: DesignedWeights {
                    table_cell: 60,
                    image: 500,
                    header: 200,
                },
            }
        );
    }

    #[test]
    fn formats_counts_with_pt_br_thousands() {
        assert_eq!(pt_br_count(40), "40");
        assert_eq!(pt_br_count(1_000), "1.000");
        assert_eq!(pt_br_count(50_000), "50.000");
        assert_eq!(pt_br_count(100_000_000_000), "100.000.000.000");
    }
}
