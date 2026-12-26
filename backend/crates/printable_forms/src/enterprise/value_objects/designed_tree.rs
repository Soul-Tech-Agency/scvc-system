use super::document_definition::Align;
use super::document_design::{
    DocumentDesign, DocumentHeader, DocumentStyle, ImageBlock, TableColumn, TableLook,
};
use super::layout_revision::LayoutRevision;
use super::page_images::PageImages;
use super::render_tree::{
    Bounded, CutReason, RenderBlock, RenderSignature, RenderTree, Run, block_weight, cut_block,
    runs_weight, signatures_weight,
};
use super::template_limits::{DesignedLimits, RenderWeights, TemplateLimits};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesignedBlock {
    Text(RenderBlock),
    Image(ImageBlock),
    Table(DesignedTable),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignedTable {
    pub look: TableLook,
    pub header_row: bool,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Vec<Vec<Run>>>,
    pub widest: Vec<WidestValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidestValue {
    pub path: String,
    pub column: usize,
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub refused: bool,
}

fn is_blank(runs: &[Run]) -> bool {
    runs.iter().all(|run| match run {
        Run::Text { text, .. } => text.trim().is_empty(),
        Run::Blank { .. } => false,
        Run::Break => true,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignedTree {
    style: DocumentStyle,
    header: Option<DocumentHeader>,
    blocks: Vec<DesignedBlock>,
    signatures: Option<Vec<RenderSignature>>,
    footer: Vec<Vec<Run>>,
    images: PageImages,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentTree {
    First(RenderTree),
    Designed(DesignedTree),
}

impl DocumentTree {
    pub fn revision(&self) -> LayoutRevision {
        match self {
            DocumentTree::First(_) => LayoutRevision::First,
            DocumentTree::Designed(_) => LayoutRevision::Designed,
        }
    }

    pub fn with_images(self, images: PageImages) -> Self {
        match self {
            DocumentTree::Designed(tree) => DocumentTree::Designed(DesignedTree { images, ..tree }),
            first => first,
        }
    }
}

fn row_weight(row: &[Vec<Run>], limits: &DesignedLimits) -> u64 {
    row.iter()
        .map(|cell| limits.weights.table_cell + runs_weight(cell, &limits.render_budget.weights))
        .sum()
}

impl DesignedBlock {
    fn weight(&self, limits: &DesignedLimits) -> u64 {
        match self {
            DesignedBlock::Text(block) => block_weight(block, &limits.render_budget.weights),
            DesignedBlock::Image(_) => limits.weights.image,
            DesignedBlock::Table(table) => {
                table.rows.iter().map(|row| row_weight(row, limits)).sum()
            }
        }
    }

    fn cut(self, mut remaining: u64, limits: &DesignedLimits) -> Option<Self> {
        let weights: &RenderWeights = &limits.render_budget.weights;
        match self {
            DesignedBlock::Text(block) => {
                cut_block(&block, &mut remaining, weights).map(DesignedBlock::Text)
            }
            DesignedBlock::Image(_) => None,
            DesignedBlock::Table(table) => {
                let rows: Vec<_> = table
                    .rows
                    .into_iter()
                    .take_while(|row| {
                        let left = remaining.checked_sub(row_weight(row, limits));
                        remaining = left.unwrap_or(0);
                        left.is_some()
                    })
                    .collect();
                (!rows.is_empty()).then_some(DesignedBlock::Table(DesignedTable { rows, ..table }))
            }
        }
    }
}

impl DesignedTree {
    pub fn bound(
        design: &DocumentDesign,
        blocks: Vec<DesignedBlock>,
        signatures: Option<Vec<RenderSignature>>,
    ) -> Bounded<DesignedTree> {
        let limits = &TemplateLimits::CURRENT.designed;
        let mut cut = None;
        let mut remaining = limits.render_budget.weighted_chars;
        if design.header.is_some() {
            remaining -= limits.weights.header;
        }

        let mut kept = Vec::with_capacity(blocks.len());
        let mut breaks = 0;
        let mut signatures = signatures;
        for block in blocks {
            if block == DesignedBlock::Text(RenderBlock::PageBreak) {
                if breaks == limits.page_breaks {
                    cut = Some(CutReason::PageBreaks);
                    signatures = None;
                    break;
                }
                breaks += 1;
            }
            match remaining.checked_sub(block.weight(limits)) {
                Some(left) => {
                    remaining = left;
                    kept.push(block);
                }
                None => {
                    kept.extend(block.cut(remaining, limits));
                    cut = Some(CutReason::RenderBudget);
                    signatures = None;
                    break;
                }
            }
        }
        let signed = signatures.as_deref().map_or(0, |lines| {
            signatures_weight(lines, &limits.render_budget.weights)
        });
        if signed > remaining {
            cut = Some(CutReason::RenderBudget);
            signatures = None;
        }

        Bounded::new(
            DesignedTree {
                style: design.style,
                header: design.header.clone(),
                blocks: kept,
                signatures,
                footer: Vec::new(),
                images: PageImages::default(),
            },
            cut,
        )
    }

    pub fn with_footer(self, footer: Vec<Vec<Run>>) -> Self {
        DesignedTree { footer, ..self }
    }

    pub fn header(&self) -> Option<&DocumentHeader> {
        self.header.as_ref()
    }

    pub fn footer(&self) -> &[Vec<Run>] {
        &self.footer
    }

    pub fn images(&self) -> &PageImages {
        &self.images
    }

    pub fn style(&self) -> &DocumentStyle {
        &self.style
    }

    pub fn blocks(&self) -> &[DesignedBlock] {
        &self.blocks
    }

    pub fn closing_start(&self) -> usize {
        let mut start = self.blocks.len();
        if self.signatures.is_none() {
            return start;
        }
        for (index, block) in self.blocks.iter().enumerate().rev() {
            match block {
                DesignedBlock::Text(RenderBlock::Paragraph {
                    align: Align::Right,
                    ..
                }) => start = index,
                DesignedBlock::Text(RenderBlock::Paragraph { runs, .. }) if is_blank(runs) => {
                    start = index;
                }
                _ => break,
            }
        }
        start
    }

    pub fn last_text(&self) -> Option<usize> {
        self.signatures.as_ref()?;
        let index = self.closing_start().checked_sub(1)?;
        matches!(
            self.blocks[index],
            DesignedBlock::Text(RenderBlock::Paragraph { .. } | RenderBlock::List { .. })
        )
        .then_some(index)
    }

    pub fn signatures(&self) -> Option<&[RenderSignature]> {
        self.signatures.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::services::fixtures::designed;
    use crate::enterprise::value_objects::document_definition::HeadingLevel;

    const BUDGET: usize = 60_000;

    fn text(characters: usize) -> Run {
        Run::Text {
            text: "ç".repeat(characters),
            bold: false,
            italic: false,
            underline: false,
            highlight: false,
        }
    }

    fn paragraph(characters: usize) -> DesignedBlock {
        DesignedBlock::Text(RenderBlock::Paragraph {
            align: Align::Left,
            runs: vec![text(characters)],
        })
    }

    fn table(rows: usize) -> DesignedBlock {
        DesignedBlock::Table(DesignedTable {
            look: TableLook::Lines,
            header_row: false,
            columns: Vec::new(),
            rows: vec![vec![vec![text(40)]; 2]; rows],
            widest: Vec::new(),
        })
    }

    fn bound(blocks: Vec<DesignedBlock>) -> Bounded<DesignedTree> {
        DesignedTree::bound(&DocumentDesign::CLASSICO, blocks, None)
    }

    #[test]
    fn text_is_whole_up_to_the_budget_and_cut_one_character_later() {
        assert_eq!(bound(vec![paragraph(BUDGET - 80)]).cut_reason(), None);
        let over = bound(vec![paragraph(BUDGET - 79)]);
        assert_eq!(over.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(over.tree().blocks(), [paragraph(BUDGET - 80)]);
    }

    #[test]
    fn cells_images_and_the_header_weigh_in_the_budget() {
        let room = |used: usize| paragraph(BUDGET - 80 - used);
        let with_header = DocumentDesign {
            header: designed().design.unwrap().header,
            ..DocumentDesign::CLASSICO
        };
        let image = DesignedBlock::Image(ImageBlock {
            image_id: uuid::Uuid::from_u128(11),
            width_mm: 60,
            align: Align::Center,
        });
        for (design, blocks, used) in [
            (DocumentDesign::CLASSICO, vec![table(3)], 3 * 2 * (60 + 40)),
            (DocumentDesign::CLASSICO, vec![image], 500),
            (with_header, Vec::new(), 200),
        ] {
            let reason = |last: DesignedBlock| {
                let blocks = blocks.iter().cloned().chain([last]).collect();
                DesignedTree::bound(&design, blocks, None).cut_reason()
            };
            assert_eq!(reason(room(used)), None);
            assert_eq!(reason(room(used - 1)), Some(CutReason::RenderBudget));
        }
    }

    #[test]
    fn a_table_over_the_budget_keeps_its_first_whole_rows() {
        let bounded = bound(vec![paragraph(BUDGET - 80 - 450), table(3)]);
        assert_eq!(bounded.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(bounded.tree().blocks()[1..], [table(2)]);
    }

    #[test]
    fn the_tenth_page_break_cuts_the_tree() {
        let page_break = || DesignedBlock::Text(RenderBlock::PageBreak);
        assert_eq!(
            bound((0..9).map(|_| page_break()).collect()).cut_reason(),
            None
        );
        let over = bound((0..10).map(|_| page_break()).collect());
        assert_eq!(over.cut_reason(), Some(CutReason::PageBreaks));
        assert_eq!(over.tree().blocks().len(), 9);
    }

    #[test]
    fn the_right_aligned_and_empty_paragraphs_before_the_signatures_are_the_closing() {
        let aligned = |align: Align, characters: usize| {
            DesignedBlock::Text(RenderBlock::Paragraph {
                align,
                runs: vec![text(characters)],
            })
        };
        let (left, right) = (aligned(Align::Left, 3), aligned(Align::Right, 3));
        let empty = aligned(Align::Left, 0);
        let lines = || {
            Some(vec![RenderSignature {
                label: vec![text(3)],
                caption: Vec::new(),
            }])
        };
        let start = |blocks: &[DesignedBlock], signatures| {
            let bounded =
                DesignedTree::bound(&DocumentDesign::CLASSICO, blocks.to_vec(), signatures);
            (bounded.tree().closing_start(), bounded.tree().last_text())
        };
        let dated = [&left, &empty, &right, &empty, &right, &empty].map(Clone::clone);
        assert_eq!(start(&dated, lines()), (1, Some(0)));
        assert_eq!(start(&dated, None), (dated.len(), None));
        let title = DesignedBlock::Text(RenderBlock::Heading {
            level: HeadingLevel::Title,
            align: Align::Left,
            runs: vec![text(3)],
        });
        for (body, expected) in [
            ([&right, &left], (2, Some(1))),
            ([&left, &empty], (1, Some(0))),
            ([&right, &empty], (0, None)),
            ([&title, &right], (1, None)),
        ] {
            assert_eq!(start(&body.map(Clone::clone), lines()), expected);
        }
    }

    #[test]
    fn signatures_that_pass_the_budget_are_left_out() {
        let lines = || {
            Some(vec![RenderSignature {
                label: vec![text(10)],
                caption: Vec::new(),
            }])
        };
        let bound = |characters: usize| {
            DesignedTree::bound(
                &DocumentDesign::CLASSICO,
                vec![paragraph(characters)],
                lines(),
            )
        };
        let whole = bound(BUDGET - 80 - 210);
        assert_eq!(whole.cut_reason(), None);
        assert!(whole.tree().signatures().is_some());
        let over = bound(BUDGET - 80 - 209);
        assert_eq!(over.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(over.tree().signatures(), None);
    }
}
