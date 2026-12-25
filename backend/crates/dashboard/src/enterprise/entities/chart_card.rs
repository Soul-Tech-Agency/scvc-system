use serde_json::{Map, Value};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::card_field::CardField;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::formula::invalid;
use crate::enterprise::value_objects::presentation::{
    CHART_BOUNDS, Grid, stored_grid, stored_model, stored_phone, unaccepted,
};
use crate::enterprise::value_objects::ready_chart::ReadyChart;

pub const CHART: &str = "chart";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartCard {
    id: Uuid,
    title: CardTitle,
    width: u8,
    ready: ReadyChart,
    presentation: Map<String, Value>,
}

impl ChartCard {
    pub fn new(
        id: Uuid,
        title: CardTitle,
        width: i64,
        ready: ReadyChart,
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
            ready,
            presentation: Map::new(),
        })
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

    pub fn ready(&self) -> &ReadyChart {
        &self.ready
    }

    pub fn presentation(&self) -> &Map<String, Value> {
        &self.presentation
    }

    pub(super) fn presentation_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.presentation
    }

    pub fn grid(&self) -> Option<Grid> {
        stored_grid(&self.presentation, CHART_BOUNDS)
    }

    pub fn model(&self) -> Option<&str> {
        stored_model(&self.presentation)
    }

    pub fn phone(&self) -> Option<u16> {
        stored_phone(&self.presentation)
    }

    /// The stored fields of the presentation that this build does not accept.
    pub fn unaccepted(&self) -> impl Iterator<Item = &str> {
        unaccepted(&self.presentation, CHART_BOUNDS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_has_1_to_3_columns() {
        let chart = |width| {
            ChartCard::new(
                Uuid::now_v7(),
                CardTitle::suggested("Saldo por conta"),
                width,
                ReadyChart::BalanceByAccount,
                CardField::at(1),
            )
        };

        for width in [1, 2, 3] {
            assert_eq!(i64::from(chart(width).unwrap().width()), width);
        }
        for width in [-1, 0, 4, 258] {
            assert!(matches!(
                chart(width),
                Err(DomainError::Invalid {
                    field: "cards/1/width",
                    ..
                })
            ));
        }
    }
}
