use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::payroll::hidden_by_payroll;
use super::{InvoiceLabels, LabelSources, load_labels};
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::invoice_repository::{
    InvoiceFilter, InvoiceRepository,
};
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::usecases::invalid;
use crate::enterprise::entities::invoice::Invoice;
use crate::enterprise::value_objects::invoice::{
    InvoiceDirection, InvoiceKind, IssueStatus, OperationKind,
};

#[derive(Default)]
pub struct ListInvoicesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub direction: Option<String>,
    pub kind: Option<String>,
    pub status: Option<String>,
    pub operation: Option<String>,
    pub operation_id: Option<Uuid>,
    pub document: Option<String>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub ticket_id: Option<Uuid>,
}

pub struct ListInvoicesResponse {
    pub data: Vec<Invoice>,
    pub meta: PageMeta,
    pub labels: InvoiceLabels,
}

pub struct ListInvoicesUseCase {
    invoice_repository: Arc<dyn InvoiceRepository>,
    tax_rule_repository: Arc<dyn TaxRuleRepository>,
    finance: Arc<dyn FinanceDirectory>,
    partners: Arc<dyn PartnerDirectory>,
}

fn present(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty())
}

impl ListInvoicesUseCase {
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
        request: ListInvoicesRequest,
    ) -> Result<ListInvoicesResponse, UseCaseError> {
        actor.require("invoice:read")?;
        let page = PageRequest::new(request.page, request.per_page)?;
        let operation = present(request.operation)
            .map(|value| value.parse::<OperationKind>())
            .transpose()?;
        if request.operation_id.is_some() && operation.is_none() {
            return Err(invalid(
                "operation",
                "Informe a operação junto com operation_id.",
            ));
        }
        if let (Some(from), Some(to)) = (request.from, request.to)
            && to < from
        {
            return Err(invalid("to", "A data final não pode ser antes da inicial."));
        }
        let filter = InvoiceFilter {
            direction: present(request.direction)
                .map(|value| value.parse::<InvoiceDirection>())
                .transpose()?,
            kind: present(request.kind)
                .map(|value| value.parse::<InvoiceKind>())
                .transpose()?,
            status: present(request.status)
                .map(|value| value.parse::<IssueStatus>())
                .transpose()?,
            operation,
            operation_id: request.operation_id,
            document: present(request.document)
                .map(|value| Document::new(&value).map(|document| document.as_str().to_string()))
                .transpose()?,
            from: request.from,
            to: request.to,
            ticket_id: request.ticket_id,
            with_removed: false,
        };

        let mut invoices = self
            .invoice_repository
            .list(actor.company_id(), &filter, &page)
            .await?;
        let hidden = hidden_by_payroll(self.finance.as_ref(), actor, &invoices.items).await?;
        invoices
            .items
            .retain(|invoice| !hidden.contains(&invoice.id()));
        let labels = load_labels(
            LabelSources {
                invoices: self.invoice_repository.as_ref(),
                tax_rules: self.tax_rule_repository.as_ref(),
                finance: self.finance.as_ref(),
                partners: self.partners.as_ref(),
            },
            actor,
            &invoices.items,
        )
        .await?;

        Ok(ListInvoicesResponse {
            data: invoices.items,
            meta: PageMeta::new(&page, invoices.total),
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
    use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
    use crate::application::repositories::fakes::tax_rule_repository::FakeTaxRuleRepository;
    use crate::application::usecases::fixtures::{date, member, received, received_data};
    use crate::enterprise::entities::invoice::ReceivedData;
    use crate::enterprise::value_objects::invoice::InvoiceOperation;

    fn usecase(invoices: Vec<Invoice>) -> ListInvoicesUseCase {
        ListInvoicesUseCase::new(
            Arc::new(FakeInvoiceRepository::with(invoices)),
            Arc::new(FakeTaxRuleRepository::default()),
            Arc::new(FakeFinanceDirectory::default()),
            Arc::new(FakePartnerDirectory::default()),
        )
    }

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["invoice:read"])
    }

    #[tokio::test]
    async fn filters_by_operation_document_and_period_within_the_company() {
        let company_id = Uuid::now_v7();
        let purchase = InvoiceOperation::Purchase(Uuid::now_v7());
        let linked = received(company_id, Some(purchase));
        let older = Invoice::received(
            company_id,
            ReceivedData {
                issued_on: date("2026-08-01"),
                ..received_data(2)
            },
            None,
        )
        .unwrap();
        let usecase = usecase(vec![
            linked.clone(),
            older.clone(),
            received(Uuid::now_v7(), None),
        ]);

        let by_operation = usecase
            .handle(
                &actor(company_id),
                ListInvoicesRequest {
                    operation: Some("purchase".to_string()),
                    operation_id: Some(purchase.id()),
                    ..ListInvoicesRequest::default()
                },
            )
            .await
            .unwrap();
        let by_period = usecase
            .handle(
                &actor(company_id),
                ListInvoicesRequest {
                    from: Some(date("2026-09-01")),
                    to: Some(date("2026-10-31")),
                    document: Some("529.982.247-25".to_string()),
                    ..ListInvoicesRequest::default()
                },
            )
            .await
            .unwrap();
        let all = usecase
            .handle(&actor(company_id), ListInvoicesRequest::default())
            .await
            .unwrap();

        assert_eq!(by_operation.data, std::slice::from_ref(&linked));
        assert_eq!(by_period.data, [linked]);
        assert_eq!(all.meta.total, 2);
    }

    #[tokio::test]
    async fn refuses_unknown_filters_an_operation_id_alone_and_a_reversed_period() {
        let usecase = usecase(vec![]);
        let company_id = Uuid::now_v7();
        for (request, field) in [
            (
                ListInvoicesRequest {
                    status: Some("autorizada".to_string()),
                    ..ListInvoicesRequest::default()
                },
                "status",
            ),
            (
                ListInvoicesRequest {
                    operation_id: Some(Uuid::now_v7()),
                    ..ListInvoicesRequest::default()
                },
                "operation",
            ),
            (
                ListInvoicesRequest {
                    from: Some(date("2026-10-02")),
                    to: Some(date("2026-10-01")),
                    ..ListInvoicesRequest::default()
                },
                "to",
            ),
            (
                ListInvoicesRequest {
                    document: Some("123".to_string()),
                    ..ListInvoicesRequest::default()
                },
                "document",
            ),
        ] {
            match usecase.handle(&actor(company_id), request).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: got, .. })) => {
                    assert_eq!(got, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
        assert!(matches!(
            usecase
                .handle(&member(company_id, &[]), ListInvoicesRequest::default())
                .await,
            Err(UseCaseError::Forbidden("invoice:read"))
        ));
    }
}
