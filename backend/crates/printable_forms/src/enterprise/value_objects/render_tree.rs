use super::document_definition::{Align, HeadingLevel, ListStyle};
use super::template_limits::{DocumentLimits, RenderWeights};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    Text {
        text: String,
        bold: bool,
        italic: bool,
        underline: bool,
        highlight: bool,
    },
    Blank {
        bold: bool,
        italic: bool,
        underline: bool,
    },
    Break,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderBlock {
    Heading {
        level: HeadingLevel,
        align: Align,
        runs: Vec<Run>,
    },
    Paragraph {
        align: Align,
        runs: Vec<Run>,
    },
    List {
        style: ListStyle,
        align: Align,
        items: Vec<Vec<Run>>,
    },
    PageBreak,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderSignature {
    pub label: Vec<Run>,
    pub caption: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderTree {
    blocks: Vec<RenderBlock>,
    signatures: Option<Vec<RenderSignature>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutReason {
    RenderBudget,
    PageBreaks,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bounded {
    Whole(RenderTree),
    Cut { tree: RenderTree, reason: CutReason },
}

impl Bounded {
    pub fn tree(&self) -> &RenderTree {
        match self {
            Bounded::Whole(tree) | Bounded::Cut { tree, .. } => tree,
        }
    }

    pub fn cut_reason(&self) -> Option<CutReason> {
        match self {
            Bounded::Whole(_) => None,
            Bounded::Cut { reason, .. } => Some(*reason),
        }
    }
}

fn run_weight(run: &Run, weights: &RenderWeights) -> u64 {
    match run {
        Run::Text { text, .. } => text.chars().count() as u64 * weights.char,
        Run::Blank { .. } => weights.char,
        Run::Break => weights.line_break,
    }
}

fn runs_weight(runs: &[Run], weights: &RenderWeights) -> u64 {
    runs.iter().map(|run| run_weight(run, weights)).sum()
}

fn block_weight(block: &RenderBlock, weights: &RenderWeights) -> u64 {
    match block {
        RenderBlock::Heading { runs, .. } | RenderBlock::Paragraph { runs, .. } => {
            weights.block + runs_weight(runs, weights)
        }
        RenderBlock::List { items, .. } => {
            weights.block
                + items
                    .iter()
                    .map(|item| weights.list_item + runs_weight(item, weights))
                    .sum::<u64>()
        }
        RenderBlock::PageBreak => weights.block,
    }
}

fn signatures_weight(signatures: &[RenderSignature], weights: &RenderWeights) -> u64 {
    signatures
        .iter()
        .map(|line| {
            weights.signature_line
                + runs_weight(&line.label, weights)
                + runs_weight(&line.caption, weights)
        })
        .sum()
}

fn take_runs(runs: &[Run], remaining: &mut u64, weights: &RenderWeights) -> (Vec<Run>, bool) {
    let mut kept = Vec::new();
    for run in runs {
        let weight = run_weight(run, weights);
        if weight <= *remaining {
            *remaining -= weight;
            kept.push(run.clone());
            continue;
        }
        if let Run::Text {
            text,
            bold,
            italic,
            underline,
            highlight,
        } = run
        {
            let fit = (*remaining / weights.char.max(1)) as usize;
            if fit > 0 {
                kept.push(Run::Text {
                    text: text.chars().take(fit).collect(),
                    bold: *bold,
                    italic: *italic,
                    underline: *underline,
                    highlight: *highlight,
                });
            }
        }
        *remaining = 0;
        return (kept, true);
    }
    (kept, false)
}

fn cut_block(
    block: &RenderBlock,
    remaining: &mut u64,
    weights: &RenderWeights,
) -> Option<RenderBlock> {
    if *remaining < weights.block {
        *remaining = 0;
        return None;
    }
    *remaining -= weights.block;
    match block {
        RenderBlock::Heading { level, align, runs } => Some(RenderBlock::Heading {
            level: *level,
            align: *align,
            runs: take_runs(runs, remaining, weights).0,
        }),
        RenderBlock::Paragraph { align, runs } => Some(RenderBlock::Paragraph {
            align: *align,
            runs: take_runs(runs, remaining, weights).0,
        }),
        RenderBlock::List {
            style,
            align,
            items,
        } => {
            let mut kept = Vec::new();
            for item in items {
                if *remaining < weights.list_item {
                    break;
                }
                *remaining -= weights.list_item;
                let (runs, cut) = take_runs(item, remaining, weights);
                kept.push(runs);
                if cut {
                    break;
                }
            }
            (!kept.is_empty()).then_some(RenderBlock::List {
                style: *style,
                align: *align,
                items: kept,
            })
        }
        RenderBlock::PageBreak => Some(RenderBlock::PageBreak),
    }
}

impl RenderTree {
    pub fn bound(
        blocks: Vec<RenderBlock>,
        signatures: Option<Vec<RenderSignature>>,
        limits: &DocumentLimits,
    ) -> Bounded {
        let weights = &limits.render_budget.weights;
        let mut blocks = blocks;
        let mut signatures = signatures;
        let mut reason = None;

        let breaks: Vec<usize> = blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| matches!(block, RenderBlock::PageBreak))
            .map(|(index, _)| index)
            .collect();
        if let Some(cut_at) = breaks.get(limits.page_breaks) {
            blocks.truncate(*cut_at);
            signatures = None;
            reason = Some(CutReason::PageBreaks);
        }

        let budget = limits.render_budget.weighted_chars;
        let body: u64 = blocks
            .iter()
            .map(|block| block_weight(block, weights))
            .sum();
        let total = body
            + signatures
                .as_deref()
                .map_or(0, |lines| signatures_weight(lines, weights));
        if total > budget {
            let mut remaining = budget;
            let mut kept = Vec::new();
            for block in &blocks {
                let weight = block_weight(block, weights);
                if weight <= remaining {
                    remaining -= weight;
                    kept.push(block.clone());
                    continue;
                }
                kept.extend(cut_block(block, &mut remaining, weights));
                break;
            }
            let fits_signatures = kept.len() == blocks.len()
                && signatures
                    .as_deref()
                    .is_some_and(|lines| signatures_weight(lines, weights) <= remaining);
            if !fits_signatures {
                signatures = None;
            }
            blocks = kept;
            reason = reason.or(Some(CutReason::RenderBudget));
        }

        let tree = RenderTree { blocks, signatures };
        match reason {
            None => Bounded::Whole(tree),
            Some(reason) => Bounded::Cut { tree, reason },
        }
    }

    pub fn blocks(&self) -> &[RenderBlock] {
        &self.blocks
    }

    pub fn signatures(&self) -> Option<&[RenderSignature]> {
        self.signatures.as_deref()
    }

    pub fn weight(&self, weights: &RenderWeights) -> u64 {
        self.blocks
            .iter()
            .map(|block| block_weight(block, weights))
            .sum::<u64>()
            + self
                .signatures
                .as_deref()
                .map_or(0, |lines| signatures_weight(lines, weights))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::template_limits::TemplateLimits;

    const LIMITS: DocumentLimits = TemplateLimits::CURRENT.document;
    const WEIGHTS: RenderWeights = LIMITS.render_budget.weights;

    fn text(value: &str) -> Run {
        Run::Text {
            text: value.to_string(),
            bold: false,
            italic: false,
            underline: false,
            highlight: false,
        }
    }

    fn paragraph(runs: Vec<Run>) -> RenderBlock {
        RenderBlock::Paragraph {
            align: Align::Justify,
            runs,
        }
    }

    fn signature() -> RenderSignature {
        RenderSignature {
            label: vec![text("VENDEDOR")],
            caption: vec![Run::Blank {
                bold: false,
                italic: false,
                underline: false,
            }],
        }
    }

    #[test]
    fn weighs_each_character_break_block_list_item_and_signature_line() {
        let tree = RenderTree::bound(
            vec![
                paragraph(vec![text("ação"), Run::Break, text("x")]),
                RenderBlock::List {
                    style: ListStyle::Numbered,
                    align: Align::Left,
                    items: vec![vec![text("ab")], Vec::new()],
                },
                RenderBlock::PageBreak,
            ],
            Some(vec![signature()]),
            &LIMITS,
        );
        assert_eq!(tree.cut_reason(), None);
        assert_eq!(
            tree.tree().weight(&WEIGHTS),
            (80 + 4 + 40 + 1) + (80 + 80 + 2 + 80) + 80 + (200 + 8 + 1)
        );
    }

    #[test]
    fn a_tree_at_the_budget_is_whole() {
        let tree = RenderTree::bound(
            vec![paragraph(vec![text(&"a".repeat(59_920))])],
            None,
            &LIMITS,
        );
        assert!(matches!(tree, Bounded::Whole(_)));
    }

    #[test]
    fn a_tree_over_the_budget_is_cut_at_the_budget_without_its_signatures() {
        let tree = RenderTree::bound(
            vec![
                paragraph(vec![text(&"a".repeat(40_000))]),
                paragraph(vec![text(&"b".repeat(30_000))]),
                paragraph(vec![text("c")]),
            ],
            Some(vec![signature()]),
            &LIMITS,
        );
        assert_eq!(tree.cut_reason(), Some(CutReason::RenderBudget));
        let kept = tree.tree();
        assert_eq!(kept.blocks().len(), 2);
        assert_eq!(kept.signatures(), None);
        assert_eq!(kept.weight(&WEIGHTS), LIMITS.render_budget.weighted_chars);
    }

    #[test]
    fn signatures_that_do_not_fit_the_budget_cut_the_tree() {
        let tree = RenderTree::bound(
            vec![paragraph(vec![text(&"a".repeat(59_900))])],
            Some(vec![signature()]),
            &LIMITS,
        );
        assert_eq!(tree.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(tree.tree().blocks().len(), 1);
        assert_eq!(tree.tree().signatures(), None);
    }

    #[test]
    fn nine_page_breaks_are_whole_and_ten_are_cut_before_the_tenth() {
        let mut blocks = Vec::new();
        for page in 0..10 {
            blocks.push(paragraph(vec![text(&format!("página {page}"))]));
            blocks.push(RenderBlock::PageBreak);
        }
        blocks.pop();
        let nine = RenderTree::bound(blocks.clone(), Some(vec![signature()]), &LIMITS);
        assert!(matches!(nine, Bounded::Whole(_)));

        blocks.push(RenderBlock::PageBreak);
        blocks.push(paragraph(vec![text("página 10")]));
        let ten = RenderTree::bound(blocks, Some(vec![signature()]), &LIMITS);
        assert_eq!(ten.cut_reason(), Some(CutReason::PageBreaks));
        let kept = ten.tree();
        assert_eq!(kept.blocks().len(), 19);
        assert_eq!(
            kept.blocks()
                .iter()
                .filter(|block| matches!(block, RenderBlock::PageBreak))
                .count(),
            9
        );
        assert_eq!(kept.signatures(), None);
    }

    #[test]
    fn a_cut_list_keeps_the_items_that_fit() {
        let items: Vec<Vec<Run>> = (0..1_000).map(|_| vec![text(&"x".repeat(100))]).collect();
        let tree = RenderTree::bound(
            vec![RenderBlock::List {
                style: ListStyle::Bulleted,
                align: Align::Left,
                items,
            }],
            None,
            &LIMITS,
        );
        assert_eq!(tree.cut_reason(), Some(CutReason::RenderBudget));
        let RenderBlock::List { items, .. } = &tree.tree().blocks()[0] else {
            panic!("a list");
        };
        assert_eq!(items.len(), 333);
        assert!(tree.tree().weight(&WEIGHTS) <= LIMITS.render_budget.weighted_chars);
    }
}
