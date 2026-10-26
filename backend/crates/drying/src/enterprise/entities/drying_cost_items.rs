use std::sync::LazyLock;

use shared_kernel::DomainError;
use uuid::Uuid;

pub const MAX_ITEMS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DryingCostItem {
    pub category_id: Uuid,
    pub share: i16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryingCostItems {
    company_id: Uuid,
    items: Vec<DryingCostItem>,
}

fn leak(text: String) -> &'static str {
    text.leak()
}

fn item_field(index: usize, field: usize) -> &'static str {
    static FIELDS: LazyLock<Vec<[&'static str; 2]>> = LazyLock::new(|| {
        (0..MAX_ITEMS)
            .map(|index| {
                [
                    leak(format!("items.{index}.category_id")),
                    leak(format!("items.{index}.share")),
                ]
            })
            .collect()
    });
    FIELDS.get(index).map_or("items", |fields| fields[field])
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

impl DryingCostItems {
    pub fn new(company_id: Uuid, items: &[(Uuid, i32)]) -> Result<Self, DomainError> {
        if items.len() > MAX_ITEMS {
            return Err(invalid(
                "items",
                "Informe no máximo 50 categorias no custo da secagem.",
            ));
        }
        let mut accepted: Vec<DryingCostItem> = Vec::with_capacity(items.len());
        for (index, (category_id, share)) in items.iter().enumerate() {
            let share = i16::try_from(*share)
                .ok()
                .filter(|share| (1..=100).contains(share))
                .ok_or_else(|| {
                    invalid(item_field(index, 1), "Informe um percentual entre 1 e 100.")
                })?;
            if accepted.iter().any(|item| item.category_id == *category_id) {
                return Err(invalid(
                    item_field(index, 0),
                    "Esta categoria já está no custo.",
                ));
            }
            accepted.push(DryingCostItem {
                category_id: *category_id,
                share,
            });
        }
        Ok(Self {
            company_id,
            items: accepted,
        })
    }

    pub fn restore(company_id: Uuid, items: Vec<DryingCostItem>) -> Self {
        Self { company_id, items }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn items(&self) -> &[DryingCostItem] {
        &self.items
    }

    pub fn category_ids(&self) -> Vec<Uuid> {
        self.items.iter().map(|item| item.category_id).collect()
    }

    pub fn contains(&self, category_id: Uuid) -> bool {
        self.items
            .iter()
            .any(|item| item.category_id == category_id)
    }

    pub fn not_an_expense(index: usize) -> DomainError {
        invalid(
            item_field(index, 0),
            "Só categorias de despesa entram no custo da secagem.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of(result: Result<DryingCostItems, DomainError>) -> (&'static str, String) {
        match result {
            Err(DomainError::Invalid { field, message }) => (field, message),
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn keeps_the_items_in_the_order_given() {
        let (lenha, energia) = (Uuid::now_v7(), Uuid::now_v7());

        let items = DryingCostItems::new(Uuid::now_v7(), &[(lenha, 100), (energia, 80)]).unwrap();

        assert_eq!(
            items.items(),
            [
                DryingCostItem {
                    category_id: lenha,
                    share: 100
                },
                DryingCostItem {
                    category_id: energia,
                    share: 80
                },
            ]
        );
        assert!(
            DryingCostItems::new(Uuid::now_v7(), &[])
                .unwrap()
                .items()
                .is_empty()
        );
    }

    #[test]
    fn a_share_outside_1_to_100_names_its_item() {
        for share in [0, 101, -1, 70_000] {
            assert_eq!(
                field_of(DryingCostItems::new(
                    Uuid::now_v7(),
                    &[(Uuid::now_v7(), 50), (Uuid::now_v7(), share)]
                )),
                (
                    "items.1.share",
                    "Informe um percentual entre 1 e 100.".to_string()
                )
            );
        }
        assert!(DryingCostItems::new(Uuid::now_v7(), &[(Uuid::now_v7(), 1)]).is_ok());
    }

    #[test]
    fn a_category_twice_is_refused() {
        let lenha = Uuid::now_v7();

        assert_eq!(
            field_of(DryingCostItems::new(
                Uuid::now_v7(),
                &[(lenha, 100), (Uuid::now_v7(), 10), (lenha, 50)]
            )),
            (
                "items.2.category_id",
                "Esta categoria já está no custo.".to_string()
            )
        );
    }

    #[test]
    fn holds_at_most_50_items() {
        let items: Vec<(Uuid, i32)> = (0..51).map(|_| (Uuid::now_v7(), 10)).collect();

        assert_eq!(
            field_of(DryingCostItems::new(Uuid::now_v7(), &items)).0,
            "items"
        );
        assert_eq!(
            DryingCostItems::new(Uuid::now_v7(), &items[..50])
                .unwrap()
                .items()
                .len(),
            50
        );
    }
}
