use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::PAYROLL_READ;
use crate::enterprise::entities::provision_opening::ProvisionOpening;

pub struct ListProvisionOpeningsRequest {
    pub employee_id: Option<Uuid>,
}

/// `partners` maps each listed `employee_id` to its `partner_id`; an employee
/// the directory no longer knows (purged) is absent.
pub struct ListProvisionOpeningsResponse {
    pub data: Vec<ProvisionOpening>,
    pub partners: HashMap<Uuid, Uuid>,
}

pub struct ListProvisionOpeningsUseCase {
    provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

impl ListProvisionOpeningsUseCase {
    pub fn new(
        provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            provision_opening_repository,
            employee_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListProvisionOpeningsRequest,
    ) -> Result<ListProvisionOpeningsResponse, UseCaseError> {
        actor.require(PAYROLL_READ)?;

        let data = self
            .provision_opening_repository
            .list(actor.company_id(), request.employee_id)
            .await?;
        let ids: Vec<Uuid> = data
            .iter()
            .map(ProvisionOpening::employee_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let partners = if ids.is_empty() {
            HashMap::new()
        } else {
            self.employee_directory
                .find_many(actor.company_id(), &ids)
                .await?
                .into_iter()
                .map(|employee| (employee.id, employee.partner_id))
                .collect()
        };
        Ok(ListProvisionOpeningsResponse { data, partners })
    }
}
