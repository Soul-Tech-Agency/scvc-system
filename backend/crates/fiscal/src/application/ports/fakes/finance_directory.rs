use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::finance_directory::{
    FinanceDirectory, MatchQuery, OperationMatch, OperationRef, PurchaseRef, SaleInfo, TitleRef,
    Visibility,
};
use crate::enterprise::value_objects::invoice::OperationKind;

/// The company, the note the purchase was opened from, and the purchase.
type NotePurchase = (Uuid, Option<Uuid>, PurchaseRef);

fn purchase_in(
    purchases: &[NotePurchase],
    company_id: Uuid,
    invoice_id: Uuid,
    linked: Option<Uuid>,
) -> Option<PurchaseRef> {
    let mut own = purchases
        .iter()
        .filter(|(company, _, _)| *company == company_id);
    let opened = own
        .clone()
        .find(|(_, note, purchase)| *note == Some(invoice_id) && purchase.holds_its_note());
    let found = opened.or_else(|| own.find(|(_, _, purchase)| Some(purchase.id) == linked));
    found.map(|(_, _, purchase)| purchase.clone())
}

#[derive(Default)]
pub struct FakeFinanceDirectory {
    sales: Mutex<Vec<(Uuid, SaleInfo)>>,
    change: Mutex<Option<(usize, i64)>>,
    operations: Vec<(Uuid, OperationKind, Uuid)>,
    candidates: Vec<(Uuid, Uuid, i64, OperationRef, bool)>,
    titles: Vec<(Uuid, Uuid, TitleRef)>,
    purchases: Vec<NotePurchase>,
    input_purchases: Vec<NotePurchase>,
    failing_to_match: bool,
}

impl FakeFinanceDirectory {
    pub fn with_sale(self, company_id: Uuid, sale: SaleInfo) -> Self {
        self.sales.lock().unwrap().push((company_id, sale));
        self
    }

    /// The sales change, to `value`, right after being read `reads` more times.
    pub fn change_sales_after(&self, reads: usize, value: i64) {
        *self.change.lock().unwrap() = Some((reads, value));
    }

    pub fn sale_version(&self, id: Uuid) -> i64 {
        self.sales
            .lock()
            .unwrap()
            .iter()
            .find(|(_, sale)| sale.id == id)
            .map(|(_, sale)| sale.version)
            .unwrap()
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

    /// `id` is a payroll bill.
    pub fn with_payroll_title(self, company_id: Uuid, id: Uuid) -> Self {
        let bill = OperationRef {
            kind: OperationKind::Title,
            id,
            date: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            label: "Folha outubro".to_string(),
        };
        self.with_candidate(company_id, Uuid::now_v7(), 1, bill, true)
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

    /// `opened_from` is the note that `purchase` was opened from.
    pub fn with_purchase(
        mut self,
        company_id: Uuid,
        opened_from: Option<Uuid>,
        purchase: PurchaseRef,
    ) -> Self {
        self.purchases.push((company_id, opened_from, purchase));
        self
    }

    /// `with_purchase`, of supplies.
    pub fn with_input_purchase(
        mut self,
        company_id: Uuid,
        opened_from: Option<Uuid>,
        purchase: PurchaseRef,
    ) -> Self {
        self.input_purchases
            .push((company_id, opened_from, purchase));
        self
    }

    pub fn failing_to_match() -> Self {
        Self {
            failing_to_match: true,
            ..Self::default()
        }
    }
}

#[async_trait]
impl FinanceDirectory for FakeFinanceDirectory {
    async fn sales(&self, company_id: Uuid, ids: &[Uuid]) -> Result<Vec<SaleInfo>, UseCaseError> {
        let mut sales = self.sales.lock().unwrap();
        let found = sales
            .iter()
            .filter(|(company, sale)| *company == company_id && ids.contains(&sale.id))
            .map(|(_, sale)| sale.clone())
            .collect();
        let mut change = self.change.lock().unwrap();
        *change = match *change {
            Some((reads, value)) if reads <= 1 => {
                for (_, sale) in sales.iter_mut() {
                    sale.version += 1;
                    sale.value = value;
                }
                None
            }
            Some((reads, value)) => Some((reads - 1, value)),
            None => None,
        };
        Ok(found)
    }

    async fn claim_sale(
        &self,
        company_id: Uuid,
        sale_id: Uuid,
        version: i64,
    ) -> Result<bool, UseCaseError> {
        let mut sales = self.sales.lock().unwrap();
        let sale = sales.iter_mut().find(|(company, sale)| {
            *company == company_id && sale.id == sale_id && sale.version == version
        });
        Ok(sale.map(|(_, sale)| sale.version += 1).is_some())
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
        if self.failing_to_match {
            return Err(RepositoryError::Unexpected("finance is out".into()).into());
        }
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

    async fn purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<PurchaseRef>, UseCaseError> {
        Ok(purchase_in(&self.purchases, company_id, invoice_id, linked))
    }

    async fn input_purchase_of_note(
        &self,
        company_id: Uuid,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Result<Option<PurchaseRef>, UseCaseError> {
        Ok(purchase_in(
            &self.input_purchases,
            company_id,
            invoice_id,
            linked,
        ))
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
