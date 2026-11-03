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
    no_stock: bool,
    created_at: DateTime<Utc>,
}

pub struct ProductAliasRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub scale_id: Uuid,
    pub external_id: String,
    pub name: Option<String>,
    pub product_id: Option<Uuid>,
    pub no_stock: bool,
    pub created_at: DateTime<Utc>,
}

fn no_stock_with_product(message: &'static str) -> DomainError {
    DomainError::Rule {
        code: "no_stock_with_product",
        message: message.to_string(),
    }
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
            no_stock: false,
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
            no_stock: record.no_stock,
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

    pub fn no_stock(&self) -> bool {
        self.no_stock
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

    pub fn relink(&mut self, product_id: Option<Uuid>) -> Result<(), DomainError> {
        if product_id.is_some() && self.no_stock {
            return Err(no_stock_with_product(
                "Desmarque \"não vai ao estoque\" antes de vincular a um produto.",
            ));
        }
        self.product_id = product_id;
        Ok(())
    }

    pub fn mark_no_stock(&mut self, no_stock: bool) -> Result<(), DomainError> {
        if no_stock && self.product_id.is_some() {
            return Err(no_stock_with_product(
                "Desvincule o produto antes de marcar como não vai ao estoque.",
            ));
        }
        self.no_stock = no_stock;
        Ok(())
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

        alias.relink(Some(product_id)).unwrap();
        assert_eq!(alias.product_id(), Some(product_id));
        alias.relink(None).unwrap();
        assert_eq!(alias.product_id(), None);
    }

    #[test]
    fn a_code_is_either_linked_to_a_product_or_marked_as_not_going_to_the_stock() {
        let mut alias =
            ProductAlias::new(Uuid::now_v7(), Uuid::now_v7(), "9", Some("Lenha")).unwrap();

        alias.mark_no_stock(true).unwrap();
        assert!(alias.no_stock());
        assert!(matches!(
            alias.relink(Some(Uuid::now_v7())),
            Err(DomainError::Rule {
                code: "no_stock_with_product",
                ..
            })
        ));
        alias.mark_no_stock(false).unwrap();
        alias.relink(Some(Uuid::now_v7())).unwrap();
        assert!(matches!(
            alias.mark_no_stock(true),
            Err(DomainError::Rule {
                code: "no_stock_with_product",
                ..
            })
        ));
        assert!(!alias.no_stock());
    }
}
