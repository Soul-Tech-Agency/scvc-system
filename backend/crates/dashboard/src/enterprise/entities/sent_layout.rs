use std::collections::{HashMap, HashSet};

use shared_kernel::DomainError;
use uuid::Uuid;

use super::card::{Card, Layout, Slot, check_ids, drop_taken_places, too_many_cards};
use super::chart_card::ChartCard;
use super::unsupported_card::UnsupportedCard;
use crate::enterprise::value_objects::card_field::{CardField, MAX_CARDS};
use crate::enterprise::value_objects::formula::invalid;
use crate::enterprise::value_objects::presentation::{Grid, SentPresentation};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SentCard {
    Readable(Card),
    Chart(ChartCard),
    Unsupported(Uuid),
}

impl SentCard {
    pub fn id(&self) -> Uuid {
        match self {
            Self::Readable(card) => card.id(),
            Self::Chart(card) => card.id(),
            Self::Unsupported(id) => *id,
        }
    }
}

#[derive(Debug)]
pub enum MergeError {
    /// An unsupported card is not stored, or a readable one would take its place.
    Mismatch,
    /// A card sent or removed as unsupported is one this build reads.
    Outdated,
    Refused(DomainError),
}

/// The cards a member sends, and the unsupported ones the member removes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentLayout {
    cards: Vec<SentCard>,
    removed: Vec<Uuid>,
    presentations: HashMap<Uuid, SentPresentation>,
}

impl SentLayout {
    pub fn new(cards: Vec<SentCard>, removed: Vec<Uuid>) -> Result<Self, DomainError> {
        if cards.len() > MAX_CARDS {
            return Err(too_many_cards());
        }
        check_ids(cards.iter().map(SentCard::id))?;
        Ok(Self {
            cards,
            removed,
            presentations: HashMap::new(),
        })
    }

    /// What was sent of how each card, by its id, is shown.
    pub fn with_presentations(self, presentations: HashMap<Uuid, SentPresentation>) -> Self {
        Self {
            presentations,
            ..self
        }
    }

    /// The number cards with the position each was sent in.
    pub fn readable(&self) -> impl Iterator<Item = (usize, &Card)> + Clone {
        self.cards
            .iter()
            .enumerate()
            .filter_map(|(index, card)| match card {
                SentCard::Readable(card) => Some((index, card)),
                SentCard::Chart(_) | SentCard::Unsupported(_) => None,
            })
    }

    /// Every unsupported card of `stored` stays, unchanged: in the position sent, or, when it
    /// was not sent, after the card it followed. Only one in `removed` leaves. What was not sent
    /// of a card's presentation stays as it is stored. A place sent wins over one kept, which is
    /// dropped; two sent never overlap.
    pub fn over(mut self, stored: &Layout) -> Result<Layout, MergeError> {
        let mut kept: HashMap<Uuid, UnsupportedCard> = stored
            .slots()
            .iter()
            .filter_map(|slot| match slot {
                Slot::Unsupported(card) => Some((card.id(), card.clone())),
                Slot::Readable(_) | Slot::Chart(_) => None,
            })
            .collect();
        let missing = |id: Uuid| {
            let is_read = stored
                .slots()
                .iter()
                .any(|slot| slot.id() == id && !matches!(slot, Slot::Unsupported(_)));
            if is_read {
                MergeError::Outdated
            } else {
                MergeError::Mismatch
            }
        };
        for id in &self.removed {
            kept.remove(id).ok_or_else(|| missing(*id))?;
        }
        let mut slots = Vec::with_capacity(self.cards.len());
        let presentation = |id: Uuid| {
            stored
                .slot(id)
                .and_then(Slot::presentation)
                .cloned()
                .unwrap_or_default()
        };
        let mut placed: Vec<Grid> = Vec::new();
        let mut placed_ids = HashSet::new();
        for (index, card) in self.cards.into_iter().enumerate() {
            let sent_as_read = !matches!(card, SentCard::Unsupported(_));
            if sent_as_read && kept.contains_key(&card.id()) {
                return Err(MergeError::Mismatch);
            }
            if stored
                .slot(card.id())
                .is_some_and(|slot| changes_kind(slot, &card))
            {
                return Err(MergeError::Refused(invalid(
                    CardField::at(index).kind,
                    "Um card de número não vira gráfico, nem um gráfico vira número.",
                )));
            }
            let mut slot = match card {
                SentCard::Readable(card) => {
                    let presentation = presentation(card.id());
                    Slot::Readable(card.with_presentation(presentation))
                }
                SentCard::Chart(card) => {
                    let presentation = presentation(card.id());
                    Slot::Chart(card.with_presentation(presentation))
                }
                SentCard::Unsupported(id) => {
                    Slot::Unsupported(kept.remove(&id).ok_or_else(|| missing(id))?)
                }
            };
            let sent = self.presentations.remove(&slot.id()).unwrap_or_default();
            if let Some(cells) = sent.grid {
                let grid = Grid::new(cells, slot.bounds())
                    .filter(|grid| !placed.iter().any(|other| other.overlaps(*grid)))
                    .ok_or_else(|| misplaced(&slot, index))?;
                slot.place(grid);
                placed.push(grid);
                placed_ids.insert(slot.id());
            }
            slot.present(sent);
            slots.push(slot);
        }
        let mut next = 0;
        for slot in stored.slots() {
            if let Some(index) = slots.iter().position(|sent| sent.id() == slot.id()) {
                next = index + 1;
            } else if let Some(card) = kept.remove(&slot.id()) {
                slots.insert(next, Slot::Unsupported(card));
                next += 1;
            }
        }
        drop_taken_places(&mut slots, &placed_ids);
        Layout::restore(slots).map_err(MergeError::Refused)
    }
}

fn misplaced(slot: &Slot, index: usize) -> MergeError {
    let title = slot.title().unwrap_or_else(|| "sem título".to_string());
    MergeError::Refused(invalid(
        CardField::at(index).grid,
        &format!(
            "O card {title} não cabe nesse lugar ou nesse tamanho. Mude o lugar ou o tamanho e salve de novo."
        ),
    ))
}

fn changes_kind(stored: &Slot, sent: &SentCard) -> bool {
    matches!(
        (stored, sent),
        (Slot::Readable(_), SentCard::Chart(_)) | (Slot::Chart(_), SentCard::Readable(_))
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::value_objects::amount::Constant;
    use crate::enterprise::value_objects::card_title::CardTitle;
    use crate::enterprise::value_objects::formula::Formula;
    use crate::enterprise::value_objects::ready_chart::ReadyChart;

    fn readable() -> Card {
        Card::suggested("Meta", Formula::Constant(Constant::parse("1").unwrap()))
    }

    fn unsupported() -> UnsupportedCard {
        let id = Uuid::now_v7();
        UnsupportedCard::new(id, json!({ "id": id, "kind": "chart", "months": 6 }))
    }

    fn sent(cards: &[&Slot], removed: &[&Slot]) -> SentLayout {
        let cards = cards
            .iter()
            .map(|slot| match slot {
                Slot::Readable(card) => SentCard::Readable(card.clone()),
                Slot::Chart(card) => SentCard::Chart(card.clone()),
                Slot::Unsupported(card) => SentCard::Unsupported(card.id()),
            })
            .collect();
        SentLayout::new(cards, removed.iter().map(|slot| slot.id()).collect()).unwrap()
    }

    fn stored() -> (Layout, [Slot; 4]) {
        let slots = [
            Slot::Readable(readable()),
            Slot::Unsupported(unsupported()),
            Slot::Unsupported(unsupported()),
            Slot::Readable(readable()),
        ];
        (Layout::restore(slots.to_vec()).unwrap(), slots)
    }

    fn assert_saved(sent: SentLayout, stored: &Layout, expected: &[&Slot]) {
        let saved = sent.over(stored).unwrap();
        assert_eq!(saved.slots().iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn an_unsupported_card_goes_to_the_position_sent() {
        let (layout, [a, x, y, b]) = stored();

        assert_saved(sent(&[&y, &b, &x, &a], &[]), &layout, &[&y, &b, &x, &a]);
    }

    #[test]
    fn one_that_was_not_sent_goes_back_after_the_card_it_followed() {
        let (layout, [a, x, y, b]) = stored();

        assert_saved(sent(&[&a, &b], &[]), &layout, &[&a, &x, &y, &b]);
        assert_saved(sent(&[&b, &a], &[]), &layout, &[&b, &a, &x, &y]);
        assert_saved(sent(&[&b], &[]), &layout, &[&x, &y, &b]);
        assert_saved(sent(&[&y, &a], &[]), &layout, &[&y, &a, &x]);
        assert_saved(sent(&[], &[]), &layout, &[&x, &y]);
    }

    #[test]
    fn only_the_one_named_in_the_removal_leaves() {
        let (layout, [a, x, y, b]) = stored();

        assert_saved(sent(&[&a, &y, &b], &[&x]), &layout, &[&a, &y, &b]);
        assert_saved(sent(&[&a, &b], &[&x]), &layout, &[&a, &y, &b]);
        assert_saved(sent(&[], &[&x, &y]), &layout, &[]);
    }

    #[test]
    fn an_id_that_is_not_stored_or_is_named_twice_is_a_mismatch() {
        let (layout, [_, x, _, _]) = stored();
        let forged = Slot::Unsupported(unsupported());

        for sent in [
            sent(&[&forged], &[]),
            sent(&[], &[&forged]),
            sent(&[&x], &[&x]),
            sent(&[], &[&x, &x]),
        ] {
            assert!(matches!(sent.over(&layout), Err(MergeError::Mismatch)));
        }
    }

    #[test]
    fn a_card_sent_or_removed_as_unsupported_that_is_read_is_outdated() {
        let (layout, [a, _, _, _]) = stored();
        let as_unsupported = SentLayout::new(vec![SentCard::Unsupported(a.id())], vec![]).unwrap();

        for sent in [as_unsupported, sent(&[], &[&a])] {
            assert!(matches!(sent.over(&layout), Err(MergeError::Outdated)));
        }
    }

    #[test]
    fn a_card_never_changes_between_number_and_chart() {
        let number = readable();
        let chart = ChartCard::new(
            number.id(),
            CardTitle::suggested("Saldo por conta"),
            2,
            ReadyChart::BalanceByAccount,
            CardField::at(0),
        )
        .unwrap();
        let (number, chart) = (Slot::Readable(number), Slot::Chart(chart));

        for (stored, other) in [(&number, &chart), (&chart, &number)] {
            let layout = Layout::restore(vec![stored.clone()]).unwrap();
            assert_saved(sent(&[stored], &[]), &layout, &[stored]);
            let before = Slot::Readable(readable());
            assert!(matches!(
                sent(&[&before, other], &[]).over(&layout),
                Err(MergeError::Refused(DomainError::Invalid {
                    field: "cards/1/kind",
                    ..
                }))
            ));
        }
    }

    #[test]
    fn a_readable_card_may_reuse_the_id_of_one_removed_in_the_same_save() {
        let card = readable();
        let slot = Slot::Unsupported(UnsupportedCard::new(card.id(), json!({})));
        let layout = Layout::restore(vec![slot]).unwrap();
        let sent =
            SentLayout::new(vec![SentCard::Readable(card.clone())], vec![card.id()]).unwrap();

        assert_saved(sent, &layout, &[&Slot::Readable(card)]);
    }

    #[test]
    fn a_readable_card_does_not_take_the_place_of_an_unsupported_one() {
        let card = readable();
        let slot = Slot::Unsupported(UnsupportedCard::new(card.id(), json!({})));
        let layout = Layout::restore(vec![slot]).unwrap();
        let sent = SentLayout::new(vec![SentCard::Readable(card)], vec![]).unwrap();

        assert!(matches!(sent.over(&layout), Err(MergeError::Mismatch)));
    }

    #[test]
    fn a_save_with_no_room_for_the_card_it_left_out_is_refused() {
        let (layout, _) = stored();
        let cards = (0..23).map(|_| SentCard::Readable(readable())).collect();

        assert!(matches!(
            SentLayout::new(cards, vec![]).unwrap().over(&layout),
            Err(MergeError::Refused(DomainError::Invalid {
                field: "cards",
                ..
            }))
        ));
    }
}
