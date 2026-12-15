use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::discount_alias_repository::{
    DiscountAliasFilter, DiscountAliasRepository,
};
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::value_objects::normalized_name::NormalizedName;

#[async_trait]
impl DiscountAliasRepository for FakeStore {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        Ok(self
            .discount_aliases()
            .into_iter()
            .find(|alias| alias.company_id() == company_id && alias.id() == id))
    }

    async fn find_scale_alias(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<DiscountAlias>, RepositoryError> {
        Ok(DiscountAliasRepository::find_by_id(self, company_id, id)
            .await?
            .filter(|alias| !self.is_manual_scale(alias.scale_id())))
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<DiscountAlias>, RepositoryError> {
        Ok(self
            .discount_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id && ids.contains(&alias.id()))
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &DiscountAliasFilter,
        page: &PageRequest,
    ) -> Result<Page<DiscountAlias>, RepositoryError> {
        let mut aliases: Vec<DiscountAlias> = self
            .discount_aliases()
            .into_iter()
            .filter(|alias| alias.company_id() == company_id)
            .filter(|alias| !self.is_manual_scale(alias.scale_id()))
            .filter(|alias| filter.scale_id.is_none_or(|id| alias.scale_id() == id))
            .filter(|alias| {
                filter
                    .moisture
                    .is_none_or(|moisture| alias.moisture() == moisture)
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
        alias: &DiscountAlias,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut aliases = self.discount_aliases.lock().unwrap();
        let Some(index) = aliases.iter().position(|stored| {
            stored.id() == alias.id() && stored.company_id() == alias.company_id()
        }) else {
            return Err(RepositoryError::Conflict(
                "weighing.discount_aliases".to_string(),
            ));
        };
        aliases[index] = alias.clone();
        drop(aliases);
        self.record(action, &[]);
        Ok(())
    }
}
