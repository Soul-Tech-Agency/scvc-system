pub mod get;
pub mod list;
pub mod update;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::quality_standard::{QualityItemDraft, QualityItems};
use crate::enterprise::value_objects::quality_limit::QualityLimitParts;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityItemInput {
    pub name: String,
    pub kind: String,
    pub value: Option<Decimal>,
    pub unit: Option<String>,
    pub allowed: Option<bool>,
    pub text: Option<String>,
}

pub fn quality_items(
    field: &'static str,
    inputs: &[QualityItemInput],
) -> Result<QualityItems, DomainError> {
    let drafts: Vec<QualityItemDraft<'_>> = inputs
        .iter()
        .map(|input| QualityItemDraft {
            name: &input.name,
            limit: QualityLimitParts {
                kind: &input.kind,
                value: input.value,
                unit: input.unit.as_deref(),
                allowed: input.allowed,
                text: input.text.as_deref(),
            },
        })
        .collect();
    QualityItems::new(field, &drafts)
}

pub fn items_json(items: &QualityItems) -> Value {
    Value::Array(
        items
            .items()
            .iter()
            .map(|item| {
                let limit = item.limit();
                json!({
                    "position": item.position(),
                    "name": item.name(),
                    "kind": limit.kind().as_str(),
                    "max_value": limit.max_value().map(|value| value.to_string()),
                    "unit": limit.unit().map(|unit| unit.as_str()),
                    "allowed": limit.allowed(),
                    "text": limit.text(),
                })
            })
            .collect(),
    )
}

pub fn personal_paths(prefix: &str, lists: &[&QualityItems]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for list in lists {
        for (index, item) in list.items().iter().enumerate() {
            let mut found = vec![format!("{prefix}/{index}/name")];
            if item.limit().text().is_some() {
                found.push(format!("{prefix}/{index}/text"));
            }
            for path in found {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
    }
    paths
}

pub fn standard_json(product_id: Uuid, items: &QualityItems) -> Value {
    json!({
        "product_id": product_id,
        "items": items_json(items),
    })
}

#[cfg(test)]
pub(crate) mod testing {
    use std::str::FromStr;

    use rust_decimal::Decimal;
    use uuid::Uuid;

    use super::{QualityItemInput, quality_items};
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::entities::quality_standard::{
        CONTRACT_FIELD, ContractQuality, QualityItems, QualityStandard,
    };

    pub fn seed_contract_items(
        kit: &Kit,
        contract: &Contract,
        inputs: &[QualityItemInput],
    ) -> QualityItems {
        let items = quality_items(CONTRACT_FIELD, inputs).unwrap();
        let quality = ContractQuality::new(contract, items.clone()).unwrap();
        kit.store
            .seed(|state| state.contract_qualities.push(quality));
        items
    }

    pub fn seed_foreign_standard(
        kit: &Kit,
        product_id: Uuid,
        inputs: &[QualityItemInput],
    ) -> QualityStandard {
        let standard = QualityStandard::new(
            Uuid::now_v7(),
            product_id,
            quality_items("items", inputs).unwrap(),
        );
        kit.store
            .seed(|state| state.quality_standards.push(standard.clone()));
        standard
    }

    pub fn seed_standard(
        kit: &Kit,
        product_id: Uuid,
        inputs: &[QualityItemInput],
    ) -> QualityStandard {
        let standard = QualityStandard::new(
            kit.company_id,
            product_id,
            quality_items("items", inputs).unwrap(),
        );
        kit.store
            .seed(|state| state.quality_standards.push(standard.clone()));
        standard
    }

    pub fn maximum(name: &str, value: &str, unit: &str) -> QualityItemInput {
        QualityItemInput {
            name: name.to_string(),
            kind: "maximum".to_string(),
            value: Some(Decimal::from_str(value).unwrap()),
            unit: Some(unit.to_string()),
            allowed: None,
            text: None,
        }
    }

    pub fn yes_no(name: &str, allowed: bool) -> QualityItemInput {
        QualityItemInput {
            name: name.to_string(),
            kind: "yes_no".to_string(),
            value: None,
            unit: None,
            allowed: Some(allowed),
            text: None,
        }
    }

    pub fn text(name: &str, text: &str) -> QualityItemInput {
        QualityItemInput {
            name: name.to_string(),
            kind: "text".to_string(),
            value: None,
            unit: None,
            allowed: None,
            text: Some(text.to_string()),
        }
    }

    pub fn soybean_standard() -> Vec<QualityItemInput> {
        vec![
            maximum("Umidade", "14.00", "percent"),
            maximum("Matérias estranhas e impurezas", "0.00", "percent"),
            maximum("Ardidos e avariados (total)", "8.00", "percent"),
            yes_no("Insetos vivos", false),
            text("Tipo de produto", "Declarado Intacta"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{maximum, soybean_standard, text};
    use super::*;

    #[test]
    fn the_audit_shape_carries_each_limit_and_marks_names_and_texts() {
        let items = quality_items("items", &soybean_standard()).unwrap();

        let value = items_json(&items);

        assert_eq!(value[0]["name"], "Umidade");
        assert_eq!(value[0]["kind"], "maximum");
        assert_eq!(value[0]["max_value"], "14");
        assert_eq!(value[0]["unit"], "percent");
        assert_eq!(value[3]["allowed"], false);
        assert_eq!(value[4]["text"], "Declarado Intacta");
        assert_eq!(
            personal_paths("/items", &[&items]),
            [
                "/items/0/name",
                "/items/1/name",
                "/items/2/name",
                "/items/3/name",
                "/items/4/name",
                "/items/4/text",
            ]
        );
    }

    #[test]
    fn the_paths_cover_both_lists_once() {
        let before = quality_items("items", &[maximum("Umidade", "14", "percent")]).unwrap();
        let after = quality_items(
            "items",
            &[
                text("Tipo de produto", "Declarado Intacta"),
                maximum("Umidade", "13", "percent"),
            ],
        )
        .unwrap();

        assert_eq!(
            personal_paths("/quality_items", &[&before, &after]),
            [
                "/quality_items/0/name",
                "/quality_items/0/text",
                "/quality_items/1/name",
            ]
        );
    }
}
