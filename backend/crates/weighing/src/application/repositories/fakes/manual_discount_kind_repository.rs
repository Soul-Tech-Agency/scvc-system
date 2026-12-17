use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use super::store::FakeStore;
use crate::application::repositories::traits::manual_discount_kind_repository::{
    ApplyKind, AuditRemoval, BuildKind, KindRemoval, KindUpdate, KindWrite,
    ManualDiscountKindFilter, ManualDiscountKindRepository, ManualDiscountKindView,
};
use crate::application::repositories::traits::scale_repository::ScaleRepository;
use crate::enterprise::entities::discount_alias::DiscountAlias;
use crate::enterprise::entities::scale::Scale;

impl FakeStore {
    fn kind_in_use(&self, id: Uuid) -> bool {
        self.tickets
            .lock()
            .unwrap()
            .iter()
            .any(|ticket| ticket.discounts().iter().any(|d| d.alias_id() == id))
    }

    fn kinds_of(&self, company_id: Uuid) -> Vec<DiscountAlias> {
        self.discount_aliases()
            .into_iter()
            .filter(|kind| kind.company_id() == company_id && self.is_manual_scale(kind.scale_id()))
            .collect()
    }

    fn name_taken(&self, kind: &DiscountAlias) -> bool {
        self.kinds_of(kind.company_id()).iter().any(|other| {
            other.id() != kind.id() && other.normalized_name() == kind.normalized_name()
        })
    }

    fn view(&self, kind: DiscountAlias) -> ManualDiscountKindView {
        ManualDiscountKindView {
            in_use: self.kind_in_use(kind.id()),
            kind,
        }
    }
}

#[async_trait]
impl ManualDiscountKindRepository for FakeStore {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ManualDiscountKindView>, RepositoryError> {
        Ok(self
            .kinds_of(company_id)
            .into_iter()
            .find(|kind| kind.id() == id)
            .map(|kind| self.view(kind)))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ManualDiscountKindFilter,
        page: &PageRequest,
    ) -> Result<Page<ManualDiscountKindView>, RepositoryError> {
        let mut kinds: Vec<DiscountAlias> =
            self.kinds_of(company_id)
                .into_iter()
                .filter(|kind| {
                    filter
                        .moisture
                        .is_none_or(|moisture| kind.moisture() == moisture)
                })
                .filter(|kind| {
                    filter.search.as_ref().is_none_or(|search| {
                        kind.normalized_name().as_str().contains(search.as_str())
                    })
                })
                .collect();
        kinds.sort_by(|left, right| {
            (left.normalized_name().as_str(), left.id())
                .cmp(&(right.normalized_name().as_str(), right.id()))
        });
        let views = kinds.into_iter().map(|kind| self.view(kind)).collect();
        Ok(paginate(views, page))
    }

    async fn register(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        build: &BuildKind<'_>,
    ) -> Result<KindWrite, RepositoryError> {
        let scale = match ScaleRepository::manual(self, company_id).await? {
            Some(scale) => scale,
            None => {
                let scale = Scale::new_manual(company_id, user_id);
                self.scales.lock().unwrap().push(scale.clone());
                scale
            }
        };
        let (kind, action) =
            build(&scale).map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        if self.name_taken(&kind) {
            return Ok(KindWrite::NameInUse);
        }
        self.discount_aliases.lock().unwrap().push(kind.clone());
        self.record(&action, &[]);
        Ok(KindWrite::Saved(kind))
    }

    async fn update(
        &self,
        company_id: Uuid,
        id: Uuid,
        apply: &ApplyKind<'_>,
    ) -> Result<KindUpdate, RepositoryError> {
        let Some(current) = self
            .kinds_of(company_id)
            .into_iter()
            .find(|kind| kind.id() == id)
        else {
            return Ok(KindUpdate::NotFound);
        };
        let Some((kind, action)) =
            apply(&current).map_err(|error| RepositoryError::Unexpected(Box::new(error)))?
        else {
            return Ok(KindUpdate::Unchanged(current));
        };
        if self.name_taken(&kind) {
            return Ok(KindUpdate::NameInUse);
        }
        let mut kinds = self.discount_aliases.lock().unwrap();
        let Some(index) = kinds.iter().position(|stored| stored.id() == kind.id()) else {
            return Ok(KindUpdate::NotFound);
        };
        kinds[index] = kind.clone();
        drop(kinds);
        self.record(&action, &[]);
        Ok(KindUpdate::Saved(kind))
    }

    async fn remove(
        &self,
        company_id: Uuid,
        id: Uuid,
        audit: &AuditRemoval<'_>,
    ) -> Result<KindRemoval, RepositoryError> {
        let Some(kind) = self
            .kinds_of(company_id)
            .into_iter()
            .find(|kind| kind.id() == id)
        else {
            return Ok(KindRemoval::NotFound);
        };
        if self.kind_in_use(kind.id()) {
            return Ok(KindRemoval::InUse);
        }
        self.discount_aliases
            .lock()
            .unwrap()
            .retain(|stored| stored.id() != kind.id());
        self.record(&audit(&kind), &[]);
        Ok(KindRemoval::Removed(kind))
    }
}
