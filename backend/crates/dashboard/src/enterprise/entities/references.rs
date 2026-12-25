use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::card::{Card, Slot};
use crate::enterprise::value_objects::formula::{Formula, MAX_DEPTH, MAX_LEAVES, MetricLeaf};

/// The cards a formula may use, by their ids.
pub type Board = HashMap<Uuid, Slot>;

/// Why the formula of a card that uses others has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unusable {
    Removed,
    Unsupported,
    TooDeep,
    TooManyNumbers,
    /// The card used that has more than one value; a chart always has.
    SeveralValues(Uuid),
    /// The card used that leads to the circle.
    Circle(Uuid),
}

impl Unusable {
    fn rank(self) -> u8 {
        match self {
            Self::Removed => 0,
            Self::Unsupported => 1,
            Self::TooDeep => 2,
            Self::TooManyNumbers => 3,
            Self::SeveralValues(_) => 4,
            Self::Circle(_) => 5,
        }
    }
}

fn worst(known: Option<Unusable>, found: Option<Unusable>) -> Option<Unusable> {
    match (known, found) {
        (Some(known), Some(found)) if found.rank() > known.rank() => Some(found),
        (known, found) => known.or(found),
    }
}

#[derive(Debug, Clone, Copy)]
struct Measure {
    numbers: usize,
    depth: usize,
    problem: Option<Unusable>,
}

impl Measure {
    fn broken(problem: Unusable) -> Self {
        Self {
            numbers: 1,
            depth: 1,
            problem: Some(problem),
        }
    }
}

/// The formulas of the cards with those of the cards they use in their place. Each card is
/// measured once, so one over the limits is never expanded and a circle ends.
pub struct References<'a> {
    board: &'a Board,
    measures: HashMap<Uuid, Measure>,
}

impl<'a> References<'a> {
    pub fn new(board: &'a Board, has_several_values: &impl Fn(&Card) -> bool) -> Self {
        let mut references = Self {
            board,
            measures: HashMap::new(),
        };
        let mut open = HashSet::new();
        for id in board.keys() {
            references.measure(*id, has_several_values, &mut open);
        }
        references
    }

    /// The card with the formulas of the cards it uses, directly or not, in its own.
    pub fn resolve(&self, id: Uuid) -> Result<Card, Unusable> {
        match self.board.get(&id) {
            None => Err(Unusable::Removed),
            Some(Slot::Unsupported(_)) => Err(Unusable::Unsupported),
            Some(Slot::Chart(_)) => Err(Unusable::SeveralValues(id)),
            Some(Slot::Readable(card)) => {
                match self.measures.get(&id).and_then(|known| known.problem) {
                    Some(problem) => Err(problem),
                    None => Ok(card.with_formula(self.expanded(card.formula()))),
                }
            }
        }
    }

    /// The card and every number card it uses, directly or not, each once.
    pub fn reached(&self, id: Uuid) -> Vec<&'a Card> {
        let mut seen = HashSet::new();
        let mut next = vec![id];
        let mut cards = Vec::new();
        while let Some(id) = next.pop() {
            if let Some(Slot::Readable(card)) = self.board.get(&id)
                && seen.insert(id)
            {
                next.extend(card.formula().cards());
                cards.push(card);
            }
        }
        cards
    }

    pub fn title(&self, id: Uuid) -> String {
        self.board
            .get(&id)
            .and_then(Slot::title)
            .unwrap_or_else(|| "sem título".to_string())
    }

    /// Every figure the card needs, also when it has no value.
    pub fn metrics(&self, id: Uuid) -> Vec<MetricLeaf> {
        self.reached(id)
            .into_iter()
            .flat_map(|card| card.formula().metrics())
            .collect()
    }

    fn expanded(&self, formula: &Formula) -> Formula {
        formula.with_cards(&|id| match self.board.get(&id) {
            Some(Slot::Readable(card)) => self.expanded(card.formula()),
            _ => Formula::Card(id),
        })
    }

    fn measure(
        &mut self,
        id: Uuid,
        has_several_values: &impl Fn(&Card) -> bool,
        open: &mut HashSet<Uuid>,
    ) -> Measure {
        if let Some(known) = self.measures.get(&id) {
            return *known;
        }
        let card = match self.board.get(&id) {
            None => return Measure::broken(Unusable::Removed),
            Some(Slot::Unsupported(_)) => return Measure::broken(Unusable::Unsupported),
            Some(Slot::Chart(_)) => return Measure::broken(Unusable::SeveralValues(id)),
            Some(Slot::Readable(card)) => card,
        };
        if !open.insert(id) {
            return Measure::broken(Unusable::Circle(id));
        }
        let mut problem = None;
        for used in card.formula().cards() {
            let found = match self.measure(used, has_several_values, open).problem {
                Some(Unusable::Circle(_)) => Some(Unusable::Circle(used)),
                None if matches!(self.board.get(&used), Some(Slot::Readable(card)) if has_several_values(card)) => {
                    Some(Unusable::SeveralValues(used))
                }
                found => found,
            };
            problem = worst(problem, found);
        }
        open.remove(&id);
        let used = |id: Uuid| self.measures.get(&id);
        let numbers = card
            .formula()
            .numbers(&|id| used(id).map_or(1, |known| known.numbers));
        let depth = card
            .formula()
            .levels(&|id| used(id).map_or(1, |known| known.depth));
        if numbers > MAX_LEAVES {
            problem = worst(problem, Some(Unusable::TooManyNumbers));
        }
        if depth > MAX_DEPTH {
            problem = worst(problem, Some(Unusable::TooDeep));
        }
        let measure = Measure {
            numbers,
            depth,
            problem,
        };
        self.measures.insert(id, measure);
        measure
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::unsupported_card::UnsupportedCard;
    use crate::enterprise::value_objects::amount::Constant;
    use crate::enterprise::value_objects::formula::Aggregate;

    fn sum(args: Vec<Formula>) -> Formula {
        Formula::aggregate(Aggregate::Sum, args, "formula").unwrap()
    }

    fn one() -> Formula {
        Formula::Constant(Constant::parse("1").unwrap())
    }

    fn uses(card: &Card) -> Formula {
        Formula::Card(card.id())
    }

    fn deep(inner: Formula, levels: usize) -> Formula {
        (0..levels).fold(inner, |formula, _| Formula::Absolute(Box::new(formula)))
    }

    fn board(cards: &[&Card]) -> Board {
        cards
            .iter()
            .map(|card| (card.id(), Slot::Readable((*card).clone())))
            .collect()
    }

    fn problem(board: &Board, card: &Card) -> Option<Unusable> {
        References::new(board, &|_| false).resolve(card.id()).err()
    }

    fn ring(size: usize) -> Vec<Card> {
        let cards: Vec<Card> = (0..size).map(|_| Card::suggested("Card", one())).collect();
        (0..size)
            .map(|index| cards[index].with_formula(uses(&cards[(index + 1) % size])))
            .collect()
    }

    #[test]
    fn a_card_takes_the_formula_of_the_one_it_uses_at_any_distance() {
        let first = Card::suggested("A", sum(vec![one(), one()]));
        let second = Card::suggested("B", deep(uses(&first), 1));
        let third = Card::suggested("C", sum(vec![uses(&second), uses(&first), one()]));
        let board = board(&[&first, &second, &third]);

        let resolved = References::new(&board, &|_| false)
            .resolve(third.id())
            .unwrap();

        let inner = sum(vec![one(), one()]);
        let expected = sum(vec![deep(inner.clone(), 1), inner, one()]);
        assert_eq!(resolved, third.with_formula(expected));
    }

    #[test]
    fn a_circle_of_any_size_is_found_from_each_of_its_cards_and_from_outside() {
        for size in [1, 2, 3, 24] {
            let cards = ring(size);
            let outside = Card::suggested("Fora", sum(vec![one(), uses(&cards[0])]));
            let mut board = board(&cards.iter().collect::<Vec<_>>());
            board.insert(outside.id(), Slot::Readable(outside.clone()));

            for (index, card) in cards.iter().enumerate() {
                let next = cards[(index + 1) % size].id();
                assert_eq!(problem(&board, card), Some(Unusable::Circle(next)));
            }
            assert_eq!(
                problem(&board, &outside),
                Some(Unusable::Circle(cards[0].id()))
            );
        }
    }

    #[test]
    fn two_uses_of_one_card_are_not_a_circle() {
        let used = Card::suggested("A", one());
        let twice = Card::suggested("B", sum(vec![uses(&used), uses(&used)]));

        assert_eq!(problem(&board(&[&used, &twice]), &twice), None);
    }

    #[test]
    fn the_numbers_and_the_depth_of_the_used_card_count() {
        for (used, own, expected) in [
            (sum(vec![one(); 11]), 1, None),
            (sum(vec![one(); 11]), 2, Some(Unusable::TooManyNumbers)),
            (deep(one(), 22), 1, None),
            (deep(one(), 23), 1, Some(Unusable::TooDeep)),
        ] {
            let used = Card::suggested("A", used);
            let mut args = vec![one(); own];
            args.push(uses(&used));
            let card = Card::suggested("B", sum(args));

            assert_eq!(problem(&board(&[&used, &card]), &card), expected);
        }
    }

    #[test]
    fn a_chain_that_doubles_at_every_card_is_measured_and_never_expanded() {
        let mut cards = vec![Card::suggested("Card", sum(vec![one(); 8]))];
        for _ in 1..24 {
            let doubled = sum(vec![uses(&cards[cards.len() - 1]); 8]);
            cards.push(Card::suggested("Card", doubled));
        }
        let board = board(&cards.iter().collect::<Vec<_>>());

        assert_eq!(problem(&board, &cards[0]), None);
        for card in &cards[1..] {
            assert_eq!(problem(&board, card), Some(Unusable::TooManyNumbers));
        }
        assert_eq!(
            References::new(&board, &|_| false)
                .reached(cards[23].id())
                .len(),
            24
        );
    }

    #[test]
    fn a_card_with_several_values_cannot_be_used_and_works_alone() {
        let used = Card::suggested("A", one());
        let card = Card::suggested("B", uses(&used));
        let further = Card::suggested("C", uses(&card));
        let board = board(&[&used, &card, &further]);
        let references = References::new(&board, &|card| card.id() == used.id());

        assert!(references.resolve(used.id()).is_ok());
        for card in [&card, &further] {
            assert_eq!(
                references.resolve(card.id()).err(),
                Some(Unusable::SeveralValues(used.id()))
            );
        }
    }

    #[test]
    fn a_removed_or_an_unsupported_card_is_told_apart_and_never_hides_a_circle() {
        let id = Uuid::now_v7();
        let card = Card::suggested("A", Formula::Card(id));
        let mut board = board(&[&card]);
        assert_eq!(problem(&board, &card), Some(Unusable::Removed));

        let unsupported = UnsupportedCard::new(id, serde_json::json!({ "id": id }));
        board.insert(id, Slot::Unsupported(unsupported));
        assert_eq!(problem(&board, &card), Some(Unusable::Unsupported));

        for args in [
            vec![Formula::Card(id), uses(&card)],
            vec![uses(&card), Formula::Card(Uuid::now_v7())],
        ] {
            let circle = card.with_formula(sum(args));
            board.insert(circle.id(), Slot::Readable(circle.clone()));
            assert_eq!(
                problem(&board, &circle),
                Some(Unusable::Circle(circle.id()))
            );
        }
    }
}
