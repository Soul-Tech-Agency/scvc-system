use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{Datelike, Utc};
use rust_decimal::Decimal;
use shared_kernel::events::InboxEntry;
use shared_kernel::{Actor, AssistantReach};
use uuid::Uuid;

use super::{Ports, Repositories, today};
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::expense_payment_directory::FakeExpensePaymentDirectory;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::task_directory::FakeTaskDirectory;
use crate::application::repositories::fakes::FakeProcurement;
use crate::enterprise::entities::purchase_request::{
    Purchase, PurchaseRequest, RequestInput, Selection,
};
use crate::enterprise::entities::quote::Quote;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::value_objects::request_number::RequestNumber;

pub struct Kit {
    pub company_id: Uuid,
    pub owner_id: Uuid,
    pub store: Arc<FakeProcurement>,
    pub members: Arc<FakeMemberDirectory>,
    pub tasks: Arc<FakeTaskDirectory>,
    pub expense_payments: Arc<FakeExpensePaymentDirectory>,
    pub repositories: Repositories,
    pub ports: Ports,
    pub oil: Uuid,
    pub soybean: Uuid,
}

pub fn inbox(subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: Uuid::now_v7(),
        subscriber,
    }
}

pub fn year() -> i32 {
    today().year()
}

pub fn input(item: &str) -> RequestInput {
    RequestInput {
        task_id: None,
        requested_on: None,
        item: Some(item.to_string()),
        product_id: None,
        quantity: Some(Decimal::from(10)),
        unit: Some("bag".to_string()),
        requested_by: Some("Zé (oficina)".to_string()),
        notes: None,
    }
}

pub fn pick(quote_id: Uuid, reason: Option<&str>) -> Selection {
    Selection {
        quote_id: Some(quote_id),
        reason: reason.map(str::to_string),
        ..Selection::default()
    }
}

impl Kit {
    pub fn new() -> Self {
        let company_id = Uuid::now_v7();
        let owner_id = Uuid::now_v7();
        let (oil, soybean) = (Uuid::now_v7(), Uuid::now_v7());
        let store = Arc::new(FakeProcurement::default());
        let products = Arc::new(
            FakeProductCatalog::default()
                .with(company_id, oil, "Óleo 15W40", "lubricant")
                .with(company_id, soybean, "Soja", "grain"),
        );
        let members = Arc::new(FakeMemberDirectory::default());
        members.named(owner_id, "Magno");
        let companies = Arc::new(FakeCompanyDirectory::default());
        companies.named(company_id, "Fazenda Boa Vista");
        let tasks = Arc::new(FakeTaskDirectory::default());
        let expense_payments = Arc::new(FakeExpensePaymentDirectory::default());
        Self {
            company_id,
            owner_id,
            repositories: Repositories {
                requests: store.clone(),
                settings: store.clone(),
            },
            ports: Ports {
                products,
                members: members.clone(),
                companies,
                tasks: tasks.clone(),
                expense_payments: expense_payments.clone(),
            },
            store,
            members,
            tasks,
            expense_payments,
            oil,
            soybean,
        }
    }

    pub fn owner(&self) -> Actor {
        Actor::user(None, self.owner_id, self.company_id, true, BTreeSet::new())
    }

    pub fn user(&self, user_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            user_id,
            self.company_id,
            false,
            permissions
                .iter()
                .map(|permission| permission.to_string())
                .collect(),
        )
    }

    pub fn member(&self, permissions: &[&str]) -> Actor {
        self.user(Uuid::now_v7(), permissions)
    }

    pub fn integration(&self, permissions: &[&str]) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            self.company_id,
            permissions
                .iter()
                .map(|permission| permission.to_string())
                .collect(),
        )
    }

    pub fn system(&self) -> Actor {
        Actor::system(None, self.company_id)
    }

    pub fn require_approval(&self) {
        self.seed_settings(Settings::restore(self.company_id, true, None));
    }

    pub fn require_approval_from(&self, amount: i64) {
        self.seed_settings(Settings::restore(self.company_id, true, Some(amount)));
    }

    fn seed_settings(&self, settings: Settings) {
        self.store.seed(|state| state.settings.push(settings));
    }

    pub fn seed(&self, request: &PurchaseRequest) {
        let request = request.clone();
        self.store.seed(|state| state.requests.push(request));
    }

    pub fn adopt(&self, other: &Kit) {
        let requests = other.store.state().requests.clone();
        let settings = other.store.state().settings.clone();
        self.store.seed(|state| {
            state.requests.extend(requests);
            state.settings.extend(settings);
        });
    }

    pub fn stored(&self, id: Uuid) -> PurchaseRequest {
        self.store.stored(id).unwrap()
    }

    pub fn new_request(&self, sequence: i32, item: &str) -> PurchaseRequest {
        PurchaseRequest::new(
            self.company_id,
            RequestNumber::new(year(), sequence).unwrap(),
            input(item),
            today(),
            Utc::now(),
        )
        .unwrap()
    }

    pub fn assistant(&self, user_id: Uuid, permissions: &[&str], reach: AssistantReach) -> Actor {
        Actor::assistant(
            None,
            user_id,
            self.company_id,
            false,
            permissions
                .iter()
                .map(|permission| permission.to_string())
                .collect(),
            reach,
            Uuid::now_v7(),
        )
    }

    pub fn own_task(&self) -> (Uuid, Uuid) {
        let joao = Uuid::now_v7();
        let task_id = self.tasks.task(self.company_id, "Cotação das câmeras");
        self.tasks.give(task_id, joao);
        (joao, task_id)
    }

    pub fn new_request_of(&self, task_id: Uuid, sequence: i32) -> PurchaseRequest {
        PurchaseRequest::new(
            self.company_id,
            RequestNumber::new(year(), sequence).unwrap(),
            RequestInput {
                task_id: Some(task_id),
                ..input("Câmera externa")
            },
            today(),
            Utc::now(),
        )
        .unwrap()
    }

    pub fn quoted_of(&self, task_id: Uuid, sequence: i32) -> (PurchaseRequest, [Uuid; 2]) {
        let mut request = self.new_request_of(task_id, sequence);
        let quotes = [
            Quote::new(Some("Loja A"), 25_000, 0, Utc::now()).unwrap(),
            Quote::new(Some("Loja B"), 27_000, 0, Utc::now()).unwrap(),
        ];
        let ids = [quotes[0].id(), quotes[1].id()];
        for quote in quotes {
            request.add_quote(quote).unwrap();
        }
        self.seed(&request);
        (request, ids)
    }

    pub fn waiting(&self) -> PurchaseRequest {
        let request = self.new_request(13, "Cimento CP-II 50 kg");
        self.seed(&request);
        request
    }

    pub fn quoted_request(&self) -> (PurchaseRequest, [Uuid; 3]) {
        let mut request = self.new_request(12, "Cimento CP-II 50 kg");
        let quotes = [
            Quote::new(Some("Loja A"), 3_800, 500, Utc::now()).unwrap(),
            Quote::new(Some("Loja B"), 4_100, 0, Utc::now()).unwrap(),
            Quote::new(Some("Loja C"), 3_650, 800, Utc::now()).unwrap(),
        ];
        let ids = [quotes[0].id(), quotes[1].id(), quotes[2].id()];
        for quote in quotes {
            request.add_quote(quote).unwrap();
        }
        (request, ids)
    }

    pub fn quoted(&self) -> (PurchaseRequest, [Uuid; 3]) {
        let (request, ids) = self.quoted_request();
        self.seed(&request);
        (request, ids)
    }

    pub fn awaiting(&self, chooser: Option<Uuid>) -> (PurchaseRequest, [Uuid; 3]) {
        let (mut request, ids) = self.quoted_request();
        request
            .choose(
                &pick(ids[2], Some("Entrega no mesmo dia")),
                true,
                chooser,
                Utc::now(),
            )
            .unwrap();
        self.seed(&request);
        (request, ids)
    }

    pub fn bought(&self) -> (PurchaseRequest, [Uuid; 3]) {
        let (mut request, ids) = self.quoted_request();
        request
            .buy(
                &Purchase {
                    selection: pick(ids[1], None),
                    bought_on: None,
                    bought_by: Some("Marcelino".to_string()),
                },
                false,
                Some(self.owner_id),
                today(),
                Utc::now(),
            )
            .unwrap();
        self.seed(&request);
        (request, ids)
    }

    pub async fn bought_with_reason(&self) -> PurchaseRequest {
        let mut request = self.new_request(12, "Cimento CP-II 50 kg");
        request
            .update(
                crate::enterprise::entities::purchase_request::RequestChanges {
                    notes: Some(Some("Para a obra do galpão".to_string())),
                    ..Default::default()
                },
                today(),
            )
            .unwrap();
        let quotes = [
            Quote::new(Some("Loja A"), 3_800, 500, Utc::now()).unwrap(),
            Quote::new(Some("Loja B"), 4_100, 0, Utc::now()).unwrap(),
            Quote::new(Some("Loja C"), 3_650, 800, Utc::now()).unwrap(),
        ];
        let chosen = quotes[2].id();
        for quote in quotes {
            request.add_quote(quote).unwrap();
        }
        request
            .buy(
                &Purchase {
                    selection: pick(chosen, Some("Entrega no mesmo dia")),
                    bought_on: None,
                    bought_by: Some("Marcelino".to_string()),
                },
                false,
                Some(self.owner_id),
                today(),
                Utc::now(),
            )
            .unwrap();
        self.seed(&request);
        request
    }
}
