use std::collections::BTreeSet;
use std::sync::Arc;

use std::sync::Mutex;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::fakes::{
    FakeClock, FakeFinance, FakeMemberships, FakeProducts, FakeTickets,
};
use crate::application::ports::finance_directory::FinanceCategory;
use crate::application::ports::product_catalog::CatalogProduct;
use crate::application::ports::ticket_directory::InboundTotal;
use crate::application::repositories::fakes::FakeStore;
use crate::application::usecases::shift::ShiftSources;
use crate::enterprise::entities::dryer::Dryer;
use crate::enterprise::entities::silo::Silo;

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

pub fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

pub fn integration(company_id: Uuid, granted: &[&str]) -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company_id,
        granted.iter().map(|value| value.to_string()).collect(),
    )
}

pub fn invalid<T>(result: Result<T, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
        Err(other) => panic!("expected invalid, got {other:?}"),
        Ok(_) => panic!("expected invalid, got Ok"),
    }
}

pub fn conflict<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Conflict { code, .. }) => code,
        Err(other) => panic!("expected a conflict, got {other:?}"),
        Ok(_) => panic!("expected a conflict, got Ok"),
    }
}

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub finance: Arc<FakeFinance>,
    pub tickets: Arc<FakeTickets>,
    pub products: Arc<FakeProducts>,
    pub memberships: Arc<FakeMemberships>,
    pub clock: Arc<FakeClock>,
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
            memberships: Arc::new(FakeMemberships::default()),
            clock: Arc::new(FakeClock(Mutex::new(at("2026-04-01T12:00:00Z")))),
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

impl World {
    pub fn sources(&self) -> ShiftSources {
        ShiftSources {
            shift_repository: self.store.clone(),
            dryer_repository: self.store.clone(),
            silo_repository: self.store.clone(),
            membership_directory: self.memberships.clone(),
            product_catalog: self.products.clone(),
            clock: self.clock.clone(),
        }
    }

    pub fn now(&self, text: &str) {
        *self.clock.0.lock().unwrap() = at(text);
    }

    pub fn add_member(&self, user_id: Uuid, name: &str) {
        self.memberships
            .members
            .lock()
            .unwrap()
            .push((self.company_id, user_id, name.to_string()));
    }

    pub fn operator(&self, name: &str, granted: &[&str]) -> Actor {
        let actor = member(self.company_id, granted);
        self.add_member(actor.user_id().unwrap(), name);
        actor
    }

    pub fn dryer(&self, name: &str) -> Uuid {
        let dryer = Dryer::new(self.company_id, name, None).unwrap();
        let id = dryer.id();
        self.store.add_dryer(dryer);
        id
    }

    pub fn silo(&self, name: &str) -> Uuid {
        let silo = Silo::new(self.company_id, name).unwrap();
        let id = silo.id();
        self.store.add_silo(silo);
        id
    }
}

pub const OPEN_DATE: &str = "2026-03-15";

pub fn decimal(text: &str) -> rust_decimal::Decimal {
    text.parse().unwrap()
}

impl World {
    pub async fn open_shift(
        &self,
        actor: &Actor,
        dryer_id: Uuid,
        period: &str,
    ) -> crate::enterprise::entities::shift::Shift {
        crate::application::usecases::shift::register::RegisterShiftUseCase::new(self.sources())
            .handle(
                actor,
                crate::application::usecases::shift::register::RegisterShiftRequest {
                    dryer_id,
                    date: date(OPEN_DATE),
                    period: period.to_string(),
                    operator_user_id: None,
                    helper_name: None,
                    product_id: None,
                    notes: None,
                    readings: Vec::new(),
                },
            )
            .await
            .unwrap()
            .data
    }
}
