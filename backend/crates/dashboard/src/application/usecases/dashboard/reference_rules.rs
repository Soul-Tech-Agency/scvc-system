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
    let is_new_chart = |id: Uuid| {
        matches!(after.get(&id), Some(Slot::Chart(_)))
            && !matches!(before.get(&id), Some(Slot::Chart(_)))
    };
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
        let has_new_format = stored(card).is_some_and(|stored| stored.format() != card.format());
        let has_new_source = now.reached(id).into_iter().any(|reached| {
            is_edited(reached) || reached.formula().cards().into_iter().any(is_new_chart)
        });
        if (has_new_format || has_new_source)
            && check_one(&was, id, *field, products, false).is_ok()
        {
            check_one(&now, id, *field, products, !has_new_source)?;
        }
    }
    Ok(())
}

/// A card removed or of another version is accepted: the card that uses it says so when read.
/// Without `is_edited`, the member changed another card, and the message names this one.
pub fn check_one(
    references: &References,
    id: Uuid,
    field: CardField,
    products: &HashMap<Uuid, Product>,
    is_edited: bool,
) -> Result<(), DomainError> {
    let title = |id| references.title(id);
    let message = match references.resolve(id) {
        Ok(card) => {
            return check_percent(&card, field, products).map_err(|error| {
                if is_edited {
                    return error;
                }
                let title = title(id);
                invalid(
                    field.format,
                    &format!(
                        "Com esta mudança, o card {title} não pode mais ser porcentagem. Mude o formato dele."
                    ),
                )
            });
        }
        Err(Unusable::Removed | Unusable::Unsupported) => return Ok(()),
        Err(Unusable::TooDeep) if is_edited => return Err(too_deep(field.formula)),
        Err(Unusable::TooDeep) => {
            let title = title(id);
            format!(
                "Com esta mudança, a conta do card {title} tem parênteses ou funções demais. Simplifique uma das contas."
            )
        }
        Err(Unusable::TooManyNumbers) if is_edited => return Err(too_many_numbers(field.formula)),
        Err(Unusable::TooManyNumbers) => {
            let title = title(id);
            format!(
                "Com esta mudança, a conta do card {title} passa de 12 números. Use menos números em uma das contas."
            )
        }
        Err(Unusable::SeveralValues(used)) if !is_edited => format!(
            "Com esta mudança, o card {} usa {}, que mostra mais de um valor. Escolha um card com um valor só.",
            title(id),
            title(used)
        ),
        Err(Unusable::SeveralValues(used)) => format!(
            "{} mostra mais de um valor. Escolha um card com um valor só.",
            title(used)
        ),
        Err(Unusable::Circle(used)) if !is_edited => format!(
            "Com esta mudança, a conta do card {} ficaria dando voltas com {}.",
            title(id),
            title(used)
        ),
        Err(Unusable::Circle(used)) => format!(
            "Este card já depende de {}. A conta ficaria dando voltas.",
            title(used)
        ),
    };
    Err(invalid(field.formula, &message))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::fixtures::{card, layout, used};
    use crate::enterprise::value_objects::card_field::PREVIEW;

    #[test]
    fn a_circle_made_by_another_card_names_both() {
        let (mut one, mut other) = (card(json!({ "const": "1" })), card(json!({ "const": "1" })));
        one["title"] = json!("Caixa");
        other["title"] = json!("Metade");
        one["formula"] = used(&other);
        other["formula"] = used(&one);
        let layout = layout(&[one, other]);
        let board = layout.board();
        let references = References::new(&board, &|_| false);
        let id = layout.cards()[0].id();

        let refusal = |is_edited| {
            check_one(&references, id, PREVIEW, &HashMap::new(), is_edited)
                .unwrap_err()
                .to_string()
        };

        assert!(refusal(true).contains("Este card já depende de Metade."));
        assert!(
            refusal(false).contains(
                "Com esta mudança, a conta do card Caixa ficaria dando voltas com Metade."
            )
        );
    }
}
