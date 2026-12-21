use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{check_record_permission, template_archived};
use crate::application::ports::print_sources::{ContractPick, ContractPicker};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::template::{ISSUE, guard, load, not_found};
use crate::enterprise::format::sacks;
use crate::enterprise::value_objects::document_definition::DataSource;
use crate::enterprise::value_objects::print_sources::ContractKind;

pub struct PickContractRequest {
    pub template_id: Uuid,
    pub search: Option<String>,
    pub page: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedContract {
    pub pick: ContractPick,
    pub quantity_text: String,
}

#[derive(Debug)]
pub struct PickContractResponse {
    pub data: Vec<PickedContract>,
    pub meta: PageMeta,
}

pub struct PickContractUseCase {
    templates: Arc<dyn TemplateRepository>,
    picker: Arc<dyn ContractPicker>,
}

impl PickContractUseCase {
    pub fn new(templates: Arc<dyn TemplateRepository>, picker: Arc<dyn ContractPicker>) -> Self {
        Self { templates, picker }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PickContractRequest,
    ) -> Result<PickContractResponse, UseCaseError> {
        guard(actor)?;
        actor.require(ISSUE)?;
        let state = load(self.templates.as_ref(), actor, request.template_id).await?;
        let version = state.published.ok_or_else(not_found)?;
        let kind = match version.definition.data_source {
            DataSource::PurchaseContract => ContractKind::Purchase,
            DataSource::SaleContract => ContractKind::Sale,
            DataSource::None | DataSource::Partner => return Err(not_found()),
        };
        if state.template.is_archived() {
            return Err(template_archived());
        }
        check_record_permission(actor, &version)?;
        let page = PageRequest::new(request.page, Some(20))?;
        let search = request
            .search
            .map(|search| search.trim().to_string())
            .filter(|search| !search.is_empty());
        let found = self
            .picker
            .search(actor.company_id(), kind, search.as_deref(), &page)
            .await?;
        Ok(PickContractResponse {
            data: found
                .items
                .into_iter()
                .map(|pick| PickedContract {
                    quantity_text: sacks(pick.quantity_grams),
                    pick,
                })
                .collect(),
            meta: PageMeta::new(&page, found.total),
        })
    }
}
