use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{profile_names, today};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::tax_rule_repository::{
    TaxRuleFilter, TaxRuleRepository,
};
use crate::enterprise::entities::tax_rule::TaxRule;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;

pub struct ListTaxRulesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub operation: Option<String>,
    pub profile_id: Option<Uuid>,
    pub destination: Option<String>,
    pub ncm: Option<String>,
}

pub struct ListTaxRulesResponse {
    pub data: Vec<TaxRule>,
    pub meta: PageMeta,
    pub profile_names: HashMap<Uuid, String>,
}

pub struct ListTaxRulesUseCase {
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

fn present(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty())
}

impl ListTaxRulesUseCase {
    pub fn new(
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
    ) -> Self {
        Self {
            tax_rule_repository,
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListTaxRulesRequest,
    ) -> Result<ListTaxRulesResponse, UseCaseError> {
        actor.require("tax_rule:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let filter = TaxRuleFilter {
            operation: present(request.operation)
                .map(|value| value.parse::<FiscalOperation>())
                .transpose()?,
            profile_id: request.profile_id,
            destination: present(request.destination)
                .map(|value| value.parse::<Destination>())
                .transpose()?,
            ncm: present(request.ncm)
                .map(|value| Ncm::new(&value))
                .transpose()?,
        };

        let rules = self
            .tax_rule_repository
            .list(actor.company_id(), &filter, &page, today())
            .await?;
        let profile_names = profile_names(
            self.tax_profile_repository.as_ref(),
            actor.company_id(),
            rules
                .items
                .iter()
                .map(|rule| rule.scope().profile_id)
                .collect(),
        )
        .await?;

        Ok(ListTaxRulesResponse {
            data: rules.items,
            meta: PageMeta::new(&page, rules.total),
            profile_names,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, tax_profile, tax_rule};

    fn request() -> ListTaxRulesRequest {
        ListTaxRulesRequest {
            page: None,
            per_page: None,
            operation: None,
            profile_id: None,
            destination: None,
            ncm: None,
        }
    }

    #[tokio::test]
    async fn filters_by_profile_destination_and_ncm_with_profile_names() {
        let company_id = Uuid::now_v7();
        let producer = tax_profile(company_id, "Produtor");
        let taxpayer = tax_profile(company_id, "Contribuinte");
        let usecase = ListTaxRulesUseCase::new(
            Arc::new(FakeTaxRuleRepository::with(vec![
                tax_rule(
                    company_id,
                    producer.id(),
                    Destination::InState,
                    None,
                    "5101",
                ),
                tax_rule(
                    company_id,
                    producer.id(),
                    Destination::OutOfState,
                    None,
                    "6101",
                ),
                tax_rule(
                    company_id,
                    producer.id(),
                    Destination::InState,
                    Some("10059010"),
                    "5102",
                ),
                tax_rule(
                    company_id,
                    taxpayer.id(),
                    Destination::InState,
                    None,
                    "5103",
                ),
                tax_rule(
                    Uuid::now_v7(),
                    producer.id(),
                    Destination::InState,
                    None,
                    "5104",
                ),
            ])),
            Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                producer.clone(),
                taxpayer,
            ])),
        );
        let actor = member(company_id, &["tax_rule:read"]);

        let all = usecase
            .handle(
                &actor,
                ListTaxRulesRequest {
                    operation: Some("sale".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();
        let narrowed = usecase
            .handle(
                &actor,
                ListTaxRulesRequest {
                    profile_id: Some(producer.id()),
                    destination: Some("in_state".to_string()),
                    ncm: Some("1005.90.10".to_string()),
                    ..request()
                },
            )
            .await
            .unwrap();

        assert_eq!(all.meta.total, 4);
        assert_eq!(all.profile_names.len(), 2);
        assert_eq!(narrowed.data.len(), 1);
        assert_eq!(narrowed.data[0].version().unwrap().cfop().as_str(), "5102");
    }

    #[tokio::test]
    async fn refuses_unknown_filters_and_a_member_without_read() {
        let usecase = ListTaxRulesUseCase::new(
            Arc::new(FakeTaxRuleRepository::default()),
            Arc::new(FakeCustomerTaxProfileRepository::default()),
        );
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_rule:read"]),
                    ListTaxRulesRequest {
                        destination: Some("fora".to_string()),
                        ..request()
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "destination",
                ..
            }))
        ));
        assert!(matches!(
            usecase.handle(&member(company_id, &[]), request()).await,
            Err(UseCaseError::Forbidden("tax_rule:read"))
        ));
    }
}
