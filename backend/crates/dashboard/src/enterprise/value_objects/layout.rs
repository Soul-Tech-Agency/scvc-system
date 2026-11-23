use std::collections::HashSet;

use shared_kernel::DomainError;
use uuid::Uuid;

pub(crate) const SCHEMA_VERSION: i64 = 1;
pub(crate) const MAX_CARDS: usize = 40;
pub(crate) const MAX_METRICS: usize = 20;
pub(crate) const MAX_TITLE: usize = 60;
pub(crate) const MAX_NODES: usize = 50;
pub(crate) const MAX_DEPTH: usize = 10;
pub(crate) const GRID_COLUMNS: i64 = 12;
pub(crate) const MAX_Y: i64 = 500;
pub(crate) const MAX_H: i64 = 24;
pub(crate) const MAX_DECIMALS: i64 = 2;

pub(crate) fn invalid_layout(onde: &str) -> DomainError {
    DomainError::invalid("layout", format!("Painel inválido: {onde}."))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardType {
    Number,
    List,
    Bar,
    Pie,
    Formula,
}

const CARD_TYPES: [CardType; 5] = [
    CardType::Number,
    CardType::List,
    CardType::Bar,
    CardType::Pie,
    CardType::Formula,
];

impl CardType {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::List => "list",
            Self::Bar => "bar",
            Self::Pie => "pie",
            Self::Formula => "formula",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        CARD_TYPES.into_iter().find(|t| t.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Per {
    Product,
    Account,
}

impl Per {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Account => "account",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        [Self::Product, Self::Account]
            .into_iter()
            .find(|p| p.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operator {
    Add,
    Sub,
    Mul,
    Div,
}

impl Operator {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
            Self::Div => "div",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        [Self::Add, Self::Sub, Self::Mul, Self::Div]
            .into_iter()
            .find(|o| o.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormulaFormat {
    Number,
    Brl,
    Sacas,
    Kg,
    T,
    Percent,
}

impl FormulaFormat {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Brl => "brl",
            Self::Sacas => "sacas",
            Self::Kg => "kg",
            Self::T => "t",
            Self::Percent => "percent",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        [
            Self::Number,
            Self::Brl,
            Self::Sacas,
            Self::Kg,
            Self::T,
            Self::Percent,
        ]
        .into_iter()
        .find(|f| f.as_str() == value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MetricRef {
    pub(crate) metric: String,
    pub(crate) product_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) per: Option<Per>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expression {
    Const(String),
    Metric(MetricRef),
    Op {
        op: Operator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Formula {
    pub(crate) format: FormulaFormat,
    pub(crate) decimals: i64,
    pub(crate) expression: Expression,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) id: Uuid,
    pub(crate) card_type: CardType,
    pub(crate) title: Option<String>,
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) w: i64,
    pub(crate) h: i64,
    pub(crate) metrics: Vec<MetricRef>,
    pub(crate) formula: Option<Formula>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Layout {
    cards: Vec<Card>,
}

impl Layout {
    pub(crate) fn new(schema_version: i64, cards: Vec<Card>) -> Result<Self, DomainError> {
        if schema_version != SCHEMA_VERSION {
            return Err(invalid_layout("schema_version"));
        }
        if cards.len() > MAX_CARDS {
            return Err(invalid_layout("cards"));
        }
        let mut ids = HashSet::new();
        let mut checked = Vec::with_capacity(cards.len());
        for (index, card) in cards.into_iter().enumerate() {
            let at = |field: &str| invalid_layout(&format!("card {}, {field}", index + 1));
            if !ids.insert(card.id) {
                return Err(at("id"));
            }
            checked.push(check_card(card, &at)?);
        }
        Ok(Self { cards: checked })
    }

    pub(crate) fn cards(&self) -> &[Card] {
        &self.cards
    }
}

fn check_card(mut card: Card, at: &dyn Fn(&str) -> DomainError) -> Result<Card, DomainError> {
    card.title = card
        .title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if card
        .title
        .as_ref()
        .is_some_and(|t| t.chars().count() > MAX_TITLE || t.chars().any(unsafe_char))
    {
        return Err(at("title"));
    }
    if card.x < 0 {
        return Err(at("x"));
    }
    if !(1..=GRID_COLUMNS).contains(&card.w) || card.x > GRID_COLUMNS - card.w {
        return Err(at("w"));
    }
    if !(0..=MAX_Y).contains(&card.y) {
        return Err(at("y"));
    }
    if !(1..=MAX_H).contains(&card.h) {
        return Err(at("h"));
    }
    if card.metrics.len() > MAX_METRICS {
        return Err(at("metrics"));
    }
    for (index, metric) in card.metrics.iter().enumerate() {
        if !valid_key(&metric.metric) {
            return Err(at(&format!("metrics[{index}].metric")));
        }
    }
    match (&card.card_type, &card.formula) {
        (CardType::Formula, Some(formula)) => {
            if !card.metrics.is_empty() {
                return Err(at("metrics"));
            }
            if !(0..=MAX_DECIMALS).contains(&formula.decimals) {
                return Err(at("formula.decimals"));
            }
            let mut nodes = 0;
            check_expression(&formula.expression, 1, &mut nodes)
                .map_err(|_| at("formula.expression"))?;
        }
        (CardType::Formula, None) => return Err(at("formula")),
        (_, Some(_)) => return Err(at("formula")),
        (_, None) => {}
    }
    Ok(card)
}

fn unsafe_char(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn check_expression(expression: &Expression, depth: usize, nodes: &mut usize) -> Result<(), ()> {
    *nodes += 1;
    if depth > MAX_DEPTH || *nodes > MAX_NODES {
        return Err(());
    }
    match expression {
        Expression::Const(value) => valid_const(value).then_some(()).ok_or(()),
        Expression::Metric(metric) => (valid_key(&metric.metric) && metric.per.is_none())
            .then_some(())
            .ok_or(()),
        Expression::Op { left, right, .. } => {
            check_expression(left, depth + 1, nodes)?;
            check_expression(right, depth + 1, nodes)
        }
    }
}

pub(crate) fn valid_key(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    (2..=5).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

pub(crate) fn valid_const(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = match digits.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (digits, None),
    };
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (1..=15).contains(&whole.len())
        && all_digits(whole)
        && fraction.is_none_or(|f| (1..=6).contains(&f.len()) && all_digits(f))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn metric(key: &str) -> MetricRef {
        MetricRef {
            metric: key.into(),
            product_id: None,
            account_id: None,
            per: None,
        }
    }

    pub(crate) fn card(card_type: CardType) -> Card {
        Card {
            id: Uuid::now_v7(),
            card_type,
            title: Some("Milho no armazém".into()),
            x: 0,
            y: 0,
            w: 3,
            h: 2,
            metrics: vec![metric("stock.total")],
            formula: None,
        }
    }

    pub(crate) fn formula_card(expression: Expression) -> Card {
        Card {
            metrics: vec![],
            formula: Some(Formula {
                format: FormulaFormat::Brl,
                decimals: 2,
                expression,
            }),
            ..card(CardType::Formula)
        }
    }

    fn constant(value: &str) -> Expression {
        Expression::Const(value.into())
    }

    fn op(left: Expression, right: Expression) -> Expression {
        Expression::Op {
            op: Operator::Mul,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    fn message(result: Result<Layout, DomainError>) -> Option<String> {
        match result {
            Err(DomainError::Invalid {
                field: "layout",
                message,
            }) => Some(message),
            _ => None,
        }
    }

    fn with(change: impl FnOnce(&mut Card)) -> Option<String> {
        let mut card = card(CardType::Number);
        change(&mut card);
        message(Layout::new(1, vec![card]))
    }

    #[test]
    fn accepts_every_card_type_and_normalizes_titles() {
        let mut blank = card(CardType::List);
        blank.title = Some("   ".into());
        let mut padded = card(CardType::Bar);
        padded.title = Some("  Estoque  ".into());
        let layout = Layout::new(
            1,
            vec![
                card(CardType::Number),
                blank,
                padded,
                card(CardType::Pie),
                formula_card(op(
                    Expression::Metric(metric("stock.total")),
                    constant("2.5"),
                )),
            ],
        )
        .unwrap();

        assert_eq!(layout.cards().len(), 5);
        assert_eq!(layout.cards()[1].title, None);
        assert_eq!(layout.cards()[2].title.as_deref(), Some("Estoque"));
        assert!(Layout::new(1, vec![]).is_ok());
    }

    #[test]
    fn refuses_another_schema_version_and_too_many_cards() {
        assert_eq!(
            message(Layout::new(2, vec![])).as_deref(),
            Some("Painel inválido: schema_version.")
        );
        let many = (0..41).map(|_| card(CardType::Number)).collect();
        assert_eq!(
            message(Layout::new(1, many)).as_deref(),
            Some("Painel inválido: cards.")
        );
        let forty = (0..40).map(|_| card(CardType::Number)).collect();
        assert!(Layout::new(1, forty).is_ok());
    }

    #[test]
    fn refuses_a_repeated_card_id() {
        let first = card(CardType::Number);
        let mut second = card(CardType::Number);
        second.id = first.id;

        assert_eq!(
            message(Layout::new(1, vec![first, second])).as_deref(),
            Some("Painel inválido: card 2, id.")
        );
    }

    #[test]
    fn limits_the_title_to_sixty_characters() {
        assert_eq!(with(|c| c.title = Some("é".repeat(60))), None);
        assert_eq!(
            with(|c| c.title = Some("é".repeat(61))).as_deref(),
            Some("Painel inválido: card 1, title.")
        );
    }

    #[test]
    fn refuses_control_and_bidi_characters_in_the_title() {
        for bad in [
            "Milho\u{0}",
            "Milho\n2",
            "\u{7}",
            "a\u{9f}",
            "\u{202A}x",
            "x\u{202E}",
            "\u{2066}x",
            "x\u{2069}",
        ] {
            assert_eq!(
                with(|c| c.title = Some(bad.into())).as_deref(),
                Some("Painel inválido: card 1, title."),
                "{bad:?}"
            );
        }
        assert_eq!(
            with(|c| c.title = Some("Soja – 2025/26 (sacas) ✓".into())),
            None
        );
        assert_eq!(with(|c| c.title = Some("\u{200F}x\u{2065}".into())), None);
    }

    #[test]
    fn a_huge_x_never_overflows() {
        let field = |change: fn(&mut Card)| {
            with(change).map(|m| m.replace("Painel inválido: card 1, ", ""))
        };
        assert_eq!(field(|c| c.x = i64::MAX).as_deref(), Some("w."));
        assert_eq!(
            field(|c| (c.x, c.w) = (i64::MAX, 12)).as_deref(),
            Some("w.")
        );
        assert_eq!(field(|c| (c.x, c.w) = (12, 1)).as_deref(), Some("w."));
        assert_eq!(field(|c| (c.x, c.w) = (11, 1)), None);
        assert_eq!(field(|c| c.y = i64::MAX).as_deref(), Some("y."));
        assert_eq!(field(|c| c.h = i64::MAX).as_deref(), Some("h."));
        assert_eq!(field(|c| (c.x, c.w) = (0, i64::MIN)).as_deref(), Some("w."));
    }

    #[test]
    fn keeps_cards_on_the_twelve_column_grid() {
        assert_eq!(with(|c| (c.x, c.w) = (9, 3)), None);
        assert_eq!(with(|c| (c.y, c.h) = (500, 24)), None);
        let field = |change: fn(&mut Card)| {
            with(change).map(|m| m.replace("Painel inválido: card 1, ", ""))
        };
        assert_eq!(field(|c| c.x = -1).as_deref(), Some("x."));
        assert_eq!(field(|c| c.w = 0).as_deref(), Some("w."));
        assert_eq!(field(|c| c.w = 13).as_deref(), Some("w."));
        assert_eq!(field(|c| (c.x, c.w) = (10, 3)).as_deref(), Some("w."));
        assert_eq!(field(|c| c.y = -1).as_deref(), Some("y."));
        assert_eq!(field(|c| c.y = 501).as_deref(), Some("y."));
        assert_eq!(field(|c| c.h = 0).as_deref(), Some("h."));
        assert_eq!(field(|c| c.h = 25).as_deref(), Some("h."));
    }

    #[test]
    fn checks_metric_keys_and_their_count() {
        assert_eq!(
            with(|c| c.metrics = vec![metric("finance.payable.overdue.amount")]),
            None
        );
        assert_eq!(with(|c| c.metrics = vec![metric("a.b.c.d.e")]), None);
        for bad in [
            "stock",
            "Stock.total",
            "stock..total",
            "stock.total.",
            "a.b.c.d.e.f",
            "stock.to-tal",
            "",
        ] {
            assert_eq!(
                with(|c| c.metrics = vec![metric(bad)]).as_deref(),
                Some("Painel inválido: card 1, metrics[0].metric."),
                "{bad}"
            );
        }
        assert_eq!(with(|c| c.metrics = vec![metric("stock.total"); 20]), None);
        assert_eq!(
            with(|c| c.metrics = vec![metric("stock.total"); 21]).as_deref(),
            Some("Painel inválido: card 1, metrics.")
        );
    }

    #[test]
    fn a_formula_goes_only_on_a_formula_card_with_no_metrics() {
        let formula = formula_card(constant("1")).formula;
        assert_eq!(
            with(|c| c.formula = formula).as_deref(),
            Some("Painel inválido: card 1, formula.")
        );
        let mut missing = formula_card(constant("1"));
        missing.formula = None;
        assert_eq!(
            message(Layout::new(1, vec![missing])).as_deref(),
            Some("Painel inválido: card 1, formula.")
        );
        let mut with_metrics = formula_card(constant("1"));
        with_metrics.metrics = vec![metric("stock.total")];
        assert_eq!(
            message(Layout::new(1, vec![with_metrics])).as_deref(),
            Some("Painel inválido: card 1, metrics.")
        );
        let mut decimals = formula_card(constant("1"));
        decimals.formula.as_mut().unwrap().decimals = 3;
        assert_eq!(
            message(Layout::new(1, vec![decimals])).as_deref(),
            Some("Painel inválido: card 1, formula.decimals.")
        );
    }

    #[test]
    fn checks_constants_metrics_size_and_depth_of_an_expression() {
        let ok = |e: Expression| Layout::new(1, vec![formula_card(e)]).is_ok();
        for good in ["0", "-2.5", "123456789012345", "1.123456"] {
            assert!(ok(constant(good)), "{good}");
        }
        for bad in [
            "",
            "2,5",
            "1.",
            ".5",
            "1.1234567",
            "1234567890123456",
            "1e3",
            "--1",
            "+1",
        ] {
            assert!(!ok(constant(bad)), "{bad}");
        }
        let mut per = metric("stock.total");
        per.per = Some(Per::Product);
        assert!(!ok(Expression::Metric(per)));
        assert!(!ok(Expression::Metric(metric("total"))));

        let deep = |levels: usize| (1..levels).fold(constant("1"), |e, _| op(e, constant("1")));
        assert!(ok(deep(10)));
        assert!(!ok(deep(11)));
        let wide = |pairs: usize| {
            let leaf = || op(constant("1"), constant("1"));
            let mut items: Vec<Expression> = (0..pairs).map(|_| leaf()).collect();
            while items.len() > 1 {
                let right = items.pop().unwrap();
                let left = items.pop().unwrap();
                items.insert(0, op(left, right));
            }
            items.pop().unwrap()
        };
        assert!(ok(wide(8)));
        assert!(!ok(wide(16)));
    }
}
