use std::collections::HashSet;

use serde_json::{Map, Value};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::unsupported_card::UnsupportedCard;
use crate::enterprise::value_objects::card_field::{CARDS, CardField, MAX_CARDS};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::formula::{Formula, invalid};

pub const NUMBER: &str = "number";

/// What a later version writes in a card. This one keeps each as it is stored, whatever its
/// value, and never uses, answers or accepts it.
pub const LATER_FIELDS: [&str; 3] = ["grid", "model", "phone"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Uuid,
    title: CardTitle,
    width: u8,
    format: CardFormat,
    formula: Formula,
    later_fields: Map<String, Value>,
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
            later_fields: Map::new(),
        })
    }

    pub fn suggested(title: &str, formula: Formula) -> Self {
        Self {
            id: Uuid::now_v7(),
            title: CardTitle::suggested(title),
            width: 1,
            format: CardFormat::Auto,
            formula,
            later_fields: Map::new(),
        }
    }

    pub fn with_later_fields(self, later_fields: Map<String, Value>) -> Self {
        Self {
            later_fields,
            ..self
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn title(&self) -> &str {
        self.title.as_str()
    }

    pub fn width(&self) -> u8 {
        self.width
    }

    pub fn format(&self) -> CardFormat {
        self.format
    }

    pub fn formula(&self) -> &Formula {
        &self.formula
    }

    pub fn later_fields(&self) -> &Map<String, Value> {
        &self.later_fields
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Readable(Card),
    Unsupported(UnsupportedCard),
}

impl Slot {
    pub fn id(&self) -> Uuid {
        match self {
            Self::Readable(card) => card.id(),
            Self::Unsupported(card) => card.id(),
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

    /// The cards this build can read, without the unsupported ones.
    pub fn cards(&self) -> Vec<Card> {
        self.0
            .iter()
            .filter_map(|slot| match slot {
                Slot::Readable(card) => Some(card.clone()),
                Slot::Unsupported(_) => None,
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
