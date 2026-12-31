use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::product_alias_repository::{
    ProductAliasFilter, ProductAliasRepository,
};
use crate::enterprise::entities::product_alias::ProductAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[async_trait]
impl ProductAliasRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        Ok(self
            .product_alias(id)
            .filter(|alias| alias.company_id() == company_id))
    }

    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProductAlias>, RepositoryError> {
        Ok(ProductAliasRepository::find_by_id(self, company_id, id)
            .await?
            .filter(|alias| !self.is_manual_scale(alias.scale_id())))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<ProductAlias>, RepositoryError> {
        Ok(self
            .product_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id && ids.contains(&alias.id()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ProductAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<ProductAlias>, RepositoryError> {
        let mut aliases: Vec<ProductAlias> = self
            .product_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id)
            .filter(|alias| !self.is_manual_scale(alias.scale_id()))
            .filter(|alias| filter.scale_id.is_none_or(|id| alias.scale_id() == id))
            .filter(|alias| {
                filter.linked.is_none_or(|linked| {
                    (alias.product_id().is_some() || alias.no_stock()) == linked
                })
            })
            .filter(|alias| {
                filter
                    .no_stock
                    .is_none_or(|no_stock| alias.no_stock() == no_stock)
            })
            .filter(|alias| {
                filter
                    .product_id
                    .is_none_or(|id| alias.product_id() == Some(id))
            })
            .filter(|alias| {
                filter.search.as_ref().is_none_or(|search| {
                    alias.normalized_name().as_str().contains(search.as_str())
                        || NormalizedName::new(alias.external_id())
                            .as_str()
                            .contains(search.as_str())
                })
            })
            .collect();
        aliases.sort_by_key(|alias| std::cmp::Reverse((alias.created_at(), alias.id())));
        Ok(paginate(aliases, page))
    }

    async fn save(
        &self,
        alias: &ProductAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut aliases = self.product_aliases.lock().unwrap();
        let Some(index) = aliases.iter().position(|stored| {
            stored.id() == alias.id() && stored.company_id() == alias.company_id()
        }) else {
            return Err(RepositoryError::Conflict(
                "weighing.product_aliases".to_string(),
            ));
        };
        aliases[index] = alias.clone();
        drop(aliases);
        if alias.no_stock() {
            for ticket in self.tickets.lock().unwrap().iter_mut() {
                if ticket.company_id() == alias.company_id()
                    && ticket.product().is_some_and(|p| p.alias_id() == alias.id())
                {
                    ticket.skip_awaiting_links();
                }
            }
        }
        self.record(action, &[]);
        Ok(())
    }

    async fn count_linked(
        &self,
        company_id: Uuid,
        product_id: Uuid,
    ) -> Result<i64, RepositoryError> {
        Ok(self
            .product_aliases()
            .iter()
            .filter(|alias| {
                alias.company_id() == company_id && alias.product_id() == Some(product_id)
            })
            .count() as i64)
    }

    async fn linked_product_ids(&self, company_id: Uuid) -> Result<Vec<Uuid>, RepositoryError> {
        let mut ids: Vec<Uuid> = self
            .product_aliases()
            .iter()
            .filter(|alias| alias.company_id() == company_id)
            .filter_map(ProductAlias::product_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    async fn unlink_product(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        if !self.first_entry(inbox) {
            return Ok(false);
        }
        for alias in self.product_aliases.lock().unwrap().iter_mut() {
            if alias.company_id() == company_id && alias.product_id() == Some(product_id) {
                alias.relink(None).unwrap();
            }
        }
        self.record(action, &[]);
        Ok(true)
    }

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError> {
        self.first_entry(inbox);
        Ok(())
    }
}
