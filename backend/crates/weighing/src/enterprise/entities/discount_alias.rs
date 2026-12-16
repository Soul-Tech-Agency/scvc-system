use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::discount_values::discount_unit;
use crate::enterprise::value_objects::manual_ticket::manual_discount_kind_name;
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
    unit: Option<String>,
    created_at: DateTime<Utc>,
}

pub struct DiscountAliasRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub name: Option<String>,
    pub moisture: bool,
    pub unit: Option<String>,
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
            unit: None,
            created_at: Utc::now(),
        })
    }

    pub fn new_manual_kind(
        company_id: Uuid,
        scale_id: Uuid,
        name: &str,
        moisture: bool,
        unit: Option<&str>,
    ) -> Result<Self, DomainError> {
        let unit = discount_unit(unit)?;
        let name = manual_discount_kind_name(name)?;
        let id = Uuid::now_v7();
        Ok(Self {
            id,
            company_id,
            scale_id,
            external_id: id.to_string(),
            normalized_name: NormalizedName::new(&name),
            name: Some(name),
            moisture,
            unit,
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
            unit: record.unit,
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

    pub fn unit(&self) -> Option<&str> {
        self.unit.as_deref()
    }

    pub fn change_unit(&mut self, unit: Option<&str>) -> Result<(), DomainError> {
        self.unit = discount_unit(unit)?;
        Ok(())
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn mark_moisture(&mut self, moisture: bool) {
        self.moisture = moisture;
    }

    pub fn rename_kind(&mut self, name: &str) -> Result<(), DomainError> {
        let name = manual_discount_kind_name(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = Some(name);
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
    }

    #[test]
    fn a_manual_kind_is_coded_by_its_own_id_and_searchable_by_its_name() {
        let kind = DiscountAlias::new_manual_kind(
            Uuid::now_v7(),
            Uuid::now_v7(),
            " Umidade ",
            true,
            Some(" % "),
        )
        .unwrap();

        assert_eq!(kind.external_id(), kind.id().to_string());
        assert_eq!(kind.name(), Some("Umidade"));
        assert_eq!(kind.normalized_name().as_str(), "umidade");
        assert!(kind.moisture());
        assert_eq!(kind.unit(), Some("%"));
    }

    #[test]
    fn a_scale_code_starts_without_a_unit_and_takes_one_or_clears_it() {
        let mut code =
            DiscountAlias::new(Uuid::now_v7(), Uuid::now_v7(), "1", Some("Umidade")).unwrap();
        assert_eq!(code.unit(), None);

        code.change_unit(Some("g/L")).unwrap();
        assert_eq!(code.unit(), Some("g/L"));
        code.change_unit(Some("   ")).unwrap();
        assert_eq!(code.unit(), None);
        assert!(matches!(
            code.change_unit(Some("12345678901")),
            Err(DomainError::Invalid { field: "unit", .. })
        ));
    }

    #[test]
    fn renaming_a_manual_kind_follows_the_name_rules() {
        let mut kind =
            DiscountAlias::new_manual_kind(Uuid::now_v7(), Uuid::now_v7(), "Umidade", false, None)
                .unwrap();

        kind.rename_kind("Impureza Ñ").unwrap();

        assert_eq!(kind.name(), Some("Impureza Ñ"));
        assert_eq!(kind.normalized_name().as_str(), "impureza n");
        assert!(matches!(
            kind.rename_kind("ab"),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert_eq!(kind.name(), Some("Impureza Ñ"));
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
