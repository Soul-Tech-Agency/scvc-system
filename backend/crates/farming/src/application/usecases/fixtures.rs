use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::Actor;
use shared_kernel::events::InboxEntry;
use uuid::Uuid;

use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::ports::fakes::grain_merchant_tickets::FakeGrainMerchantTickets;
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
use crate::application::ports::harvest_catalog::CatalogHarvest;
use crate::application::repositories::fakes::store::FakeStore;
use crate::application::usecases::harvest_record::HarvestRecordDeps;
use crate::application::usecases::planting::PlantingDeps;
use crate::enterprise::entities::field::Field;
use crate::enterprise::entities::harvest_record::{HarvestRecord, NewHarvestRecord};
use crate::enterprise::entities::machine::Machine;
use crate::enterprise::entities::planting::{NewPlanting, Planting};
use crate::enterprise::entities::property::Property;
use crate::enterprise::value_objects::machine_kind::MachineKind;

pub fn system(company_id: Uuid) -> Actor {
    Actor::system(Some(Uuid::now_v7()), company_id)
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub struct World {
    pub company_id: Uuid,
    pub store: Arc<FakeStore>,
    pub harvests: Arc<FakeHarvestCatalog>,
    pub finance: Arc<FakeFinanceDirectory>,
    pub partners: Arc<FakePartnerDirectory>,
    pub stock: Arc<FakeStockDirectory>,
    pub tickets: Arc<FakeGrainMerchantTickets>,
}

impl World {
    pub fn new() -> Self {
        Self {
            company_id: Uuid::now_v7(),
            store: Arc::new(FakeStore::default()),
            harvests: Arc::new(FakeHarvestCatalog::default()),
            finance: Arc::new(FakeFinanceDirectory::default()),
            partners: Arc::new(FakePartnerDirectory::default()),
            stock: Arc::new(FakeStockDirectory::default()),
            tickets: Arc::new(FakeGrainMerchantTickets::default()),
        }
    }

    pub fn planting_deps(&self) -> PlantingDeps {
        PlantingDeps {
            properties: self.store.clone(),
            fields: self.store.clone(),
            plantings: self.store.clone(),
            applications: self.store.clone(),
            harvest_records: self.store.clone(),
            harvests: self.harvests.clone(),
            finance: self.finance.clone(),
        }
    }

    pub fn harvest_record_deps(&self) -> HarvestRecordDeps {
        HarvestRecordDeps {
            properties: self.store.clone(),
            fields: self.store.clone(),
            plantings: self.store.clone(),
            harvest_records: self.store.clone(),
            harvests: self.harvests.clone(),
            partners: self.partners.clone(),
            tickets: self.tickets.clone(),
        }
    }

    pub fn owner(&self) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            self.company_id,
            true,
            BTreeSet::new(),
        )
    }

    pub fn member(&self, permissions: &[&str]) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            self.company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub fn stranger(&self) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            Uuid::now_v7(),
            true,
            BTreeSet::new(),
        )
    }

    pub fn property(&self, name: &str) -> Property {
        let property = Property::new(self.company_id, name).unwrap();
        self.store.add_property(property.clone());
        property
    }

    pub fn removed_property(&self, name: &str) -> Property {
        let mut property = Property::new(self.company_id, name).unwrap();
        property.remove(chrono::Utc::now());
        self.store.add_property(property.clone());
        property
    }

    pub fn field(&self, property: Option<&Property>, name: &str, area_m2: i64) -> Field {
        let field = Field::new(self.company_id, property.map(Property::id), name, area_m2).unwrap();
        self.store.add_field(field.clone());
        field
    }

    pub fn removed_field(&self, property: Option<&Property>, name: &str) -> Field {
        let mut field =
            Field::new(self.company_id, property.map(Property::id), name, 10_000).unwrap();
        field.remove(chrono::Utc::now());
        self.store.add_field(field.clone());
        field
    }

    pub fn machine(&self, name: &str) -> Machine {
        let machine = Machine::new(self.company_id, name, MachineKind::Tractor, None).unwrap();
        self.store.add_machine(machine.clone());
        machine
    }

    pub fn soybean(&self) -> CatalogHarvest {
        self.harvests.add(
            self.company_id,
            "Soja 2025/26",
            "soybean",
            None,
            ("2025-09-01", "2026-04-30"),
        )
    }

    pub fn corn_second(&self) -> CatalogHarvest {
        self.harvests.add(
            self.company_id,
            "Milho safrinha 2026",
            "corn",
            Some("second"),
            ("2026-01-01", "2026-08-31"),
        )
    }

    pub fn planting(&self, field: &Field, harvest: &CatalogHarvest) -> Planting {
        let planting = Planting::new(NewPlanting {
            field,
            harvest_id: harvest.id,
            planted_area_m2: None,
            planted_on: None,
            cultivar: None,
        })
        .unwrap();
        self.store.add_planting(planting.clone());
        planting
    }

    pub fn harvest_record(
        &self,
        planting: &Planting,
        net_grams: i64,
        final_grams: i64,
    ) -> HarvestRecord {
        let field = self.store.field(planting.field_id()).unwrap();
        let record = HarvestRecord::new(NewHarvestRecord {
            planting,
            field: &field,
            today: "2026-04-30".parse().unwrap(),
            harvested_on: "2026-03-10".parse().unwrap(),
            net_grams,
            final_grams,
            destination_id: None,
            ticket_code: None,
            notes: None,
        })
        .unwrap();
        self.store.add_harvest_record(record.clone());
        record
    }
}
