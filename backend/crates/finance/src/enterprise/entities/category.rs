use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::system_category::{SUGGESTED_CATEGORIES, SystemCategory};
use crate::enterprise::value_objects::text::NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    id: Uuid,
    company_id: Uuid,
    name: String,
    kind: CategoryKind,
    system_key: Option<SystemCategory>,
    is_payroll: bool,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct CategoryRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub kind: CategoryKind,
    pub system_key: Option<SystemCategory>,
    pub is_payroll: bool,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Category {
    pub fn new(company_id: Uuid, name: &str, kind: CategoryKind) -> Result<Self, DomainError> {
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            name: NAME.required(name)?,
            kind,
            system_key: None,
            is_payroll: false,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn system(company_id: Uuid, key: SystemCategory) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            name: key.name().to_string(),
            kind: key.kind(),
            system_key: Some(key),
            is_payroll: false,
            created_at: Utc::now(),
            deleted_at: None,
        }
    }

    pub fn system_beside(company_id: Uuid, key: SystemCategory) -> Self {
        Self {
            name: format!("{} (sistema)", key.name()),
            ..Self::system(company_id, key)
        }
    }

    pub fn can_become(&self, key: SystemCategory) -> bool {
        self.system_key.is_none() && self.kind == key.kind() && !self.is_removed()
    }

    pub fn become_system(&mut self, key: SystemCategory) {
        self.system_key = Some(key);
    }

    pub fn defaults(company_id: Uuid) -> Result<Vec<Self>, DomainError> {
        let mut categories: Vec<Self> = SystemCategory::EVERY
            .iter()
            .map(|key| Self::system(company_id, *key))
            .collect();
        for (name, kind) in SUGGESTED_CATEGORIES {
            categories.push(Self::new(company_id, name, kind)?);
        }
        Ok(categories)
    }

    pub fn restore(record: CategoryRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            kind: record.kind,
            system_key: record.system_key,
            is_payroll: record.is_payroll,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> CategoryKind {
        self.kind
    }

    pub fn system_key(&self) -> Option<SystemCategory> {
        self.system_key
    }

    /// "Categoria de folha" (ADR 0016 Decision 9): its titles' documents follow `payroll:read`.
    pub fn is_payroll(&self) -> bool {
        self.is_payroll
    }

    /// The owner's audited toggle; only an expense category can be a payroll one.
    pub fn mark_payroll(&mut self, is_payroll: bool) -> Result<(), DomainError> {
        if is_payroll && self.kind != CategoryKind::Expense {
            return Err(DomainError::Invalid {
                field: "is_payroll",
                message: "Só uma categoria de despesa pode ser de folha.".to_string(),
            });
        }
        self.is_payroll = is_payroll;
        Ok(())
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = NAME.required(name)?;
        Ok(())
    }

    pub fn remove(&mut self) -> Result<(), DomainError> {
        if self.system_key.is_some() {
            return Err(DomainError::Rule {
                code: "system_category",
                message: "Esta categoria é usada pelo sistema e não pode ser removida.".to_string(),
            });
        }
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_system_categories_and_the_suggestions() {
        let company_id = Uuid::now_v7();
        let defaults = Category::defaults(company_id).unwrap();
        let names: Vec<&str> = defaults.iter().map(Category::name).collect();

        assert_eq!(
            names,
            [
                "Compra de grão",
                "Venda de grão",
                "Frete",
                "Taxa de secagem e limpeza",
                "Comissão de corretagem",
                "Impostos retidos",
                "Energia",
                "Salários",
                "Combustível",
                "Manutenção",
                "Impostos",
                "Outras despesas",
                "Outras receitas",
            ]
        );
        assert_eq!(
            defaults
                .iter()
                .filter(|category| category.system_key().is_some())
                .count(),
            6
        );
        assert!(
            defaults
                .iter()
                .all(|category| category.company_id() == company_id)
        );
    }

    #[test]
    fn a_system_category_can_be_renamed_but_not_removed() {
        let mut category = Category::system(Uuid::now_v7(), SystemCategory::Freight);
        category.rename("Fretes").unwrap();

        assert_eq!(category.name(), "Fretes");
        assert!(matches!(
            category.remove(),
            Err(DomainError::Rule {
                code: "system_category",
                ..
            })
        ));
        assert!(!category.is_removed());
    }

    #[test]
    fn a_user_category_of_the_same_kind_can_become_a_system_one_added_later() {
        let company_id = Uuid::now_v7();
        let mut taxes =
            Category::new(company_id, "Impostos retidos", CategoryKind::Expense).unwrap();
        let income = Category::new(company_id, "Impostos retidos", CategoryKind::Income).unwrap();

        assert!(taxes.can_become(SystemCategory::WithheldTax));
        assert!(!income.can_become(SystemCategory::WithheldTax));
        taxes.become_system(SystemCategory::WithheldTax);
        assert_eq!(taxes.system_key(), Some(SystemCategory::WithheldTax));
        assert!(!taxes.can_become(SystemCategory::WithheldTax));
        let beside = Category::system_beside(company_id, SystemCategory::WithheldTax);
        assert_eq!(beside.name(), "Impostos retidos (sistema)");
        assert_eq!(beside.kind(), CategoryKind::Expense);
    }

    #[test]
    fn a_category_of_the_user_can_be_removed() {
        let mut category = Category::new(Uuid::now_v7(), "Energia", CategoryKind::Expense).unwrap();
        category.remove().unwrap();

        assert!(category.is_removed());
        assert!(Category::new(Uuid::now_v7(), " ", CategoryKind::Expense).is_err());
    }
}
