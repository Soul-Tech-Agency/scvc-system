use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::payment_account_repository::PaymentAccountRepository;
use crate::enterprise::entities::partner_payment_account::PartnerPaymentAccount;

const TABLE: &str = "party.partner_payment_accounts";

fn active(account: &PartnerPaymentAccount) -> bool {
    account.deleted_at().is_none()
}

fn ordered(mut accounts: Vec<PartnerPaymentAccount>) -> Vec<PartnerPaymentAccount> {
    accounts.sort_by_key(|account| (!account.is_primary(), account.created_at(), account.id()));
    accounts
}

#[derive(Default)]
pub struct FakePaymentAccountRepository {
    accounts: Mutex<Vec<PartnerPaymentAccount>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
}

impl FakePaymentAccountRepository {
    pub fn with(accounts: Vec<PartnerPaymentAccount>) -> Self {
        Self {
            accounts: Mutex::new(accounts),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<PartnerPaymentAccount> {
        self.all().into_iter().find(|account| account.id() == id)
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<PartnerPaymentAccount> {
        self.accounts.lock().unwrap().clone()
    }

    fn write(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
        insert: bool,
    ) -> Result<(), RepositoryError> {
        let mut accounts = self.accounts.lock().unwrap();
        let mut next = accounts.clone();

        if let Some(previous) = unmark {
            let stored = next
                .iter_mut()
                .find(|stored| {
                    stored.id() == previous
                        && stored.partner_id() == account.partner_id()
                        && stored.is_primary()
                        && active(stored)
                })
                .ok_or_else(|| RepositoryError::Conflict(TABLE.to_string()))?;
            stored.unmark_primary();
        }

        let position = next.iter().position(|stored| stored.id() == account.id());
        match (insert, position) {
            (true, None) => next.push(account.clone()),
            (false, Some(index))
                if next[index].company_id() == account.company_id()
                    && next[index].partner_id() == account.partner_id()
                    && active(&next[index]) =>
            {
                next[index] = account.clone()
            }
            _ => return Err(RepositoryError::Conflict(TABLE.to_string())),
        }

        let partner: Vec<&PartnerPaymentAccount> = next
            .iter()
            .filter(|stored| stored.partner_id() == account.partner_id() && active(stored))
            .collect();
        let primaries = partner.iter().filter(|stored| stored.is_primary()).count();
        let repeated = partner.iter().enumerate().any(|(index, stored)| {
            partner[index + 1..]
                .iter()
                .any(|other| stored.same_destination(other))
        });
        if repeated || primaries > 1 || (!partner.is_empty() && primaries == 0) {
            return Err(RepositoryError::Conflict(TABLE.to_string()));
        }

        *accounts = next;
        drop(accounts);
        self.actions.lock().unwrap().extend_from_slice(actions);
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
}

#[async_trait]
impl PaymentAccountRepository for FakePaymentAccountRepository {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PartnerPaymentAccount>, RepositoryError> {
        Ok(self.all().into_iter().find(|account| {
            account.company_id() == company_id
                && account.partner_id() == partner_id
                && account.id() == id
                && active(account)
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<PartnerPaymentAccount>, RepositoryError> {
        Ok(paginate(self.list_all(company_id, partner_id).await?, page))
    }

    async fn list_all(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
    ) -> Result<Vec<PartnerPaymentAccount>, RepositoryError> {
        Ok(ordered(
            self.all()
                .into_iter()
                .filter(|account| {
                    account.company_id() == company_id
                        && account.partner_id() == partner_id
                        && active(account)
                })
                .collect(),
        ))
    }

    async fn register(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.write(account, unmark, actions, events, true)
    }

    async fn save(
        &self,
        account: &PartnerPaymentAccount,
        unmark: Option<Uuid>,
        actions: &[ActionPerformed],
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        self.write(account, unmark, actions, events, false)
    }
}
