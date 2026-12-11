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
    parts: Mutex<Vec<(Uuid, Option<Uuid>, SaleInfo)>>,
    changing: Mutex<Option<(usize, i64)>>,
    operations: Vec<(Uuid, OperationKind, Uuid)>,
    candidates: Vec<(Uuid, Uuid, i64, OperationRef, bool)>,
    titles: Vec<(Uuid, Uuid, TitleRef)>,
}

impl FakeFinanceDirectory {
    pub fn with_sale(self, company_id: Uuid, sale: SaleInfo) -> Self {
        self.sales.lock().unwrap().push((company_id, sale));
        self
    }

    pub fn with_part(self, company_id: Uuid, contract_id: Option<Uuid>, part: SaleInfo) -> Self {
        self.parts
            .lock()
            .unwrap()
            .push((company_id, contract_id, part));
        self
    }

    pub fn version_after_reads(self, reads: usize, version: i64) -> Self {
        *self.changing.lock().unwrap() = Some((reads, version));
        self
    }

    pub fn change_sale(&self, sale_id: Uuid, change: impl Fn(&mut SaleInfo)) {
        for (_, sale) in self.sales.lock().unwrap().iter_mut() {
            if sale.id == sale_id {
                change(sale);
            }
        }
        for (_, _, part) in self.parts.lock().unwrap().iter_mut() {
            if part.id == sale_id {
                change(part);
            }
        }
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
        let mut changing = self.changing.lock().unwrap();
        match *changing {
            Some((0, version)) => {
                *changing = None;
                drop(changing);
                for (_, sale) in self.sales.lock().unwrap().iter_mut() {
                    sale.version = version;
                }
            }
            Some((reads, version)) => *changing = Some((reads - 1, version)),
            None => drop(changing),
        }
        Ok(self
            .sales
            .lock()
            .unwrap()
            .iter()
            .filter(|(company, sale)| *company == company_id && ids.contains(&sale.id))
            .map(|(_, sale)| sale.clone())
            .collect())
    }

    async fn sale_part(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
        contract_id: Option<Uuid>,
    ) -> Result<Option<SaleInfo>, UseCaseError> {
        Ok(self
            .parts
            .lock()
            .unwrap()
            .iter()
            .find(|(company, contract, part)| {
                *company == company_id && *contract == contract_id && part.id == sale_id
            })
            .map(|(_, _, part)| part.clone()))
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
