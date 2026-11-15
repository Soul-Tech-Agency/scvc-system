use async_trait::async_trait;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::enterprise::entities::charge_profile::ChargeProfile;
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::rubric::Rubric;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeededCounts {
    pub charge_profiles: u64,
    pub rubrics: u64,
    pub cost_centers: u64,
}

impl SeededCounts {
    pub fn any(&self) -> bool {
        self.charge_profiles + self.rubrics + self.cost_centers > 0
    }
}

pub struct Defaults {
    pub charge_profile: ChargeProfile,
    pub rubrics: Vec<Rubric>,
    pub administrative: CostCenter,
}

#[async_trait]
pub trait DefaultsRepository: Send + Sync {
    async fn seeded(&self, company_id: Uuid) -> Result<bool, RepositoryError>;

    async fn seed(
        &self,
        company_id: Uuid,
        defaults: &Defaults,
        action: &(dyn Fn(SeededCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<SeededCounts, RepositoryError>;
}
