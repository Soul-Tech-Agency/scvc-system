use std::collections::HashSet;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use crate::application::ports::grain_merchant_tickets::{
    GrainMerchantTickets, LinkedMerchant, MerchantTicket,
};

#[derive(Default)]
pub struct FakeGrainMerchantTickets {
    links: Mutex<Vec<(Uuid, LinkedMerchant)>>,
    readable: Mutex<HashSet<Uuid>>,
    tickets: Mutex<Vec<(Uuid, MerchantTicket)>>,
}

impl FakeGrainMerchantTickets {
    pub fn link(&self, farm_id: Uuid, name: &str, readable: bool) -> LinkedMerchant {
        let merchant = LinkedMerchant {
            company_id: Uuid::now_v7(),
            name: name.to_string(),
            partner_id: Uuid::now_v7(),
            partner_removed: false,
            document_mismatch: false,
        };
        self.links.lock().unwrap().push((farm_id, merchant.clone()));
        if readable {
            self.readable.lock().unwrap().insert(merchant.company_id);
        }
        merchant
    }

    pub fn hide(&self, merchant: &LinkedMerchant) {
        self.readable.lock().unwrap().remove(&merchant.company_id);
    }

    pub fn change_document(&self, merchant: &LinkedMerchant) {
        for (_, link) in self.links.lock().unwrap().iter_mut() {
            if link.company_id == merchant.company_id {
                link.document_mismatch = true;
            }
        }
    }

    pub fn ticket(&self, merchant: &LinkedMerchant, code: &str, at: &str, net: i64) -> Uuid {
        let id = Uuid::now_v7();
        self.tickets.lock().unwrap().push((
            merchant.partner_id,
            MerchantTicket {
                id,
                code: code.to_string(),
                product_name: Some("Soja".to_string()),
                weighed_at: at.parse().unwrap(),
                net_grams: net,
                final_grams: net - 1_000_000,
            },
        ));
        id
    }

    pub fn correct(&self, id: Uuid, net: i64) {
        for (_, ticket) in self.tickets.lock().unwrap().iter_mut() {
            if ticket.id == id {
                ticket.net_grams = net;
            }
        }
    }

    pub fn undo(&self, id: Uuid) {
        self.tickets
            .lock()
            .unwrap()
            .retain(|(_, ticket)| ticket.id != id);
    }

    fn of(&self, merchant: &LinkedMerchant) -> Vec<MerchantTicket> {
        self.tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|(partner_id, _)| *partner_id == merchant.partner_id)
            .map(|(_, ticket)| ticket.clone())
            .collect()
    }
}

#[async_trait]
impl GrainMerchantTickets for FakeGrainMerchantTickets {
    async fn linked_to(&self, farm_id: Uuid) -> Result<Vec<LinkedMerchant>, UseCaseError> {
        Ok(self
            .links
            .lock()
            .unwrap()
            .iter()
            .filter(|(farm, _)| *farm == farm_id)
            .map(|(_, merchant)| merchant.clone())
            .collect())
    }

    async fn allows(&self, merchant_id: Uuid, _user_id: Uuid) -> Result<bool, UseCaseError> {
        Ok(self.readable.lock().unwrap().contains(&merchant_id))
    }

    async fn search(
        &self,
        merchant: &LinkedMerchant,
        from: NaiveDate,
        to: NaiveDate,
        limit: u8,
    ) -> Result<Vec<MerchantTicket>, UseCaseError> {
        let mut found = self.of(merchant);
        found.retain(|ticket| (from..=to).contains(&ticket.weighed_on()));
        found.sort_by_key(|ticket| std::cmp::Reverse((ticket.weighed_at, ticket.id)));
        found.truncate(usize::from(limit));
        Ok(found)
    }

    async fn find(
        &self,
        merchant: &LinkedMerchant,
        ids: &[Uuid],
    ) -> Result<Vec<MerchantTicket>, UseCaseError> {
        let mut found = self.of(merchant);
        found.retain(|ticket| ids.contains(&ticket.id));
        Ok(found)
    }
}
