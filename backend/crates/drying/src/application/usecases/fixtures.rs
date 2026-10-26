use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::Actor;
use shared_kernel::events::InboxEntry;
use uuid::Uuid;

use crate::application::ports::fakes::{FakeFinance, FakeProducts, FakeTickets};
use crate::application::ports::finance_directory::FinanceCategory;
use crate::application::ports::product_catalog::CatalogProduct;
use crate::application::ports::ticket_directory::InboundTotal;
use crate::application::repositories::fakes::FakeStore;

pub fn owner(company_id: Uuid) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        true,
        BTreeSet::new(),
    )
}

pub fn member(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        false,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub finance: Arc<FakeFinance>,
    pub tickets: Arc<FakeTickets>,
    pub products: Arc<FakeProducts>,
    pub lenha: Uuid,
    pub energia: Uuid,
    pub agua: Uuid,
    pub salarios: Uuid,
    pub venda: Uuid,
    pub soja: Uuid,
    pub milho: Uuid,
    pub diesel: Uuid,
}

impl World {
    pub fn new() -> Self {
        let world = Self {
            company_id: Uuid::now_v7(),
            store: Arc::new(FakeStore::default()),
            finance: Arc::new(FakeFinance::default()),
            tickets: Arc::new(FakeTickets::default()),
            products: Arc::new(FakeProducts::default()),
            lenha: Uuid::now_v7(),
            energia: Uuid::now_v7(),
            agua: Uuid::now_v7(),
            salarios: Uuid::now_v7(),
            venda: Uuid::now_v7(),
            soja: Uuid::now_v7(),
            milho: Uuid::now_v7(),
            diesel: Uuid::now_v7(),
        };
        for (id, name, kind) in [
            (world.lenha, "Lenha", "expense"),
            (world.energia, "Energia", "expense"),
            (world.agua, "Água", "expense"),
            (world.salarios, "Salários da secagem", "expense"),
            (world.venda, "Venda de grãos", "income"),
        ] {
            world.finance.categories.lock().unwrap().push((
                world.company_id,
                FinanceCategory {
                    id,
                    name: name.to_string(),
                    kind: kind.to_string(),
                },
            ));
        }
        for (id, name, category) in [
            (world.soja, "Soja", "grain"),
            (world.milho, "Milho", "grain"),
            (world.diesel, "Diesel", "input"),
        ] {
            world.products.products.lock().unwrap().push((
                world.company_id,
                CatalogProduct {
                    id,
                    name: name.to_string(),
                    category: category.to_string(),
                },
            ));
        }
        world
    }

    pub fn expense(&self, category_id: Uuid, on: &str, amount: i64) {
        self.finance.expenses.lock().unwrap().push((
            self.company_id,
            category_id,
            date(on),
            amount,
        ));
    }

    pub fn fee(&self, cents: i64) {
        self.finance
            .fees
            .lock()
            .unwrap()
            .insert(self.company_id, cents);
    }

    pub fn received(&self, product_id: Uuid, on: &str, final_kg: i64, dried_kg: i64) {
        self.tickets.totals.lock().unwrap().push((
            self.company_id,
            date(on),
            InboundTotal {
                product_id,
                final_kg,
                final_kg_with_moisture: dried_kg,
            },
        ));
    }
}
