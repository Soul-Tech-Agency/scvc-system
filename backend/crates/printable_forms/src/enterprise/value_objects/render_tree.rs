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
    OtherFormat,
    NotDrawnYet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bounded<T = RenderTree> {
    tree: T,
    cut: Option<CutReason>,
}

impl<T> Bounded<T> {
    pub fn new(tree: T, cut: Option<CutReason>) -> Self {
        Bounded { tree, cut }
    }

    pub fn map<U>(self, into: impl FnOnce(T) -> U) -> Bounded<U> {
        Bounded {
            tree: into(self.tree),
            cut: self.cut,
        }
    }

    pub fn tree(&self) -> &T {
        &self.tree
    }

    pub fn cut_reason(&self) -> Option<CutReason> {
        self.cut
    }

    pub fn cut_for(self, reason: CutReason) -> Self {
        Bounded {
            cut: Some(reason),
            ..self
        }
    }

    pub fn into_whole(self) -> Result<T, CutReason> {
        match self.cut {
            None => Ok(self.tree),
            Some(reason) => Err(reason),
        }
    }
}

fn run_weight(run: &Run, weights: &RenderWeights) -> u64 {
    match run {
        Run::Text { text, .. } => text.chars().count() as u64 * weights.char,
        Run::Blank { .. } => weights.blank,
        Run::Break => weights.line_break,
    }
}

pub(super) fn runs_weight(runs: &[Run], weights: &RenderWeights) -> u64 {
    runs.iter().map(|run| run_weight(run, weights)).sum()
}

pub(super) fn block_weight(block: &RenderBlock, weights: &RenderWeights) -> u64 {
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

pub(super) fn signatures_weight(signatures: &[RenderSignature], weights: &RenderWeights) -> u64 {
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

pub(super) fn cut_block(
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

        Bounded {
            tree: RenderTree { blocks, signatures },
            cut: reason,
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
            (80 + 4 + 40 + 1) + (80 + 80 + 2 + 80) + 80 + (200 + 8 + 12)
        );
    }

    #[test]
    fn a_tree_at_the_budget_is_whole() {
        let tree = RenderTree::bound(
            vec![paragraph(vec![text(&"a".repeat(59_920))])],
            None,
            &LIMITS,
        );
        assert!(tree.into_whole().is_ok());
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
        assert_eq!(nine.cut_reason(), None);

        blocks.push(RenderBlock::PageBreak);
        blocks.push(paragraph(vec![text("página 10")]));
        let ten = RenderTree::bound(blocks, Some(vec![signature()]), &LIMITS);
        assert_eq!(ten.cut_reason(), Some(CutReason::PageBreaks));
        assert_eq!(ten.clone().into_whole(), Err(CutReason::PageBreaks));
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

    fn filler(chars: usize) -> Vec<Run> {
        vec![text(&"a".repeat(chars))]
    }

    fn blank() -> Run {
        Run::Blank {
            bold: false,
            italic: false,
            underline: false,
        }
    }

    fn bound(blocks: Vec<RenderBlock>, signatures: Option<Vec<RenderSignature>>) -> Bounded {
        RenderTree::bound(blocks, signatures, &LIMITS)
    }

    fn kept_chars(tree: &Bounded, block: usize) -> usize {
        match &tree.tree().blocks()[block] {
            RenderBlock::Paragraph { runs, .. } => runs
                .iter()
                .map(|run| match run {
                    Run::Text { text, .. } => text.chars().count(),
                    _ => 0,
                })
                .sum(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_paragraph_of_exactly_the_budget_is_whole_and_one_more_character_is_cut_back_to_it() {
        let whole = bound(vec![paragraph(filler(60_000 - 80))], None);
        assert_eq!(whole.cut_reason(), None);
        assert_eq!(whole.tree().weight(&WEIGHTS), 60_000);

        let over = bound(vec![paragraph(filler(60_000 - 80 + 1))], None);
        assert_eq!(over.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(kept_chars(&over, 0), 60_000 - 80);
        assert_eq!(over.tree().weight(&WEIGHTS), 60_000);
    }

    #[test]
    fn characters_are_counted_in_scalars_when_the_tree_is_cut() {
        let emoji = Run::Text {
            text: "😀".repeat(60_000 - 80 + 5),
            bold: true,
            italic: false,
            underline: true,
            highlight: true,
        };
        let cut = bound(vec![paragraph(vec![emoji])], None);
        assert_eq!(kept_chars(&cut, 0), 60_000 - 80);
        match &cut.tree().blocks()[0] {
            RenderBlock::Paragraph { runs, .. } => match &runs[0] {
                Run::Text {
                    bold,
                    underline,
                    highlight,
                    italic,
                    ..
                } => assert_eq!(
                    (*bold, *italic, *underline, *highlight),
                    (true, false, true, true)
                ),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_blank_weighs_twelve_and_is_kept_or_dropped_whole() {
        let blanks = |count: usize| vec![blank(); count];
        let whole = bound(vec![paragraph(blanks(4_993))], None);
        assert_eq!(whole.cut_reason(), None);
        assert_eq!(whole.tree().weight(&WEIGHTS), 80 + 12 * 4_993);

        let mut runs = blanks(4_993);
        runs.push(text(&"a".repeat(60_000 - 80 - 12 * 4_993)));
        assert_eq!(
            bound(vec![paragraph(runs.clone())], None).cut_reason(),
            None
        );
        runs.push(blank());
        let cut = bound(vec![paragraph(runs)], None);
        assert_eq!(cut.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(cut.tree().weight(&WEIGHTS), 60_000);
    }

    #[test]
    fn a_break_weighs_forty_and_the_one_that_does_not_fit_is_dropped() {
        let breaks = |count: usize| vec![Run::Break; count];
        let whole = bound(vec![paragraph(breaks(1_498))], None);
        assert_eq!(whole.cut_reason(), None);
        assert_eq!(whole.tree().weight(&WEIGHTS), 80 + 40 * 1_498);
        let cut = bound(vec![paragraph(breaks(1_499))], None);
        assert_eq!(cut.cut_reason(), Some(CutReason::RenderBudget));
        match &cut.tree().blocks()[0] {
            RenderBlock::Paragraph { runs, .. } => assert_eq!(runs.len(), 1_498),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn list_items_weigh_eighty_each_plus_their_text_and_the_list_is_cut_by_items() {
        let list = |items: usize| RenderBlock::List {
            style: ListStyle::Bulleted,
            align: Align::Left,
            items: vec![filler(1); items],
        };
        let whole = bound(vec![list(739)], None);
        assert_eq!(whole.cut_reason(), None);
        assert_eq!(whole.tree().weight(&WEIGHTS), 80 + 81 * 739);
        let cut = bound(vec![list(740)], None);
        assert_eq!(cut.cut_reason(), Some(CutReason::RenderBudget));
        match &cut.tree().blocks()[0] {
            RenderBlock::List { items, .. } => assert_eq!(items.len(), 739),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn many_empty_blocks_are_cut_by_the_block_weight() {
        let whole = bound(vec![paragraph(Vec::new()); 750], None);
        assert_eq!(whole.cut_reason(), None);
        let cut = bound(vec![paragraph(Vec::new()); 751], None);
        assert_eq!(cut.cut_reason(), Some(CutReason::RenderBudget));
        assert_eq!(cut.tree().blocks().len(), 750);
    }

    #[test]
    fn a_signature_line_weighs_two_hundred_plus_its_runs_and_goes_whole_or_not_at_all() {
        let line = RenderSignature {
            label: vec![text("AB")],
            caption: vec![text("C")],
        };
        let body_exact = 60_000 - 203;
        let whole = bound(
            vec![paragraph(filler(body_exact - 80))],
            Some(vec![line.clone()]),
        );
        assert_eq!(whole.cut_reason(), None);
        assert_eq!(whole.tree().weight(&WEIGHTS), 60_000);
        assert!(whole.tree().signatures().is_some());

        let over = bound(
            vec![paragraph(filler(body_exact - 80 + 1))],
            Some(vec![line]),
        );
        assert_eq!(over.cut_reason(), Some(CutReason::RenderBudget));
        assert!(over.tree().signatures().is_none());
        assert_eq!(kept_chars(&over, 0), body_exact - 80 + 1);
    }

    #[test]
    fn four_signature_lines_weigh_eight_hundred_and_their_runs() {
        let lines: Vec<RenderSignature> = (0..4).map(|_| signature()).collect();
        let tree = bound(vec![paragraph(Vec::new())], Some(lines));
        assert_eq!(tree.tree().weight(&WEIGHTS), 80 + 4 * (200 + 8 + 12));
    }

    #[test]
    fn the_tenth_page_break_cuts_before_itself_and_drops_the_signatures_and_what_follows() {
        let mut blocks = vec![paragraph(filler(3))];
        for _ in 0..9 {
            blocks.push(RenderBlock::PageBreak);
            blocks.push(paragraph(filler(2)));
        }
        let nine = bound(blocks.clone(), Some(vec![signature()]));
        assert_eq!(nine.cut_reason(), None);
        assert!(nine.tree().signatures().is_some());

        blocks.push(RenderBlock::PageBreak);
        blocks.push(paragraph(filler(7)));
        let ten = bound(blocks, Some(vec![signature()]));
        assert_eq!(ten.cut_reason(), Some(CutReason::PageBreaks));
        assert!(ten.tree().signatures().is_none());
        let breaks = ten
            .tree()
            .blocks()
            .iter()
            .filter(|block| matches!(block, RenderBlock::PageBreak))
            .count();
        assert_eq!(breaks, 9);
        assert!(matches!(
            ten.tree().blocks().last(),
            Some(RenderBlock::Paragraph { .. })
        ));
        assert_eq!(kept_chars(&ten, ten.tree().blocks().len() - 1), 2);
    }

    #[test]
    fn page_breaks_win_the_reason_when_both_limits_are_crossed() {
        let mut blocks = vec![paragraph(filler(70_000))];
        for _ in 0..10 {
            blocks.push(RenderBlock::PageBreak);
        }
        let both = bound(blocks, None);
        assert_eq!(both.cut_reason(), Some(CutReason::PageBreaks));
        assert_eq!(both.tree().weight(&WEIGHTS), 60_000);
        assert_eq!(both.into_whole(), Err(CutReason::PageBreaks));
    }

    #[test]
    fn only_a_whole_tree_leaves_the_bounded_wrapper() {
        let whole = bound(vec![paragraph(filler(10))], Some(vec![signature()]));
        let tree = whole.into_whole().unwrap();
        assert_eq!(tree.blocks().len(), 1);
        assert!(tree.signatures().is_some());
        assert_eq!(
            bound(vec![paragraph(filler(60_000))], None).into_whole(),
            Err(CutReason::RenderBudget)
        );
    }

    #[test]
    fn an_empty_tree_is_whole() {
        let empty = bound(Vec::new(), None);
        assert_eq!(empty.cut_reason(), None);
        assert_eq!(empty.tree().weight(&WEIGHTS), 0);
    }
}
