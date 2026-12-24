use std::collections::HashSet;

use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::card_field::{CARDS, CardField, MAX_CARDS};
use crate::enterprise::value_objects::card_format::CardFormat;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::formula::{Formula, invalid};

pub const NUMBER: &str = "number";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Uuid,
    title: CardTitle,
    width: u8,
    format: CardFormat,
    formula: Formula,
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
        })
    }

    pub fn suggested(title: &str, formula: Formula) -> Self {
        Self {
            id: Uuid::now_v7(),
            title: CardTitle::suggested(title),
            width: 1,
            format: CardFormat::Auto,
            formula,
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
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout(Vec<Card>);

impl Layout {
    pub fn new(cards: Vec<Card>) -> Result<Self, DomainError> {
        if cards.len() > MAX_CARDS {
            return Err(too_many_cards());
        }
        let mut ids = HashSet::new();
        for (index, card) in cards.iter().enumerate() {
            if !ids.insert(card.id) {
                return Err(invalid(
                    CardField::at(index).id,
                    "Dois cards têm o mesmo identificador.",
                ));
            }
        }
        Ok(Self(cards))
    }

    pub fn cards(&self) -> &[Card] {
        &self.0
    }
}

pub fn too_many_cards() -> DomainError {
    invalid(CARDS, "O painel tem no máximo 24 cards.")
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
