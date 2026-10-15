use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::normalized_name::NormalizedName;
use crate::enterprise::value_objects::text::{PRODUCT_CODE, PRODUCT_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductAlias {
    id: Uuid,
    company_id: Uuid,
    scale_id: Uuid,
    external_id: String,
    name: Option<String>,
    normalized_name: NormalizedName,
    product_id: Option<Uuid>,
    created_at: DateTime<Utc>,
}

pub struct ProductAliasRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub name: Option<String>,
    pub product_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

impl ProductAlias {
    pub fn new(
        company_id: Uuid,
        scale_id: Uuid,
        external_id: &str,
        name: Option<&str>,
    ) -> Result<Self, DomainError> {
        let name = PRODUCT_NAME.optional(name)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            scale_id,
            external_id: PRODUCT_CODE.required(external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            product_id: None,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: ProductAliasRecord) -> Result<Self, DomainError> {
        let name = PRODUCT_NAME.optional(record.name.as_deref())?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            scale_id: record.scale_id,
            external_id: PRODUCT_CODE.required(&record.external_id)?,
            normalized_name: NormalizedName::new(name.as_deref().unwrap_or_default()),
            name,
            product_id: record.product_id,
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

    pub fn product_id(&self) -> Option<Uuid> {
        self.product_id
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    #[cfg(test)]
    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        let name = PRODUCT_NAME.required(name)?;
        self.normalized_name = NormalizedName::new(&name);
        self.name = Some(name);
        Ok(())
    }

    pub fn relink(&mut self, product_id: Option<Uuid>) {
        self.product_id = product_id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_alias_is_unlinked_with_a_searchable_name() {
        let alias =
            ProductAlias::new(Uuid::now_v7(), Uuid::now_v7(), "3", Some("MILHO EM GRÃO")).unwrap();

        assert_eq!(alias.product_id(), None);
        assert_eq!(alias.normalized_name().as_str(), "milho em grao");
    }

    #[test]
    fn requires_a_code_but_not_a_name() {
        assert!(ProductAlias::new(Uuid::now_v7(), Uuid::now_v7(), " ", Some("Soja")).is_err());
        assert_eq!(
            ProductAlias::new(Uuid::now_v7(), Uuid::now_v7(), "3", Some(" "))
                .unwrap()
                .name(),
            None
        );
    }

    #[test]
    fn links_and_unlinks_a_product() {
        let mut alias =
            ProductAlias::new(Uuid::now_v7(), Uuid::now_v7(), "3", Some("Soja")).unwrap();
        let product_id = Uuid::now_v7();

        alias.relink(Some(product_id));
        assert_eq!(alias.product_id(), Some(product_id));
        alias.relink(None);
        assert_eq!(alias.product_id(), None);
    }
}
