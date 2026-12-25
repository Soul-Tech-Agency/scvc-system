use std::collections::HashSet;

use serde_json::{Map, Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::chart_card::ChartCard;
use super::references::Board;
use super::unsupported_card::UnsupportedCard;
use crate::enterprise::value_objects::card_field::{CARDS, CardField, MAX_CARDS};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::formula::{Formula, invalid};
use crate::enterprise::value_objects::presentation::{
    Bounds, CHART_BOUNDS, GRID, GRID_BOUNDS, Grid, MODEL, NUMBER_BOUNDS, PHONE, SentPresentation,
    stored_grid, stored_model, stored_phone, unaccepted,
};

pub const NUMBER: &str = "number";

/// How a card is shown. One stored with a value this build does not accept is kept as it is, and
/// never makes the card unreadable.
pub const PRESENTATION: [&str; 3] = [GRID, MODEL, PHONE];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Uuid,
    title: CardTitle,
    width: u8,
    format: CardFormat,
    formula: Formula,
    presentation: Map<String, Value>,
}

impl Card {
    pub fn new(
        id: Uuid,
        title: CardTitle,
        width: i64,
        format: CardFormat,
        formula: Formula,
        field: CardField,
    ) -> Result<Self, DomainError> {
        let width = u8::try_from(width)
            .ok()
            .filter(|width| (1..=3).contains(width))
            .ok_or_else(|| invalid(field.width, "A largura do card é de 1 a 3 colunas."))?;
        Ok(Self {
            id,
            title,
            width,
            format,
            formula: formula.within_limits(field.formula)?,
            presentation: Map::new(),
        })
    }

    pub fn suggested(title: &str, formula: Formula) -> Self {
        Self {
            id: Uuid::now_v7(),
            title: CardTitle::suggested(title),
            width: 1,
            format: CardFormat::Auto,
            formula,
            presentation: Map::new(),
        }
    }

    pub fn with_formula(&self, formula: Formula) -> Self {
        Self {
            formula,
            ..self.clone()
        }
    }

    /// Whether its formula uses another card.
    pub fn uses_cards(&self) -> bool {
        !self.formula.cards().is_empty()
    }

    pub fn with_presentation(self, presentation: Map<String, Value>) -> Self {
        Self {
            presentation,
            ..self
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn title(&self) -> &str {
        self.title.as_str()
    }

    /// With a place, the width that versions without the grid read for it.
    pub fn width(&self) -> u8 {
        self.grid().map_or(self.width, Grid::card_width)
    }

    pub fn format(&self) -> CardFormat {
        self.format
    }

    pub fn formula(&self) -> &Formula {
        &self.formula
    }

    pub fn presentation(&self) -> &Map<String, Value> {
        &self.presentation
    }

    pub fn grid(&self) -> Option<Grid> {
        stored_grid(&self.presentation, NUMBER_BOUNDS)
    }

    pub fn model(&self) -> Option<&str> {
        stored_model(&self.presentation)
    }

    pub fn phone(&self) -> Option<u16> {
        stored_phone(&self.presentation)
    }

    /// The stored fields of the presentation that this build does not accept.
    pub fn unaccepted(&self) -> impl Iterator<Item = &str> {
        unaccepted(&self.presentation, NUMBER_BOUNDS)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Readable(Card),
    Chart(ChartCard),
    Unsupported(UnsupportedCard),
}

impl Slot {
    pub fn id(&self) -> Uuid {
        match self {
            Self::Readable(card) => card.id(),
            Self::Chart(card) => card.id(),
            Self::Unsupported(card) => card.id(),
        }
    }

    pub fn grid(&self) -> Option<Grid> {
        match self {
            Self::Readable(card) => card.grid(),
            Self::Chart(card) => card.grid(),
            Self::Unsupported(card) => card.grid(),
        }
    }

    pub fn title(&self) -> Option<String> {
        match self {
            Self::Readable(card) => Some(card.title().to_string()),
            Self::Chart(card) => Some(card.title().to_string()),
            Self::Unsupported(card) => card.title(),
        }
    }

    pub fn bounds(&self) -> Bounds {
        match self {
            Self::Readable(_) => NUMBER_BOUNDS,
            Self::Chart(_) => CHART_BOUNDS,
            Self::Unsupported(_) => GRID_BOUNDS,
        }
    }

    /// How a card this build reads is shown, as it is stored.
    pub fn presentation(&self) -> Option<&Map<String, Value>> {
        match self {
            Self::Readable(card) => Some(card.presentation()),
            Self::Chart(card) => Some(card.presentation()),
            Self::Unsupported(_) => None,
        }
    }

    fn fields(&mut self) -> Option<&mut Map<String, Value>> {
        match self {
            Self::Readable(card) => Some(&mut card.presentation),
            Self::Chart(card) => Some(card.presentation_mut()),
            Self::Unsupported(card) => card.stored_mut(),
        }
    }

    pub fn place(&mut self, grid: Grid) {
        let is_unsupported = matches!(self, Self::Unsupported(_));
        if let Some(fields) = self.fields() {
            fields.insert(GRID.to_string(), grid.state());
            if is_unsupported {
                fields.insert("width".to_string(), json!(grid.card_width()));
            }
        }
    }

    pub fn present(&mut self, sent: SentPresentation) {
        let Some(fields) = self.fields() else {
            return;
        };
        match sent.model {
            Some(Some(model)) => {
                fields.insert(MODEL.to_string(), json!(model));
            }
            Some(None) => {
                fields.remove(MODEL);
            }
            None => {}
        }
        if let Some(phone) = sent.phone {
            fields.insert(PHONE.to_string(), json!(phone));
        }
    }
}

/// Takes the place away from each card whose place is taken: by one in `sent`, or by a card
/// before it.
pub fn drop_taken_places(slots: &mut [Slot], sent: &HashSet<Uuid>) {
    let mut taken: Vec<Grid> = slots
        .iter()
        .filter(|slot| sent.contains(&slot.id()))
        .filter_map(Slot::grid)
        .collect();
    for slot in slots.iter_mut().filter(|slot| !sent.contains(&slot.id())) {
        let Some(grid) = slot.grid() else {
            continue;
        };
        if !taken.iter().any(|other| other.overlaps(grid)) {
            taken.push(grid);
        } else if let Some(fields) = slot.fields() {
            fields.remove(GRID);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout(Vec<Slot>);

impl Layout {
    pub fn new(cards: Vec<Card>) -> Result<Self, DomainError> {
        Self::restore(cards.into_iter().map(Slot::Readable).collect())
    }

    pub fn restore(slots: Vec<Slot>) -> Result<Self, DomainError> {
        if slots.len() > MAX_CARDS {
            return Err(too_many_cards());
        }
        check_ids(slots.iter().map(Slot::id))?;
        Ok(Self(slots))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn slots(&self) -> &[Slot] {
        &self.0
    }

    pub fn board(&self) -> Board {
        self.0
            .iter()
            .map(|slot| (slot.id(), slot.clone()))
            .collect()
    }

    /// The cards as they are answered: two never have places that overlap.
    pub fn shown(&self) -> Vec<Slot> {
        let mut slots = self.0.clone();
        drop_taken_places(&mut slots, &HashSet::new());
        slots
    }

    pub fn slot(&self, id: Uuid) -> Option<&Slot> {
        self.0.iter().find(|slot| slot.id() == id)
    }

    /// The number cards, without the charts and the unsupported ones.
    pub fn cards(&self) -> Vec<Card> {
        self.0
            .iter()
            .filter_map(|slot| match slot {
                Slot::Readable(card) => Some(card.clone()),
                Slot::Chart(_) | Slot::Unsupported(_) => None,
            })
            .collect()
    }
}

pub fn check_ids(ids: impl Iterator<Item = Uuid>) -> Result<(), DomainError> {
    let mut seen = HashSet::new();
    for (index, id) in ids.enumerate() {
        if !seen.insert(id) {
            return Err(invalid(
                CardField::at(index).id,
                "Dois cards têm o mesmo identificador.",
            ));
        }
    }
    Ok(())
}

pub fn too_many_cards() -> DomainError {
    invalid(CARDS, "O dashboard tem no máximo 24 cards.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::amount::Constant;

    fn card(width: i64) -> Result<Card, DomainError> {
        Card::new(
            Uuid::now_v7(),
            CardTitle::suggested("Meta"),
            width,
            CardFormat::Auto,
            Formula::Constant(Constant::parse("1").unwrap()),
            CardField::at(2),
        )
    }

    #[test]
    fn a_card_has_1_to_3_columns() {
        for width in [1, 2, 3] {
            assert_eq!(i64::from(card(width).unwrap().width()), width);
        }
        for width in [-1, 0, 4, 257, i64::MAX] {
            assert!(matches!(
                card(width),
                Err(DomainError::Invalid {
                    field: "cards/2/width",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_layout_has_at_most_24_cards_with_unique_ids() {
        let cards: Vec<Card> = (0..24).map(|_| card(1).unwrap()).collect();
        assert!(Layout::new(cards.clone()).is_ok());

        let mut many = cards.clone();
        many.push(card(1).unwrap());
        assert!(matches!(
            Layout::new(many),
            Err(DomainError::Invalid { field: "cards", .. })
        ));
        assert!(matches!(
            Layout::new(vec![cards[0].clone(), cards[0].clone()]),
            Err(DomainError::Invalid {
                field: "cards/1/id",
                ..
            })
        ));
    }
}
