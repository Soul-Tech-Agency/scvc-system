use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{InvoiceLabels, LabelSources, load_labels};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::enterprise::entities::invoice::Invoice;

pub struct GetInvoiceRequest {
    pub id: Uuid,
}

pub struct GetInvoiceResponse {
    pub data: Invoice,
    pub labels: InvoiceLabels,
}

pub struct GetInvoiceUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    finance: Arc<dyn FinanceDirectory>,
    partners: Arc<dyn PartnerDirectory>,
}

impl GetInvoiceUseCase {
    pub fn new(
        invoice_repository: Arc<dyn InvoiceRepository>,
        tax_rule_repository: Arc<dyn TaxRuleRepository>,
        finance: Arc<dyn FinanceDirectory>,
        partners: Arc<dyn PartnerDirectory>,
    ) -> Self {
        Self {
            invoice_repository,
            tax_rule_repository,
            finance,
            partners,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetInvoiceRequest,
    ) -> Result<GetInvoiceResponse, UseCaseError> {
        actor.require("invoice:read")?;

        let invoice = self
            .invoice_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let labels = load_labels(
            LabelSources {
                invoices: self.invoice_repository.as_ref(),
                tax_rules: self.tax_rule_repository.as_ref(),
                finance: self.finance.as_ref(),
                partners: self.partners.as_ref(),
            },
            actor.company_id(),
            std::slice::from_ref(&invoice),
        )
        .await?;

        Ok(GetInvoiceResponse {
            data: invoice,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{member, received};
    use crate::application::usecases::invoice::issue::tests::{Options, ids, world};
    use crate::enterprise::value_objects::invoice::FileKind;

    fn usecase(invoices: Arc<FakeInvoiceRepository>) -> GetInvoiceUseCase {
        GetInvoiceUseCase::new(
            invoices,
            Arc::new(FakeTaxRuleRepository::default()),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakePartnerDirectory::default()),
        )
    }

    #[tokio::test]
    async fn an_issued_note_comes_with_its_answers_rule_and_buyer_names() {
        let world = world(ids(), |_| Options::default());
        let issued = crate::application::usecases::invoice::issue::IssueInvoiceUseCase::new(
            world.deps.clone(),
        )
        .handle(
            &member(world.company_id, &["invoice:create"]),
            crate::application::usecases::invoice::issue::IssueInvoiceRequest {
                sale_id: world.sale_id,
                additional_info: None,
                document_sha256: None,
            },
        )
        .await
        .unwrap()
        .data;

        let response = GetInvoiceUseCase::new(
            world.deps.invoices.clone(),
            world.deps.tax_rules.clone(),
            world.deps.finance.clone(),
            world.deps.partners.clone(),
        )
        .handle(
            &member(world.company_id, &["invoice:read"]),
            GetInvoiceRequest { id: issued.id() },
        )
        .await
        .unwrap();

        assert_eq!(response.data.issue().unwrap().answers.len(), 1);
        assert_eq!(
            response.labels.recipient(&response.data),
            Some("João da Silva")
        );
        assert!(response.labels.tax_rule(&response.data).is_some());
        assert!(
            response
                .labels
                .files(&response.data)
                .iter()
                .any(|file| file.kind == FileKind::Danfe)
        );
    }

    #[tokio::test]
    async fn a_removed_note_or_one_of_another_company_is_not_found() {
        let company_id = Uuid::now_v7();
        let mut removed = received(company_id, None);
        removed.remove().unwrap();
        let other = received(Uuid::now_v7(), None);
        let usecase = usecase(Arc::new(FakeInvoiceRepository::with(vec![
            removed.clone(),
            other.clone(),
        ])));
        let actor = member(company_id, &["invoice:read"]);

        for id in [removed.id(), other.id()] {
            assert!(matches!(
                usecase.handle(&actor, GetInvoiceRequest { id }).await,
                Err(UseCaseError::NotFound("invoice"))
            ));
        }
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &[]),
                    GetInvoiceRequest { id: other.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }
}
