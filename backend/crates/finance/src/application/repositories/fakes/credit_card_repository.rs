use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::credit_card_repository::CreditCardRepository;
use crate::enterprise::entities::credit_card::{BillFigures, CreditCard};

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

    async fn figures(
        &self,
        _company_id: Uuid,
        _card_id: Uuid,
    ) -> Result<Vec<BillFigures>, RepositoryError> {
        Ok(Vec::new())
    }
}
