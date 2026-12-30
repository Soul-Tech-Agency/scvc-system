use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::text::{DISCOUNT_CODE, DISCOUNT_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscountAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    normalized_name: NormalizedName,
    moisture: bool,
    impurity: bool,
    created_at: DateTime<Utc>,
}

pub struct DiscountAliasRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub name: Option<String>,
    pub moisture: bool,
    pub impurity: bool,
    pub created_at: DateTime<Utc>,
}

impl DiscountAlias {
    pub fn new(
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        name: Option<&str>,
    ) -> Result<Self, DomainError> {
        let name = DISCOUNT_NAME.optional(name)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            scale_id,
            external_id: DISCOUNT_CODE.required(external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            moisture: false,
            impurity: false,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: DiscountAliasRecord) -> Result<Self, DomainError> {
        let name = DISCOUNT_NAME.optional(record.name.as_deref())?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            scale_id: record.scale_id,
            external_id: DISCOUNT_CODE.required(&record.external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            moisture: record.moisture,
            impurity: record.impurity,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn scale_id(&self) -> Uuid {
        self.scale_id
    }

    pub fn external_id(&self) -> &str {
        &self.external_id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn normalized_name(&self) -> &NormalizedName {
        &self.normalized_name
    }

    pub fn moisture(&self) -> bool {
        self.moisture
    }

    pub fn impurity(&self) -> bool {
        self.impurity
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn mark(&mut self, moisture: bool, impurity: bool) -> Result<(), DomainError> {
        if moisture && impurity {
            return Err(DomainError::Rule {
                code: "discount_mark_conflict",
                message: "Um desconto não pode ser umidade e impureza ao mesmo tempo.".to_string(),
            });
        }
        self.moisture = moisture;
        self.impurity = impurity;
        Ok(())
    }

    #[cfg(test)]
    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = DISCOUNT_NAME.required(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = Some(name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_alias_keeps_the_code_and_a_searchable_name() {
        let alias =
            DiscountAlias::new(Uuid::now_v7(), Uuid::now_v7(), "1", Some("Umidade Ñ")).unwrap();

        assert_eq!(alias.external_id(), "1");
        assert_eq!(alias.normalized_name().as_str(), "umidade n");
        assert!(!alias.moisture());
        assert!(!alias.impurity());
    }

    #[test]
    fn a_code_is_never_moisture_and_impurity_at_once() {
        let mut alias = DiscountAlias::new(Uuid::now_v7(), Uuid::now_v7(), "2", None).unwrap();
        alias.mark(false, true).unwrap();

        assert!(matches!(
            alias.mark(true, true),
            Err(DomainError::Rule {
                code: "discount_mark_conflict",
                ..
            })
        ));
        assert!(alias.impurity() && !alias.moisture());
        alias.mark(true, false).unwrap();
        assert!(alias.moisture() && !alias.impurity());
    }

    #[test]
    fn requires_a_code() {
        assert!(matches!(
            DiscountAlias::new(Uuid::now_v7(), Uuid::now_v7(), "", Some("Umidade")),
            Err(DomainError::Invalid {
                field: "discounts.external_id",
                ..
            })
        ));
    }
}
