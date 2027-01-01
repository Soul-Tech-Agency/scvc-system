use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::quality_limit::{QualityLimit, QualityLimitParts};
use crate::enterprise::value_objects::text::{MAX_LENGTH, TextRules};

pub const MAX_ITEMS: usize = 50;
pub const CONTRACT_FIELD: &str = "quality_items";

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn name_rules(field: &'static str) -> TextRules {
    TextRules {
        field,
        missing: "Informe o nome do item.",
        invalid: "O nome do item tem caracteres inválidos.",
        too_long: "O nome do item deve ter no máximo 200 caracteres.",
        max: MAX_LENGTH,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityItem {
    position: i16,
    name: String,
    limit: QualityLimit,
}

impl QualityItem {
    pub fn position(&self) -> i16 {
        self.position
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn limit(&self) -> &QualityLimit {
        &self.limit
    }
}

#[derive(Debug, Clone, Copy)]
pub struct QualityItemDraft<'a> {
    pub name: &'a str,
    pub limit: QualityLimitParts<'a>,
}

type ReadLimit = fn(&'static str, QualityLimitParts<'_>) -> Result<QualityLimit, DomainError>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QualityItems(Vec<QualityItem>);

impl QualityItems {
    pub fn new(field: &'static str, drafts: &[QualityItemDraft<'_>]) -> Result<Self, DomainError> {
        Self::reading(field, drafts, QualityLimit::new)
    }

    /// Reads the saved items, also those whose text a newer version wrote.
    pub fn restore(drafts: &[QualityItemDraft<'_>]) -> Result<Self, DomainError> {
        Self::reading("items", drafts, QualityLimit::restore)
    }

    fn reading(
        field: &'static str,
        drafts: &[QualityItemDraft<'_>],
        read: ReadLimit,
    ) -> Result<Self, DomainError> {
        if drafts.len() > MAX_ITEMS {
            return Err(invalid(field, "O padrão pode ter no máximo 50 itens."));
        }
        let mut items: Vec<QualityItem> = Vec::with_capacity(drafts.len());
        for (position, draft) in (1_i16..).zip(drafts) {
            let name = name_rules(field).required(draft.name)?;
            let key = name.to_lowercase();
            if items.iter().any(|item| item.name.to_lowercase() == key) {
                return Err(invalid(field, "Este item já está no padrão."));
            }
            let limit = read(field, draft.limit)?;
            items.push(QualityItem {
                position,
                name,
                limit,
            });
        }
        Ok(Self(items))
    }

    pub fn items(&self) -> &[QualityItem] {
        &self.0
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityStandard {
    company_id: Uuid,
    product_id: Uuid,
    items: QualityItems,
}

impl QualityStandard {
    pub fn new(company_id: Uuid, product_id: Uuid, items: QualityItems) -> Self {
        Self {
            company_id,
            product_id,
            items,
        }
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn items(&self) -> &QualityItems {
        &self.items
    }

    pub fn into_items(self) -> QualityItems {
        self.items
    }

    pub fn is_removed(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractQuality {
    company_id: Uuid,
    contract_id: Uuid,
    items: QualityItems,
}

impl ContractQuality {
    pub fn check_kind(kind: ContractKind) -> Result<(), DomainError> {
        if kind == ContractKind::Sale {
            return Ok(());
        }
        Err(invalid(
            CONTRACT_FIELD,
            "Só contratos de venda têm padrão de classificação.",
        ))
    }

    pub fn new(contract: &Contract, items: QualityItems) -> Result<Self, DomainError> {
        Self::check_kind(contract.kind())?;
        Ok(Self {
            company_id: contract.company_id(),
            contract_id: contract.id(),
            items,
        })
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn contract_id(&self) -> Uuid {
        self.contract_id
    }

    pub fn items(&self) -> &QualityItems {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use rust_decimal::Decimal;

    use super::*;
    use crate::enterprise::entities::contract::ContractTerms;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    fn maximum(name: &str, value: i64) -> QualityItemDraft<'_> {
        QualityItemDraft {
            name,
            limit: QualityLimitParts {
                kind: "maximum",
                value: Some(Decimal::new(value, 2)),
                unit: Some("percent"),
                ..QualityLimitParts::default()
            },
        }
    }

    fn message_of(result: Result<QualityItems, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid { field, message }) => {
                assert_eq!(field, "items");
                message
            }
            other => panic!("expected invalid items, got {other:?}"),
        }
    }

    fn contract(kind: ContractKind) -> Contract {
        let date = |text: &str| text.parse::<NaiveDate>().unwrap();
        Contract::new(
            Uuid::now_v7(),
            ContractTerms {
                kind,
                partner_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                harvest_id: Uuid::now_v7(),
                quantity: Some(30_000_000),
                agreed_value: None,
                pricing: Pricing::Fixed(6_500),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-02-01"),
                delivery_until: date("2026-04-30"),
                notes: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn keeps_the_items_in_the_order_given_with_their_positions() {
        let items = QualityItems::new(
            "items",
            &[
                maximum(" Umidade ", 1_400),
                maximum("Matérias estranhas e impurezas", 0),
                maximum("Ardidos e avariados (total)", 800),
            ],
        )
        .unwrap();

        let listed: Vec<(i16, &str)> = items
            .items()
            .iter()
            .map(|item| (item.position(), item.name()))
            .collect();
        assert_eq!(
            listed,
            [
                (1, "Umidade"),
                (2, "Matérias estranhas e impurezas"),
                (3, "Ardidos e avariados (total)")
            ]
        );
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn an_empty_list_is_no_standard() {
        let items = QualityItems::new("items", &[]).unwrap();

        assert!(items.is_empty());
        assert!(QualityStandard::new(Uuid::now_v7(), Uuid::now_v7(), items).is_removed());
    }

    #[test]
    fn rejects_two_items_of_the_same_name_ignoring_case_and_spaces() {
        assert_eq!(
            message_of(QualityItems::new(
                "items",
                &[maximum("Umidade", 1_400), maximum("  UMIDADE", 1_300)],
            )),
            "Este item já está no padrão."
        );
        assert_eq!(
            message_of(QualityItems::new(
                "items",
                &[maximum("Ardidos", 800), maximum("ardidos", 800)],
            )),
            "Este item já está no padrão."
        );
    }

    #[test]
    fn rejects_an_item_without_a_name_with_a_control_character_or_too_long() {
        assert_eq!(
            message_of(QualityItems::new("items", &[maximum("  ", 1_400)])),
            "Informe o nome do item."
        );
        assert_eq!(
            message_of(QualityItems::new("items", &[maximum("Umi\tdade", 1_400)])),
            "O nome do item tem caracteres inválidos."
        );
        let long = "a".repeat(201);
        assert_eq!(
            message_of(QualityItems::new("items", &[maximum(&long, 1_400)])),
            "O nome do item deve ter no máximo 200 caracteres."
        );
        assert!(QualityItems::new("items", &[maximum(&"ã".repeat(200), 1_400)]).is_ok());
    }

    #[test]
    fn accepts_fifty_items_and_rejects_more() {
        let names: Vec<String> = (1..=51).map(|index| format!("Item {index}")).collect();
        let drafts: Vec<QualityItemDraft<'_>> =
            names.iter().map(|name| maximum(name, 100)).collect();

        assert_eq!(QualityItems::new("items", &drafts[..50]).unwrap().len(), 50);
        assert_eq!(
            message_of(QualityItems::new("items", &drafts)),
            "O padrão pode ter no máximo 50 itens."
        );
    }

    #[test]
    fn an_invalid_limit_names_the_field_of_the_list() {
        let result = QualityItems::new(CONTRACT_FIELD, &[maximum("Umidade", -1)]);

        assert!(matches!(
            result,
            Err(DomainError::Invalid {
                field: "quality_items",
                ..
            })
        ));
    }

    #[test]
    fn only_a_sale_contract_has_a_quality_standard() {
        let items = QualityItems::new(CONTRACT_FIELD, &[maximum("Umidade", 1_400)]).unwrap();
        let sale = contract(ContractKind::Sale);

        let quality = ContractQuality::new(&sale, items.clone()).unwrap();

        assert_eq!(quality.contract_id(), sale.id());
        assert_eq!(quality.company_id(), sale.company_id());
        assert_eq!(quality.items(), &items);
        assert!(matches!(
            ContractQuality::new(&contract(ContractKind::Purchase), items),
            Err(DomainError::Invalid {
                field: "quality_items",
                message,
            }) if message == "Só contratos de venda têm padrão de classificação."
        ));
    }
}
