use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{check_record_permission, template_archived};
use crate::application::ports::print_sources::{ContractPick, ContractPicker};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::template::list::check_search;
use crate::application::usecases::template::{ISSUE, guard, load_to_issue, not_found};
use crate::enterprise::format::{money, sacks};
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
        check_search(request.search.as_deref())?;
        let state = load_to_issue(self.templates.as_ref(), actor, request.template_id).await?;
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
                    quantity_text: pick
                        .quantity_grams
                        .map(sacks)
                        .or_else(|| pick.agreed_value.map(money))
                        .unwrap_or_default(),
                    pick,
                })
                .collect(),
            meta: PageMeta::new(&page, found.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::issue::testing::*;
    use crate::application::usecases::template::testing::company;
    use crate::enterprise::services::fixtures::{ac_71, ac_72};

    fn request(template_id: Uuid) -> PickContractRequest {
        PickContractRequest {
            template_id,
            search: None,
            page: None,
        }
    }

    #[tokio::test]
    async fn lists_contracts_of_the_template_kind_with_the_quantity_text() {
        let world = World::new();
        let id = world.template("Contrato", ac_71(DataSource::PurchaseContract), false);
        let usecase = PickContractUseCase::new(world.templates.clone(), world.prints.clone());
        let picked = usecase
            .handle(&issuing(&["contract:read", "partner:read"]), request(id))
            .await
            .unwrap();
        assert_eq!(picked.meta.total, 1);
        assert_eq!(picked.data[0].quantity_text, "1.000,00 sc");
        world
            .prints
            .change_contract(company(), picked.data[0].pick.id, |contract| {
                contract.quantity_grams = None;
            });
        let by_value = usecase
            .handle(&issuing(&["contract:read", "partner:read"]), request(id))
            .await
            .unwrap();
        assert_eq!(by_value.data[0].quantity_text, "R$ 120.000,00");
        let sale = world.template("Venda", ac_71(DataSource::SaleContract), false);
        let none = usecase
            .handle(&issuing(&["contract:read", "partner:read"]), request(sale))
            .await
            .unwrap();
        assert_eq!(none.meta.total, 0);
    }

    #[tokio::test]
    async fn needs_partner_read_when_the_version_prints_the_partner_and_reads_nothing_without_it() {
        let world = World::new();
        let id = world.template("Contrato", ac_71(DataSource::PurchaseContract), false);
        let usecase = PickContractUseCase::new(world.templates.clone(), world.prints.clone());
        let error = usecase
            .handle(&issuing(&["contract:read"]), request(id))
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            UseCaseError::ForbiddenBecause {
                permission: "partner:read",
                ..
            }
        ));
        assert_eq!(world.prints.record_reads(), 0);
    }

    #[tokio::test]
    async fn a_template_without_a_contract_source_is_not_found_and_an_archived_one_is_refused() {
        let world = World::new();
        let usecase = PickContractUseCase::new(world.templates.clone(), world.prints.clone());
        let ficha = world.template("Ficha", ac_72(), false);
        let error = usecase
            .handle(&issuing(&["contract:read", "partner:read"]), request(ficha))
            .await
            .unwrap_err();
        assert!(matches!(error, UseCaseError::NotFound(_)));
        let archived = world.template("Velho", ac_71(DataSource::PurchaseContract), true);
        let error = usecase
            .handle(
                &issuing(&["contract:read", "partner:read"]),
                request(archived),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(error, UseCaseError::Detailed(detailed) if detailed.code == "template_archived")
        );
    }
}
