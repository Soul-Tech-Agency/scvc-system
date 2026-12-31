use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::credit_card_repository::{
    BillDetail, BillLine, CreditCardRepository, EntryView, PayablePage, SettlementBill,
};
use crate::application::repositories::traits::title_repository::TitleFilter;
use crate::enterprise::entities::credit_card::{BillFigures, BillPayment, CardEntry, CreditCard};

/// No credit card lives in the fake: their rules are the database's, tested against it.
#[async_trait]
impl CreditCardRepository for FakeFinance {
    async fn of_accounts(
        &self,
        _company_id: Uuid,
        _account_ids: &[Uuid],
    ) -> Result<Vec<CreditCard>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn bills_closed_through(
        &self,
        _company_id: Uuid,
        _account_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, NaiveDate>, RepositoryError> {
        Ok(HashMap::new())
    }

    async fn checked_months(
        &self,
        _company_id: Uuid,
        _account_id: Uuid,
    ) -> Result<Vec<NaiveDate>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn payment(
        &self,
        _company_id: Uuid,
        _id: Uuid,
    ) -> Result<Option<BillPayment>, RepositoryError> {
        Ok(None)
    }

    async fn is_interest(
        &self,
        _company_id: Uuid,
        _transaction_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        Ok(false)
    }

    async fn figures(
        &self,
        _company_id: Uuid,
        _card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn entry(
        &self,
        _company_id: Uuid,
        _id: Uuid,
    ) -> Result<Option<EntryView>, RepositoryError> {
        Ok(None)
    }

    async fn entry_of(
        &self,
        _company_id: Uuid,
        _transaction_id: Uuid,
    ) -> Result<Option<CardEntry>, RepositoryError> {
        Ok(None)
    }

    async fn bills_of_settlements(
        &self,
        _company_id: Uuid,
        _ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<SettlementBill>>, RepositoryError> {
        Ok(HashMap::new())
    }

    async fn bill(
        &self,
        _company_id: Uuid,
        _id: Uuid,
        _hidden_partners: &[Uuid],
    ) -> Result<Option<BillDetail>, RepositoryError> {
        Ok(None)
    }

    async fn entries_outside(
        &self,
        _company_id: Uuid,
        _card_id: Uuid,
        _month: NaiveDate,
        _from: NaiveDate,
        _to: NaiveDate,
    ) -> Result<Vec<(BillLine, NaiveDate)>, RepositoryError> {
        Ok(Vec::new())
    }

    async fn payables(
        &self,
        _company_id: Uuid,
        _filter: &TitleFilter,
        _today: NaiveDate,
        _page: &PageRequest,
    ) -> Result<PayablePage, RepositoryError> {
        Ok(PayablePage {
            items: Vec::new(),
            total: 0,
            open_amount: 0,
            overdue_amount: 0,
        })
    }
}
