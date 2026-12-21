use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::product_repository::{
    ProductFilter, ProductRepository,
};
use crate::enterprise::entities::product::Product;

#[derive(Default)]
pub struct FakeProductRepository {
    products: Mutex<Vec<Product>>,
    with_stock: Mutex<HashSet<Uuid>>,
    stock_arriving: Mutex<HashSet<Uuid>>,
    in_use: Mutex<HashSet<Uuid>>,
    residues: Mutex<HashMap<Uuid, String>>,
    residue_marks: Mutex<HashSet<Uuid>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
}

impl FakeProductRepository {
    pub fn with(products: Vec<Product>) -> Self {
        Self {
            products: Mutex::new(products),
            ..Self::default()
        }
    }

    pub fn holding_stock(self, product_id: Uuid) -> Self {
        self.with_stock.lock().unwrap().insert(product_id);
        self
    }

    pub fn with_stock_arriving(self, product_id: Uuid) -> Self {
        self.stock_arriving.lock().unwrap().insert(product_id);
        self
    }

    pub fn used(self, product_id: Uuid) -> Self {
        self.in_use.lock().unwrap().insert(product_id);
        self
    }

    pub fn residue_of_grain(self, product_id: Uuid, grain_name: &str) -> Self {
        self.residues
            .lock()
            .unwrap()
            .insert(product_id, grain_name.to_string());
        self
    }

    pub fn marked_as_residue(self, product_id: Uuid) -> Self {
        self.residue_marks.lock().unwrap().insert(product_id);
        self
    }

    pub fn stored(&self, id: Uuid) -> Option<Product> {
        self.all().into_iter().find(|product| product.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<Product> {
        self.products.lock().unwrap().clone()
    }

    fn record(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }

    fn shares_a_name(stored: &Product, other: &Product) -> bool {
        stored.id() != other.id()
            && stored.company_id() == other.company_id()
            && !stored.is_removed()
            && !other.is_removed()
            && stored.name() == other.name()
    }
}

#[async_trait]
impl ProductRepository for FakeProductRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        Ok(self
            .find_any(company_id, id)
            .await?
            .filter(|product| !product.is_removed()))
    }

    async fn find_any(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|product| product.company_id() == company_id && product.id() == id))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Product>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|product| product.company_id() == company_id && ids.contains(&product.id()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductFilter,
        page: &PageRequest,
    ) -> Result<Page<Product>, RepositoryError> {
        let mut products: Vec<Product> =
            self.all()
                .into_iter()
                .filter(|product| product.company_id() == company_id && !product.is_removed())
                .filter(|product| {
                    filter
                        .category
                        .as_deref()
                        .is_none_or(|category| product.category().category() == category)
                })
                .filter(|product| {
                    filter.subcategory.as_deref().is_none_or(|subcategory| {
                        product.category().subcategory() == Some(subcategory)
                    })
                })
                .filter(|product| {
                    filter.search.as_ref().is_none_or(|search| {
                        product.normalized_name().as_str().contains(search.as_str())
                    })
                })
                .collect();
        products.sort_by_key(|product| std::cmp::Reverse((product.created_at(), product.id())));
        Ok(paginate(products, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.all().iter().any(|product| {
            product.company_id() == company_id
                && !product.is_removed()
                && product.name() == name
                && Some(product.id()) != except
        }))
    }

    async fn has_stock(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.with_stock.lock().unwrap().contains(&id))
    }

    async fn in_use(&self, _company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.in_use.lock().unwrap().contains(&id))
    }

    async fn residue_of(
        &self,
        _company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(self.residues.lock().unwrap().get(&id).cloned())
    }

    async fn is_residue_product(
        &self,
        _company_id: Uuid,
        id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(self.residue_marks.lock().unwrap().contains(&id)
            || self.residues.lock().unwrap().contains_key(&id))
    }

    async fn register(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut products = self.products.lock().unwrap();
        if products
            .iter()
            .any(|stored| stored.id() == product.id() || Self::shares_a_name(stored, product))
        {
            return Err(RepositoryError::Conflict(
                "products_company_name_key".to_string(),
            ));
        }
        products.push(product.clone());
        drop(products);
        self.record(action, &[]);
        Ok(())
    }

    async fn save(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut products = self.products.lock().unwrap();
        let Some(index) = products.iter().position(|stored| {
            stored.id() == product.id() && stored.company_id() == product.company_id()
        }) else {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        };
        if products
            .iter()
            .any(|stored| Self::shares_a_name(stored, product))
        {
            return Err(RepositoryError::Conflict(
                "products_company_name_key".to_string(),
            ));
        }
        let holds_stock = self.with_stock.lock().unwrap().contains(&product.id())
            || self.stock_arriving.lock().unwrap().contains(&product.id());
        if product.is_removed() && !products[index].is_removed() && holds_stock {
            return Err(RepositoryError::Conflict(
                "inventory.stock_balances".to_string(),
            ));
        }
        products[index] = product.clone();
        drop(products);
        self.record(action, &[]);
        Ok(())
    }

    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut products = self.products.lock().unwrap();
        let before = products.len();
        products.retain(|stored| {
            stored.id() != product.id() || stored.company_id() != product.company_id()
        });
        if products.len() == before {
            return Err(RepositoryError::Conflict("inventory.products".to_string()));
        }
        drop(products);
        self.record(action, events);
        Ok(())
    }
}
