use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, paginate};
use crate::application::repositories::{Outcome, ProductFilter, ProductRepository, Refusal};
use crate::enterprise::entities::Product;
use crate::enterprise::value_objects::normalize_name;

fn matches(product: &Product, filter: &ProductFilter) -> bool {
    filter
        .category
        .as_deref()
        .is_none_or(|c| product.category().as_str() == c)
        && filter
            .subcategory
            .as_deref()
            .is_none_or(|s| product.category().subcategory() == Some(s))
        && filter
            .search
            .as_deref()
            .is_none_or(|s| product.normalized_name().contains(s))
}

#[async_trait]
impl ProductRepository for FakeInventory {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        Ok(self
            .product(id)
            .filter(|p| p.company_id() == company_id && p.deleted_at().is_none()))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Product>, RepositoryError> {
        Ok(self.product(id).filter(|p| p.company_id() == company_id))
    }

    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().products.iter().any(|p| {
            p.company_id() == company_id
                && p.deleted_at().is_none()
                && p.normalized_name() == normalize_name(name)
                && Some(p.id()) != except
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductFilter,
        page: &PageRequest,
    ) -> Result<Page<Product>, RepositoryError> {
        let mut products: Vec<Product> = self
            .state()
            .products
            .iter()
            .filter(|p| p.company_id() == company_id)
            .filter(|p| match &filter.ids {
                Some(ids) => ids.contains(&p.id()),
                None => p.deleted_at().is_none(),
            })
            .filter(|p| matches(p, filter))
            .cloned()
            .collect();
        products.sort_by_key(|p| std::cmp::Reverse((p.created_at(), p.id())));
        Ok(paginate(products, page))
    }

    async fn register(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        state.products.push(product.clone());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn update(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if let Some(stored) = state.products.iter_mut().find(|p| p.id() == product.id()) {
            *stored = product.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn remove(
        &self,
        product: &Product,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state
            .balances
            .iter()
            .any(|(a, b)| a.product_id == product.id() && b.quantity != 0)
        {
            return Ok(Outcome::Refused(Refusal::ProductHasStock));
        }
        if let Some(stored) = state.products.iter_mut().find(|p| p.id() == product.id()) {
            *stored = product.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        product: &Product,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state
            .movements
            .iter()
            .any(|m| m.lines().iter().any(|l| l.product_id == product.id()))
        {
            return Ok(Outcome::Refused(Refusal::ProductInUse));
        }
        state.products.retain(|p| p.id() != product.id());
        state.balances.retain(|a, _| a.product_id != product.id());
        state.record(action, events);
        Ok(Outcome::Done(()))
    }
}
