use std::collections::HashMap;

use shared_kernel::DomainError;
use uuid::Uuid;

use super::product_rules::check_percent;
use crate::application::evaluation::evaluator::has_several_values;
use crate::application::ports::product_catalog::Product;
use crate::enterprise::entities::card::{Card, Slot};
use crate::enterprise::entities::references::{Board, References, Unusable};
use crate::enterprise::value_objects::card_field::CardField;
use crate::enterprise::value_objects::formula::{invalid, too_deep, too_many_numbers};

/// Refuses only what the save introduces: a card stored with one of these problems never stops
/// the save of another.
pub fn check(
    sent: &[(usize, Uuid)],
    before: &Board,
    after: &Board,
    products: &HashMap<Uuid, Product>,
) -> Result<(), DomainError> {
    let several = |card: &Card| has_several_values(card, products);
    let was = References::new(before, &several);
    let now = References::new(after, &several);
    let stored = |card: &Card| match before.get(&card.id()) {
        Some(Slot::Readable(stored)) => Some(stored),
        _ => None,
    };
    let is_edited =
        |card: &Card| stored(card).is_none_or(|stored| stored.formula() != card.formula());
    let using: Vec<(CardField, &Card)> = sent
        .iter()
        .filter_map(|(index, id)| match after.get(id) {
            Some(Slot::Readable(card)) if card.uses_cards() => Some((CardField::at(*index), card)),
            _ => None,
        })
        .collect();
    for (field, card) in using.iter().filter(|(_, card)| is_edited(card)) {
        check_one(&now, card.id(), *field, products, true)?;
    }
    for (field, card) in using.iter().filter(|(_, card)| !is_edited(card)) {
        let id = card.id();
        let is_touched = stored(card).is_some_and(|stored| stored.format() != card.format())
            || now.reached(id).into_iter().any(is_edited);
        if is_touched && check_one(&was, id, *field, products, false).is_ok() {
            check_one(&now, id, *field, products, false)?;
        }
    }
    Ok(())
}

/// A card removed or of another version is accepted: the card that uses it says so when read.
pub fn check_one(
    references: &References,
    id: Uuid,
    field: CardField,
    products: &HashMap<Uuid, Product>,
    is_edited: bool,
) -> Result<(), DomainError> {
    let title = |id| references.title(id);
    let message = match references.resolve(id) {
        Ok(card) => return check_percent(&card, field, products),
        Err(Unusable::Removed | Unusable::Unsupported) => return Ok(()),
        Err(Unusable::TooDeep) => return Err(too_deep(field.formula)),
        Err(Unusable::TooManyNumbers) if is_edited => return Err(too_many_numbers(field.formula)),
        Err(Unusable::TooManyNumbers) => {
            let title = title(id);
            format!(
                "Com esta mudança, a conta do card {title} passa de 12 números. Use menos números neste card ou no card {title}."
            )
        }
        Err(Unusable::SeveralValues(used)) => format!(
            "{} mostra mais de um valor. Escolha um card com um valor só.",
            title(used)
        ),
        Err(Unusable::Circle(used)) => format!(
            "Este card já depende de {}. A conta ficaria dando voltas.",
            title(used)
        ),
    };
    Err(invalid(field.formula, &message))
}
