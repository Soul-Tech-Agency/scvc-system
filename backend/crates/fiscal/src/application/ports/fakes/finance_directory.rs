use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    FinanceDirectory, MatchQuery, OperationMatch, OperationRef, SaleInfo, TitleRef, Visibility,
};
use crate::enterprise::value_objects::invoice::OperationKind;

#[derive(Default)]
pub struct FakeFinanceDirectory {
    sales: Mutex<Vec<(Uuid, SaleInfo)>>,
    operations: Vec<(Uuid, OperationKind, Uuid)>,
    candidates: Vec<(Uuid, Uuid, i64, OperationRef, bool)>,
    titles: Vec<(Uuid, Uuid, TitleRef)>,
}

impl FakeFinanceDirectory {
    pub fn with_sale(self, company_id: Uuid, sale: SaleInfo) -> Self {
        self.sales.lock().unwrap().push((company_id, sale));
        self
    }

    pub fn with_operation(mut self, company_id: Uuid, kind: OperationKind, id: Uuid) -> Self {
        self.operations.push((company_id, kind, id));
        self
    }

    pub fn with_candidate(
        mut self,
        company_id: Uuid,
        partner_id: Uuid,
        total: i64,
        operation: OperationRef,
        payroll: bool,
    ) -> Self {
        self.candidates
            .push((company_id, partner_id, total, operation, payroll));
        self
    }

    pub fn with_title_from_note(
        mut self,
        company_id: Uuid,
        invoice_id: Uuid,
        title: TitleRef,
    ) -> Self {
        self.titles.push((company_id, invoice_id, title));
        self
    }
}

#[async_trait]
impl FinanceDirectory for FakeFinanceDirectory {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError> {
        Ok(self
            .sales
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, sale)| *company == company_id && ids.contains(&sale.id))
            .map(|(_, sale)| sale.clone())
            .collect())
    }

    async fn operation_ids(
        &self,
        company_id: Uuid,
        kind: OperationKind,
        ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let sales = self.sales(company_id, ids).await?;
        Ok(self
            .operations
            .iter()
            .filter(|(company, stored_kind, id)| {
                *company == company_id && *stored_kind == kind && ids.contains(id)
            })
            .map(|(_, _, id)| *id)
            .chain(
                sales
                    .into_iter()
                    .filter(|_| kind == OperationKind::Sale)
                    .map(|sale| sale.id),
            )
            .collect())
    }

    async fn matching_operations(
        &self,
        company_id: Uuid,
        queries: &[MatchQuery],
        visibility: Visibility,
    ) -> Result<Vec<OperationMatch>, UseCaseError> {
        let mut matches = Vec::new();
        for (index, query) in queries.iter().enumerate() {
            for (company, partner, total, operation, payroll) in &self.candidates {
                let visible = operation.kind != OperationKind::Title
                    || (visibility.titles && (!payroll || visibility.payroll));
                if *company == company_id
                    && *partner == query.partner_id
                    && *total == query.total
                    && visible
                {
                    matches.push(OperationMatch {
                        query: index,
                        operation: operation.clone(),
                    });
                }
            }
        }
        Ok(matches)
    }

    async fn title_by_fiscal_invoice(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<Option<TitleRef>, UseCaseError> {
        Ok(self
            .titles
            .iter()
            .find(|(company, invoice, _)| *company == company_id && *invoice == invoice_id)
            .map(|(_, _, title)| title.clone()))
    }

    async fn payroll_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(self
            .candidates
            .iter()
            .filter(|(company, _, _, operation, payroll)| {
                *company == company_id
                    && *payroll
                    && operation.kind == OperationKind::Title
                    && title_ids.contains(&operation.id)
            })
            .map(|(_, _, _, operation, _)| operation.id)
            .collect())
    }
}
