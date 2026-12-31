pub mod company_stock;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod grain_debt;
pub mod harvest;
pub mod movement;
pub mod product;
pub mod residue_setting;
pub mod stock_balance;

use std::collections::HashMap;

use shared_kernel::{Actor, CallerKind, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::harvest_repository::HarvestRepository;
use crate::application::repositories::traits::product_repository::ProductRepository;
use crate::enterprise::entities::harvest::Harvest;
use crate::enterprise::entities::product::Product;
use crate::enterprise::value_objects::product::category::ProductCategory;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels {
    products: HashMap<Uuid, Product>,
    harvests: HashMap<Uuid, Harvest>,
    partners: HashMap<Uuid, String>,
    companies: HashMap<Uuid, String>,
}

impl Labels {
    pub fn product(&self, id: Uuid) -> Option<&Product> {
        self.products.get(&id)
    }

    pub fn harvest(&self, id: Uuid) -> Option<&Harvest> {
        self.harvests.get(&id)
    }

    pub fn partner(&self, id: Uuid) -> Option<&str> {
        self.partners.get(&id).map(String::as_str)
    }

    pub fn company(&self, id: Uuid) -> Option<&str> {
        self.companies.get(&id).map(String::as_str)
    }
}

pub struct LabelIds {
    pub products: Vec<Uuid>,
    pub harvests: Vec<Uuid>,
    pub partners: Vec<Uuid>,
}

fn unique(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids.dedup();
    ids
}

pub async fn load_labels(
    products: &dyn ProductRepository,
    harvests: &dyn HarvestRepository,
    partners: Option<&dyn PartnerDirectory>,
    company_id: Uuid,
    ids: LabelIds,
) -> Result<Labels, UseCaseError> {
    let (product_ids, harvest_ids, partner_ids) = (
        unique(ids.products),
        unique(ids.harvests),
        unique(ids.partners),
    );
    let mut labels = Labels::default();
    if !product_ids.is_empty() {
        labels.products = products
            .find_many(company_id, &product_ids)
            .await?
            .into_iter()
            .map(|product| (product.id(), product))
            .collect();
    }
    if !harvest_ids.is_empty() {
        labels.harvests = harvests
            .find_many(company_id, &harvest_ids)
            .await?
            .into_iter()
            .map(|harvest| (harvest.id(), harvest))
            .collect();
    }
    if let Some(partners) = partners
        && !partner_ids.is_empty()
    {
        labels.partners = partners.names(company_id, &partner_ids).await?;
    }
    Ok(labels)
}

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code,
        message: message.to_string(),
    })
}

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

pub struct CategoryFilter {
    pub category: Option<String>,
    pub subcategory: Option<String>,
}

impl CategoryFilter {
    pub fn new(category: Option<&str>, subcategory: Option<&str>) -> Result<Self, DomainError> {
        let category = category.filter(|value| !value.is_empty());
        let subcategory = subcategory.filter(|value| !value.is_empty());
        if let Some(category) = category
            && !ProductCategory::is_category(category)
        {
            return Err(DomainError::Invalid {
                field: "category",
                message: "Categoria inválida.".to_string(),
            });
        }
        if let Some(subcategory) = subcategory {
            let known = match category {
                Some(category) => ProductCategory::new(category, Some(subcategory)).is_ok(),
                None => ProductCategory::is_sub_item(subcategory),
            };
            if !known {
                return Err(DomainError::Invalid {
                    field: "subcategory",
                    message: "Tipo inválido para esta categoria.".to_string(),
                });
            }
        }
        Ok(Self {
            category: category.map(str::to_string),
            subcategory: subcategory.map(str::to_string),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_category_filter_takes_known_values_only() {
        assert!(CategoryFilter::new(Some("fuel"), Some("diesel_s10")).is_ok());
        assert!(CategoryFilter::new(None, Some("urea")).is_ok());
        assert!(matches!(
            CategoryFilter::new(Some("combustivel"), None),
            Err(DomainError::Invalid {
                field: "category",
                ..
            })
        ));
        assert!(matches!(
            CategoryFilter::new(Some("fuel"), Some("urea")),
            Err(DomainError::Invalid {
                field: "subcategory",
                ..
            })
        ));
        assert!(matches!(
            CategoryFilter::new(None, Some("diesel")),
            Err(DomainError::Invalid {
                field: "subcategory",
                ..
            })
        ));
    }

    #[test]
    fn empty_category_filters_are_no_filters() {
        let filter = CategoryFilter::new(Some(""), Some("")).unwrap();

        assert_eq!(filter.category, None);
        assert_eq!(filter.subcategory, None);
    }
}
