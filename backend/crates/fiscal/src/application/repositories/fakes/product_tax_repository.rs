use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::enterprise::entities::product_tax::ProductTax;
use crate::enterprise::value_objects::ncm::Ncm;

#[derive(Default)]
pub struct FakeProductTaxRepository {
    taxes: Mutex<Vec<ProductTax>>,
    actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeProductTaxRepository {
    pub fn with(taxes: Vec<ProductTax>) -> Self {
        Self {
            taxes: Mutex::new(taxes),
            ..Self::default()
        }
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }
}

#[async_trait]
impl ProductTaxRepository for FakeProductTaxRepository {
    async fn find(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ProductTax>, RepositoryError> {
        Ok(self
            .taxes
            .lock()
            .unwrap()
            .iter()
            .find(|tax| tax.company_id() == company_id && tax.product_id() == product_id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<ProductTax>, RepositoryError> {
        let mut taxes: Vec<ProductTax> = self
            .taxes
            .lock()
            .unwrap()
            .iter()
            .filter(|tax| tax.company_id() == company_id)
            .cloned()
            .collect();
        taxes.sort_by_key(ProductTax::product_id);
        Ok(paginate(taxes, page))
    }

    async fn products_with_ncms(
        &self,
        company_id: Uuid,
        ncms: &[Ncm],
    ) -> Result<Vec<(Uuid, Ncm)>, RepositoryError> {
        Ok(self
            .taxes
            .lock()
            .unwrap()
            .iter()
            .filter(|tax| tax.company_id() == company_id && ncms.contains(tax.ncm()))
            .map(|tax| (tax.product_id(), tax.ncm().clone()))
            .collect())
    }

    async fn save(
        &self,
        tax: &ProductTax,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut taxes = self.taxes.lock().unwrap();
        taxes.retain(|stored| {
            (stored.company_id(), stored.product_id()) != (tax.company_id(), tax.product_id())
        });
        taxes.push(tax.clone());
        drop(taxes);
        self.actions.lock().unwrap().push(action.clone());
        Ok(())
    }
}
