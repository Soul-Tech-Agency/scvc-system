use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::residue_setting::ResidueSetting;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidueSettingChange {
    pub setting: ResidueSetting,
    pub expected_residue_product_id: Option<Uuid>,
}

/// What the company's own stock of one residue product did in a period, in grams. What left counts
/// above zero in `sold`, `donated`, `without_buyer` and `used`; `corrections` and `other` keep
/// their sign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidueFigures {
    pub product_id: Uuid,
    pub product_name: String,
    pub removed: bool,
    pub opening: i64,
    pub produced: i64,
    pub bought: i64,
    pub sold: i64,
    pub donated: i64,
    pub without_buyer: i64,
    pub used: i64,
    pub corrections: i64,
    pub other: i64,
}

impl ResidueFigures {
    pub fn closing(&self) -> i64 {
        self.opening
            .saturating_add(self.produced)
            .saturating_add(self.bought)
            .saturating_sub(self.sold)
            .saturating_sub(self.donated)
            .saturating_sub(self.without_buyer)
            .saturating_sub(self.used)
            .saturating_add(self.corrections)
            .saturating_add(self.other)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResidueReport {
    /// Whether the cleaning of a load ever entered the stock and stands, in any period.
    pub ever_produced: bool,
    pub products: Vec<ResidueFigures>,
}

#[async_trait]
pub trait ResidueSettingRepository: Send + Sync {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ResidueSetting>, RepositoryError>;

    /// By Brasília's days, `from` and `to` included. One row per product that receives a grain's
    /// residue now, and, while it has a figure, per other one that a cleaning ever entered or that a
    /// partner still owes.
    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<ResidueReport, RepositoryError>;

    async fn save(
        &self,
        company_id: Uuid,
        changes: &[ResidueSettingChange],
        actions: &[ActionPerformed],
    ) -> Result<(), RepositoryError>;
}
