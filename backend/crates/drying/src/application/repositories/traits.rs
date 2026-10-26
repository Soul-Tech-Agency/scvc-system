use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::dryer::Dryer;
use crate::enterprise::entities::drying_cost_items::DryingCostItems;
use crate::enterprise::entities::shift::Shift;
use crate::enterprise::entities::silo::Silo;
use crate::enterprise::value_objects::shift_period::ShiftPeriod;

#[async_trait]
pub trait DryingCostItemRepository: Send + Sync {
    async fn find(&self, company_id: Uuid) -> Result<DryingCostItems, RepositoryError>;

    async fn replace(
        &self,
        items: &DryingCostItems,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompanyDataCounts {
    pub cost_items: i64,
    pub dryers: i64,
    pub silos: i64,
    pub shifts: i64,
    pub readings: i64,
}

impl CompanyDataCounts {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[async_trait]
pub trait CompanyDataRepository: Send + Sync {
    async fn count(&self, company_id: Uuid) -> Result<CompanyDataCounts, RepositoryError>;

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        inbox: &InboxEntry,
    ) -> Result<bool, RepositoryError>;

    async fn record_inbox(&self, inbox: &InboxEntry) -> Result<(), RepositoryError>;
}

#[async_trait]
pub trait DryerRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Dryer>, RepositoryError>;

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Dryer>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Dryer>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        dryer: &Dryer,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(&self, dryer: &Dryer, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn purge(&self, dryer: &Dryer, action: &ActionPerformed)
    -> Result<bool, RepositoryError>;
}

#[async_trait]
pub trait SiloRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Silo>, RepositoryError>;

    async fn find_many(&self, company_id: Uuid, ids: &[Uuid])
    -> Result<Vec<Silo>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        search: Option<&str>,
        page: &PageRequest,
    ) -> Result<Page<Silo>, RepositoryError>;

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError>;

    async fn register(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn save(&self, silo: &Silo, action: &ActionPerformed) -> Result<(), RepositoryError>;

    async fn purge(&self, silo: &Silo, action: &ActionPerformed) -> Result<bool, RepositoryError>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShiftFilter {
    pub dryer_id: Option<Uuid>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub period: Option<ShiftPeriod>,
    pub operator_user_id: Option<Uuid>,
    pub product_id: Option<Uuid>,
}

#[async_trait]
pub trait ShiftRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Shift>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &ShiftFilter,
        page: &PageRequest,
    ) -> Result<Page<Shift>, RepositoryError>;

    async fn exists(
        &self,
        company_id: Uuid,
        dryer_id: Uuid,
        date: NaiveDate,
        period: ShiftPeriod,
    ) -> Result<bool, RepositoryError>;

    async fn register(
        &self,
        shift: &Shift,
        silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn save(
        &self,
        shift: &Shift,
        new_silo_ids: &[Uuid],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn purge(&self, shift: &Shift, action: &ActionPerformed) -> Result<(), RepositoryError>;
}
