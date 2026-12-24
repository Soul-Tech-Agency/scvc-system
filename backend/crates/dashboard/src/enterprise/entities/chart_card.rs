use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::card_field::CardField;
use crate::enterprise::value_objects::card_title::CardTitle;
use crate::enterprise::value_objects::formula::invalid;
use crate::enterprise::value_objects::ready_chart::ReadyChart;

pub const CHART: &str = "chart";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartCard {
    id: Uuid,
    title: CardTitle,
    width: u8,
    ready: ReadyChart,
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
            .filter(|width| (2..=3).contains(width))
            .ok_or_else(|| invalid(field.width, "Gráficos ocupam 2 colunas ou a linha toda."))?;
        Ok(Self {
            id,
            title,
            width,
            ready,
        })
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

    pub fn ready(&self) -> &ReadyChart {
        &self.ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_has_2_or_3_columns() {
        let chart = |width| {
            ChartCard::new(
                Uuid::now_v7(),
                CardTitle::suggested("Saldo por conta"),
                width,
                ReadyChart::BalanceByAccount,
                CardField::at(1),
            )
        };

        for width in [2, 3] {
            assert_eq!(i64::from(chart(width).unwrap().width()), width);
        }
        for width in [-1, 0, 1, 4, 258] {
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
