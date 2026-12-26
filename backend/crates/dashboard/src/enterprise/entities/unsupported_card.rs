use serde_json::{Map, Value};
use uuid::Uuid;

use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::presentation::{GRID, GRID_BOUNDS, Grid, PHONE, phone_order};

/// A stored card this build cannot read, kept as it was stored. Only its place changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedCard {
    id: Uuid,
    stored: Value,
}

impl UnsupportedCard {
    pub fn new(id: Uuid, stored: Value) -> Self {
        Self { id, stored }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn stored(&self) -> &Value {
        &self.stored
    }

    pub(super) fn stored_mut(&mut self) -> Option<&mut Map<String, Value>> {
        self.stored.as_object_mut()
    }

    pub fn grid(&self) -> Option<Grid> {
        Grid::read(self.stored.get(GRID)?, GRID_BOUNDS)
    }

    pub fn phone(&self) -> Option<u16> {
        phone_order(self.stored.get(PHONE)?.as_i64()?)
    }

    pub fn title(&self) -> Option<String> {
        let title = CardTitle::suggested(self.stored.get("title")?.as_str()?);
        Some(title.as_str().to_string()).filter(|title| !title.is_empty())
    }

    pub fn width(&self) -> Option<u8> {
        u8::try_from(self.stored.get("width")?.as_u64()?)
            .ok()
            .filter(|width| (1..=3).contains(width))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn shows_the_title_and_the_width_only_when_they_can_be_read() {
        let card = |stored: Value| UnsupportedCard::new(Uuid::now_v7(), stored);

        let chart = card(json!({ "title": " Vendas\u{202E} ", "width": 2 }));
        assert_eq!(chart.title().as_deref(), Some("Vendas"));
        assert_eq!(chart.width(), Some(2));
        for stored in [
            json!({}),
            json!({ "title": 1, "width": "2" }),
            json!({ "title": "  ", "width": 4 }),
            json!({ "title": null, "width": -1 }),
        ] {
            let card = card(stored);
            assert_eq!((card.title(), card.width()), (None, None), "{card:?}");
        }
    }
}
