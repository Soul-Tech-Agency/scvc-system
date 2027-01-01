use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::Actor;
use shared_kernel::events::{ActionPerformed, Event, EventEnvelope, InboxEntry};
use shared_kernel::storage::InMemoryFileStorage;
use uuid::Uuid;

use super::{Ports, Repositories};
use crate::application::ports::fakes::fiscal_note_directory::FakeFiscalNoteDirectory;
use crate::application::ports::fakes::harvest_catalog::FakeHarvestCatalog;
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::ports::fakes::planting_directory::FakePlantingDirectory;
use crate::application::ports::fakes::product_catalog::FakeProductCatalog;
use crate::application::ports::fakes::purchase_request_directory::FakePurchaseRequestDirectory;
use crate::application::ports::fakes::stock_directory::FakeStockDirectory;
use crate::application::ports::fakes::ticket_directory::FakeTicketDirectory;
use crate::application::ports::harvest_catalog::HarvestInfo;
use crate::application::ports::product_catalog::ProductInfo;
use crate::application::ports::ticket_directory::TicketInfo;
use crate::application::repositories::fakes::FakeFinance;
use crate::application::repositories::fakes::fiscal_note_title_repository::FakeFiscalNoteTitles;
use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::entities::board_price::{BoardPrice, BoardPriceRecord};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::producer_withholding::ProducerWithholding;
use crate::enterprise::entities::withholding_tax::{WithholdingTax, WithholdingTaxDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_number::ContractNumber;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::ticket_direction::TicketDirection;
use crate::enterprise::value_objects::withholding_rate::WithholdingRate;

pub const SACK: i64 = 60_000;

pub const PARTNER_NAMES: [&str; 6] = [
    "João da Silva",
    "Cerealista Boa Safra",
    "Posto Estrada",
    "Transportes Rápidos",
    "Receita Federal",
    "Valdemar Corretor",
];

pub fn sacks(count: i64) -> i64 {
    count * SACK
}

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

/// Given beside `title:read`: a member who sees the bills and not each person's pay, as
/// `title_without_salary:read` alone will make them.
pub const WITHOUT_PAY: &str = "test:without_pay";

pub fn hides_pay(actor: &Actor) -> bool {
    actor.hides_pay() || (!actor.is_owner() && actor.has(WITHOUT_PAY))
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

/// A name no other test uses, without digits: never read as a card number.
pub fn unique_name(prefix: &str) -> String {
    let letters: String = Uuid::now_v7().simple().to_string()[20..]
        .bytes()
        .map(|byte| match byte {
            b'0'..=b'9' => char::from(byte - b'0' + b'g'),
            letter => char::from(letter),
        })
        .collect();
    format!("{prefix} {letters}")
}

pub fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

pub fn moment(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

pub fn decode<E: Event>(envelope: &EventEnvelope) -> E {
    assert_eq!(envelope.event_type, E::TYPE);
    envelope.decode().unwrap()
}

pub fn personal_values(action: &ActionPerformed) -> Vec<serde_json::Value> {
    action
        .personal_fields
        .iter()
        .flat_map(|path| {
            [&action.before, &action.after]
                .into_iter()
                .flatten()
                .filter_map(move |state| state.pointer(path).cloned())
        })
        .collect()
}

pub fn assert_text_is_absent(action: &ActionPerformed, texts: &[&str]) {
    for state in [&action.before, &action.after].into_iter().flatten() {
        let mut leaves = Vec::new();
        text_leaves(state, "", &mut leaves);
        for (path, text) in leaves {
            for absent in texts {
                assert!(
                    !text.contains(absent),
                    "{} copies {absent:?} at {path}",
                    action.action
                );
            }
        }
    }
}

fn text_leaves(value: &serde_json::Value, path: &str, found: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::String(text) => found.push((path.to_string(), text.clone())),
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                text_leaves(item, &format!("{path}/{index}"), found);
            }
        }
        serde_json::Value::Object(fields) => {
            for (key, item) in fields {
                text_leaves(item, &format!("{path}/{key}"), found);
            }
        }
        _ => {}
    }
}

/// Checks that every typed text of the record sits on a path the action marks personal, and
/// that no partner name leaks into it. Unlike `assert_typed_text_is_personal` it accepts marked
/// paths that hold numbers (a price, a quantity).
pub fn assert_typed_text_sits_on_personal_paths(action: &ActionPerformed, typed: &[&str]) {
    let mut seen: Vec<String> = Vec::new();
    for state in [&action.before, &action.after].into_iter().flatten() {
        let mut leaves = Vec::new();
        text_leaves(state, "", &mut leaves);
        for (path, text) in leaves {
            if typed.contains(&text.as_str()) {
                assert!(
                    action.personal_fields.contains(&path),
                    "{text:?} sits at {path}, which {} does not mark as personal",
                    action.action
                );
                seen.push(text.clone());
            }
            for name in PARTNER_NAMES {
                assert!(
                    !text.contains(name),
                    "{} copies the partner name {name:?} at {path}",
                    action.action
                );
            }
        }
    }
    for text in typed {
        assert!(
            seen.iter().any(|found| found == text),
            "{text:?} is not in the record of {}",
            action.action
        );
    }
}

pub fn assert_typed_text_is_personal(action: &ActionPerformed, typed: &[&str]) {
    assert_typed_text_sits_on_personal_paths(action, typed);
    for path in &action.personal_fields {
        let resolves = [&action.before, &action.after]
            .into_iter()
            .flatten()
            .any(|state| {
                state
                    .pointer(path)
                    .is_some_and(|value| value.is_string() || value.is_number())
            });
        assert!(
            resolves,
            "{path} marked by {} holds no text or number in before or after",
            action.action
        );
    }
}

pub struct Kit {
    pub company_id: Uuid,
    pub store: Arc<FakeFinance>,
    pub storage: Arc<InMemoryFileStorage>,
    pub repositories: Repositories,
    pub ports: Ports,
    pub partners: Arc<FakePartnerDirectory>,
    pub tickets: Arc<FakeTicketDirectory>,
    pub stock: Arc<FakeStockDirectory>,
    pub members: Arc<FakeMemberDirectory>,
    pub plantings: Arc<FakePlantingDirectory>,
    pub purchase_requests: Arc<FakePurchaseRequestDirectory>,
    pub fiscal_notes: Arc<FakeFiscalNoteDirectory>,
    pub soybean: ProductInfo,
    pub corn: ProductInfo,
    pub diesel: ProductInfo,
    pub harvest: HarvestInfo,
    pub old_harvest: HarvestInfo,
    pub corn_harvest: HarvestInfo,
    pub producer: Uuid,
    pub buyer: Uuid,
    pub supplier: Uuid,
    pub carrier: Uuid,
    pub government: Uuid,
    pub broker: Uuid,
}

pub fn repositories(store: &Arc<FakeFinance>) -> Repositories {
    Repositories {
        accounts: store.clone(),
        cards: store.clone(),
        credit_cards: store.clone(),
        paid_by_other: store.clone(),
        transactions: store.clone(),
        categories: store.clone(),
        titles: store.clone(),
        settlements: store.clone(),
        board_prices: store.clone(),
        settings: store.clone(),
        contracts: store.clone(),
        contract_attachments: store.clone(),
        partner_contract_attachments: store.clone(),
        fixations: store.clone(),
        links: store.clone(),
        purchases: store.clone(),
        fiscal_note_titles: Arc::new(FakeFiscalNoteTitles::new(store.clone())),
        sales: store.clone(),
        company_withdrawals: store.clone(),
        withdrawals: store.clone(),
        input_purchases: store.clone(),
        employee_payments: store.clone(),
        freights: store.clone(),
        withholding_taxes: store.clone(),
        monthly_withholdings: store.clone(),
        purchase_withholdings: store.clone(),
        brokerages: store.clone(),
        commissions: store.clone(),
        quality_standards: store.clone(),
        harvest_closings: store.clone(),
        partner_contracts: store.clone(),
        service_contracts: store.clone(),
        service_contract_attachments: Arc::new(
            crate::application::repositories::fakes::service_contract_repository::FakeServiceAttachments(
                store.clone(),
            ),
        ),
        documents: Arc::new(
            crate::application::repositories::fakes::document_repository::NoDocuments,
        ),
        expense_report: store.clone(),
        sharing: store.clone(),
        shareholders: store.clone(),
        competence: store.clone(),
        write_idempotency: store.clone(),
        unit_of_work: store.clone(),
    }
}

fn product(name: &str, category: &str, subcategory: &str, unit: &str) -> ProductInfo {
    ProductInfo {
        id: Uuid::now_v7(),
        name: name.to_string(),
        category: category.to_string(),
        subcategory: Some(subcategory.to_string()),
        unit: unit.to_string(),
        package_grams: None,
    }
}

fn harvest(name: &str, crop: &str, starts_on: &str, ends_on: &str) -> HarvestInfo {
    HarvestInfo {
        id: Uuid::now_v7(),
        name: name.to_string(),
        crop: crop.to_string(),
        starts_on: date(starts_on),
        ends_on: date(ends_on),
    }
}

impl Kit {
    pub fn new() -> Self {
        let company_id = Uuid::now_v7();
        let store = Arc::new(FakeFinance::default());
        let soybean = product("Soja", "grain", "soybean", "kilogram");
        let corn = product("Milho", "grain", "corn", "kilogram");
        let diesel = product("Diesel S10", "fuel", "diesel_s10", "liter");
        let harvest_now = harvest("Soja 2025/26", "soybean", "2025-09-01", "2026-04-30");
        let old_harvest = harvest("Soja 2024/25", "soybean", "2024-09-01", "2025-04-30");
        let corn_harvest = harvest("Milho 2026", "corn", "2026-01-01", "2026-08-31");
        let producer = Uuid::now_v7();
        let buyer = Uuid::now_v7();
        let supplier = Uuid::now_v7();
        let carrier = Uuid::now_v7();
        let government = Uuid::now_v7();
        let broker = Uuid::now_v7();
        let partners = Arc::new(
            FakePartnerDirectory::default()
                .with(company_id, producer, PARTNER_NAMES[0])
                .with(company_id, buyer, PARTNER_NAMES[1])
                .with(company_id, supplier, PARTNER_NAMES[2])
                .with(company_id, carrier, PARTNER_NAMES[3])
                .with(company_id, government, PARTNER_NAMES[4])
                .with(company_id, broker, PARTNER_NAMES[5]),
        );
        let products = Arc::new(
            FakeProductCatalog::default()
                .with(company_id, soybean.clone())
                .with(company_id, corn.clone())
                .with(company_id, diesel.clone()),
        );
        let harvests = Arc::new(
            FakeHarvestCatalog::default()
                .with(company_id, harvest_now.clone())
                .with(company_id, old_harvest.clone())
                .with(company_id, corn_harvest.clone()),
        );
        let tickets = Arc::new(FakeTicketDirectory::default());
        let stock = Arc::new(FakeStockDirectory::default());
        let members = Arc::new(FakeMemberDirectory::default());
        let plantings = Arc::new(FakePlantingDirectory::default());
        let purchase_requests = Arc::new(FakePurchaseRequestDirectory::default());
        Self {
            company_id,
            repositories: repositories(&store),
            ports: Ports {
                partners: partners.clone(),
                products: products.clone(),
                harvests: harvests.clone(),
                tickets: tickets.clone(),
                stock: stock.clone(),
                members: members.clone(),
                plantings: plantings.clone(),
                purchase_requests: purchase_requests.clone(),
            },
            store,
            storage: Arc::new(InMemoryFileStorage::default()),
            members,
            plantings,
            purchase_requests,
            fiscal_notes: Arc::new(FakeFiscalNoteDirectory::default()),
            partners,
            tickets,
            stock,
            soybean,
            corn,
            diesel,
            harvest: harvest_now,
            old_harvest,
            corn_harvest,
            producer,
            buyer,
            supplier,
            carrier,
            government,
            broker,
        }
    }

    pub fn withholding_tax(
        &self,
        name: &str,
        rate: i32,
        withheld_by_default: bool,
    ) -> WithholdingTax {
        let tax = WithholdingTax::new(WithholdingTaxDraft {
            company_id: self.company_id,
            name,
            rate: WithholdingRate::new(rate).unwrap(),
            withheld_by_default,
            active: true,
            payee_id: self.government,
            due_day: 20,
            due_day_adjustment:
                crate::enterprise::value_objects::due_day_adjustment::DueDayAdjustment::default(),
        })
        .unwrap();
        self.store_tax(&tax);
        tax
    }

    pub fn store_tax(&self, tax: &WithholdingTax) {
        self.store.seed(|state| {
            state
                .withholding_taxes
                .retain(|stored| stored.id() != tax.id());
            state.withholding_taxes.push(tax.clone());
        });
    }

    pub fn producer_setting(&self, tax: &WithholdingTax, withheld: bool) {
        let setting = ProducerWithholding::new(self.company_id, self.producer, tax.id(), withheld);
        self.store
            .seed(|state| state.producer_withholdings.push(setting));
    }

    pub fn owner(&self) -> Actor {
        owner(self.company_id)
    }

    pub fn member(&self, granted: &[&str]) -> Actor {
        member(self.company_id, granted)
    }

    pub fn system(&self) -> Actor {
        system(self.company_id)
    }

    pub fn employee(&self, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.partners.set(self.company_id, id, name);
        self.partners.set_types(
            self.company_id,
            id,
            &[shared_kernel::value_objects::PartnerType::Employee],
        );
        id
    }

    pub fn categories(&self) -> Vec<Category> {
        let defaults = Category::defaults(self.company_id).unwrap();
        self.store
            .seed(|state| state.categories.extend(defaults.iter().cloned()));
        defaults
    }

    pub fn category(&self, name: &str) -> Category {
        let existing = self
            .store
            .state()
            .categories
            .iter()
            .find(|category| category.company_id() == self.company_id && category.name() == name)
            .cloned();
        existing.unwrap_or_else(|| {
            self.categories()
                .into_iter()
                .find(|category| category.name() == name)
                .unwrap()
        })
    }

    pub fn expense(&self) -> Category {
        self.category("Energia")
    }

    pub fn income(&self) -> Category {
        self.category("Outras receitas")
    }

    pub fn account(&self, name: &str, opening_balance: i64) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Cash,
            None,
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        self.store
            .seed(|state| state.accounts.push(account.clone()));
        account
    }

    pub fn card_account(&self, name: &str, opening_balance: i64) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Card,
            None,
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        self.store
            .seed(|state| state.accounts.push(account.clone()));
        account
    }

    pub fn bank_account(&self, name: &str, opening_balance: i64) -> Account {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Bank,
            Some(BankDetails::new("001", "1234", "98765-0").unwrap()),
            opening_balance,
            date("2026-01-01"),
        )
        .unwrap();
        self.store
            .seed(|state| state.accounts.push(account.clone()));
        account
    }

    pub fn noted(&self, mut contract: Contract, notes: &str) -> Contract {
        contract.set_notes(Some(notes)).unwrap();
        self.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != contract.id());
            state.contracts.push(contract.clone());
        });
        contract
    }

    pub fn numbered(&self, mut contract: Contract, number: &str) -> Contract {
        contract.set_number(ContractNumber::new(number).unwrap());
        self.store.seed(|state| {
            state
                .contracts
                .retain(|stored| stored.id() != contract.id());
            state.contracts.push(contract.clone());
        });
        contract
    }

    pub fn contract_of_another_company(
        &self,
        kind: ContractKind,
        number: Option<&str>,
    ) -> Contract {
        let mut contract = Contract::new(
            Uuid::now_v7(),
            ContractTerms {
                kind,
                partner_id: Uuid::now_v7(),
                product_id: self.soybean.id,
                harvest_id: self.harvest.id,
                quantity: Some(sacks(500)),
                agreed_value: None,
                pricing: Pricing::Fixed(6_500),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        if let Some(number) = number {
            contract.set_number(ContractNumber::new(number).unwrap());
        }
        self.store
            .seed(|state| state.contracts.push(contract.clone()));
        contract
    }

    pub fn board_price(&self, product_id: Uuid, effective_at: &str, price: i64) -> BoardPrice {
        self.board_price_of(self.company_id, product_id, effective_at, price)
    }

    pub fn board_price_of(
        &self,
        company_id: Uuid,
        product_id: Uuid,
        effective_at: &str,
        price: i64,
    ) -> BoardPrice {
        let entry = BoardPrice::restore(BoardPriceRecord {
            id: Uuid::now_v7(),
            company_id,
            product_id,
            effective_at: moment(effective_at),
            price_per_sack: price,
            created_at: Utc::now(),
        })
        .unwrap();
        self.store
            .seed(|state| state.board_prices.push(entry.clone()));
        entry
    }

    pub fn contract(
        &self,
        kind: ContractKind,
        sacks_count: i64,
        pricing: Pricing,
        modality: PaymentModality,
        term_days: Option<i32>,
        due_on: Option<&str>,
    ) -> Contract {
        let partner_id = match kind {
            ContractKind::Purchase => self.producer,
            ContractKind::Sale => self.buyer,
        };
        let contract = Contract::new(
            self.company_id,
            ContractTerms {
                kind,
                partner_id,
                product_id: self.soybean.id,
                harvest_id: self.harvest.id,
                quantity: Some(sacks(sacks_count)),
                agreed_value: None,
                pricing,
                premium: if kind == ContractKind::Purchase && pricing.is_to_be_fixed() {
                    Some(100)
                } else {
                    None
                },
                payment_modality: modality,
                payment_term_days: term_days,
                payment_due_on: due_on.map(date),
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        self.store
            .seed(|state| state.contracts.push(contract.clone()));
        contract
    }

    pub fn ticket(&self, direction: TicketDirection, net_weight_kg: i64) -> TicketInfo {
        let ticket = TicketInfo {
            id: Uuid::now_v7(),
            scale_code: "000123".to_string(),
            direction,
            net_weight_kg,
            carrier_id: Some(self.carrier),
            second_weighing_at: moment("2026-03-10T14:00:00Z"),
        };
        self.tickets.set(self.company_id, ticket.clone());
        ticket
    }
}

impl Kit {
    pub fn manual_transaction(
        &self,
        account: &crate::enterprise::entities::account::Account,
        direction: crate::enterprise::value_objects::cash_direction::CashDirection,
        amount: i64,
        occurred_on: &str,
    ) -> crate::enterprise::entities::transaction::Transaction {
        use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
        use crate::enterprise::value_objects::cash_direction::CashDirection;
        use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

        let category = match direction {
            CashDirection::In => self.income(),
            CashDirection::Out => self.expense(),
        };
        let transaction = Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: account.id(),
            direction,
            amount,
            occurred_on: date(occurred_on),
            description: "Lançamento",
            origin: TransactionOrigin::Manual(category.id()),
        })
        .unwrap();
        self.store
            .seed(|state| state.transactions.push(transaction.clone()));
        transaction
    }

    pub fn out_transaction(
        &self,
        account: &crate::enterprise::entities::account::Account,
        amount: i64,
        occurred_on: &str,
        description: &str,
    ) -> crate::enterprise::entities::transaction::Transaction {
        use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
        use crate::enterprise::value_objects::cash_direction::CashDirection;
        use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

        let transaction = Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: account.id(),
            direction: CashDirection::Out,
            amount,
            occurred_on: date(occurred_on),
            description,
            origin: TransactionOrigin::Manual(self.expense().id()),
        })
        .unwrap();
        self.store
            .seed(|state| state.transactions.push(transaction.clone()));
        transaction
    }
}

impl Kit {
    pub fn manual_title(
        &self,
        kind: crate::enterprise::value_objects::title_kind::TitleKind,
        due_on: &str,
        amount: i64,
    ) -> crate::enterprise::entities::title::Title {
        use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        let (partner_id, category) = match kind {
            TitleKind::Payable => (self.supplier, self.expense()),
            TitleKind::Receivable => (self.buyer, self.income()),
        };
        let title = Title::new(TitleDraft {
            company_id: self.company_id,
            kind,
            partner_id: Some(partner_id),
            description: "Conta manual",
            category_id: category.id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date(due_on),
                amount,
            }],
        })
        .unwrap();
        self.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    pub fn payee_less_title(
        &self,
        due_on: &str,
        amount: i64,
    ) -> crate::enterprise::entities::title::Title {
        use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
        use crate::enterprise::value_objects::title_kind::TitleKind;
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        let title = Title::new(TitleDraft {
            company_id: self.company_id,
            kind: TitleKind::Payable,
            partner_id: None,
            description: "Energia 10/2026",
            category_id: self.expense().id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date(due_on),
                amount,
            }],
        })
        .unwrap();
        self.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    pub fn month_payables(&self) -> Vec<crate::enterprise::entities::title::Title> {
        use crate::enterprise::value_objects::title_origin::TitleOriginKind;

        let mut titles: Vec<_> = self
            .store
            .live_titles()
            .into_iter()
            .filter(|title| title.origin().kind() == TitleOriginKind::MonthlyWithholding)
            .collect();
        titles.sort_by_key(|title| title.installments()[0].due_on());
        titles
    }

    pub fn payable_of(&self, purchase_id: Uuid) -> crate::enterprise::entities::title::Title {
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        self.store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Purchase(purchase_id))
            .unwrap()
    }

    pub fn planting(&self, field_name: &str, removed: bool) -> Uuid {
        let id = Uuid::now_v7();
        self.plantings.set(
            self.company_id,
            crate::application::ports::planting_directory::PlantingInfo {
                id,
                field_name: field_name.to_string(),
                harvest_id: self.harvest.id,
                removed,
            },
        );
        id
    }

    pub fn machine(&self, name: &str, active: bool) -> Uuid {
        let id = Uuid::now_v7();
        self.plantings.set_machine(
            self.company_id,
            crate::application::ports::planting_directory::MachineInfo {
                id,
                name: name.to_string(),
                active,
            },
        );
        id
    }

    pub fn purchase_request(&self, number: &str, status: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.purchase_requests.set(
            self.company_id,
            crate::application::ports::purchase_request_directory::PurchaseRequestInfo {
                id,
                number: number.to_string(),
                status: status.to_string(),
                item: "Cimento".to_string(),
                version: 3,
            },
        );
        id
    }

    pub fn store_title(&self, title: &crate::enterprise::entities::title::Title) {
        self.store.seed(|state| {
            state.titles.retain(|stored| stored.id() != title.id());
            state.titles.push(title.clone());
        });
    }
}

impl Kit {
    pub fn settings(&self, fee: Option<i64>) {
        let mut settings =
            crate::enterprise::entities::settings::Settings::defaults(self.company_id);
        if let Some(fee) = fee {
            settings.set_drying_cleaning_fee(fee).unwrap();
        }
        self.store.seed(|state| {
            state
                .settings
                .retain(|stored| stored.company_id() != settings.company_id());
            state.settings.push(settings);
        });
    }

    /// The business days buyers and producers have when there is no contract.
    pub fn payment_terms(&self, buyer: Option<i32>, producer: Option<i32>) {
        let mut settings =
            crate::enterprise::entities::settings::Settings::defaults(self.company_id);
        settings.set_buyer_payment_days(buyer).unwrap();
        settings.set_producer_payment_days(producer).unwrap();
        self.store.seed(|state| {
            state
                .settings
                .retain(|stored| stored.company_id() != settings.company_id());
            state.settings.push(settings);
        });
    }
}

impl Kit {
    pub fn sale(
        &self,
        buyer_id: Uuid,
        sacks_count: i64,
        occurred_at: &str,
    ) -> crate::enterprise::entities::sale::Sale {
        self.sale_of(Some(buyer_id), sacks_count, occurred_at)
    }

    pub fn sale_without_buyer(
        &self,
        sacks_count: i64,
        occurred_at: &str,
    ) -> crate::enterprise::entities::sale::Sale {
        self.sale_of(None, sacks_count, occurred_at)
    }

    fn sale_of(
        &self,
        buyer_id: Option<Uuid>,
        sacks_count: i64,
        occurred_at: &str,
    ) -> crate::enterprise::entities::sale::Sale {
        use crate::enterprise::entities::sale::{Sale, SaleDraft};
        use shared_kernel::value_objects::MovementKind;

        let sale = Sale::new(SaleDraft {
            company_id: self.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id,
            product_id: self.soybean.id,
            quantity: sacks(sacks_count),
            occurred_at: moment(occurred_at),
            harvest_id: Some(self.harvest.id),
        })
        .unwrap();
        self.store.seed(|state| state.sales.push(sale.clone()));
        sale
    }

    pub fn store_sale(&self, sale: &crate::enterprise::entities::sale::Sale) {
        self.store.seed(|state| {
            state.sales.retain(|stored| stored.id() != sale.id());
            state.sales.push(sale.clone());
        });
    }

    pub fn fixation(
        &self,
        contract: &Contract,
        sacks_count: i64,
        price: i64,
        fixed_on: &str,
    ) -> crate::enterprise::entities::fixation::Fixation {
        let fixation = crate::enterprise::entities::fixation::Fixation::new(
            self.company_id,
            contract.id(),
            sacks(sacks_count),
            price,
            date(fixed_on),
        )
        .unwrap();
        self.store
            .seed(|state| state.fixations.push(fixation.clone()));
        fixation
    }
}

impl Kit {
    pub fn withdrawal(
        &self,
        sacks_count: i64,
        occurred_at: &str,
    ) -> crate::enterprise::entities::withdrawal::Withdrawal {
        use crate::enterprise::entities::withdrawal::{Withdrawal, WithdrawalDraft};

        let withdrawal = Withdrawal::new(WithdrawalDraft {
            company_id: self.company_id,
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: self.producer,
            product_id: self.soybean.id,
            quantity: sacks(sacks_count),
            occurred_at: moment(occurred_at),
            harvest_id: Some(self.harvest.id),
        })
        .unwrap();
        self.store
            .seed(|state| state.withdrawals.push(withdrawal.clone()));
        withdrawal
    }
}

impl Kit {
    pub fn freight(&self, company_pays: bool) -> crate::enterprise::entities::freight::Freight {
        use crate::application::usecases::freight::freight_title;
        use crate::enterprise::entities::freight::{Freight, FreightPayment, FreightTermsDraft};
        use crate::enterprise::value_objects::freight_method::FreightMethod;
        use crate::enterprise::value_objects::freight_terms::FreightTerms;

        let payment = company_pays.then(|| {
            FreightPayment::new(FreightMethod::Fixed, 80_000, None, date("2026-04-10")).unwrap()
        });
        let freight = Freight::new(
            self.company_id,
            None,
            FreightTermsDraft {
                carrier_id: self.carrier,
                terms: FreightTerms::Cif,
                company_pays,
                payment,
                informed_value: None,
            },
        )
        .unwrap();
        let title = freight_title(&freight, self.category("Frete").id()).unwrap();
        self.store.seed(|state| {
            state.freights.push(freight.clone());
            state.titles.extend(title);
        });
        freight
    }
}

impl Kit {
    pub fn brokerage(
        &self,
        contract: &Contract,
        rate: crate::enterprise::value_objects::commission_rate::CommissionRate,
        due_on: Option<&str>,
    ) -> crate::enterprise::entities::brokerage::Brokerage {
        use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
        use crate::enterprise::entities::commission::Commission;

        let brokerage = Brokerage::new(
            self.company_id,
            contract.id(),
            BrokerageTerms {
                broker_id: self.broker,
                rate,
                due_on: due_on.map(date),
                on_net: false,
            },
        );
        let fixed = Commission::fixed(&brokerage);
        self.store.seed(|state| {
            state.brokerages.push(brokerage.clone());
            state.commissions.extend(fixed);
        });
        brokerage
    }

    /// As if the broker had left at that moment, so a load may be dated before or after it.
    pub fn end_brokerage(&self, id: Uuid, ended_at: &str) {
        use crate::enterprise::entities::brokerage::{Brokerage, BrokerageRecord};

        self.store.seed(|state| {
            let old = state
                .brokerages
                .iter_mut()
                .find(|brokerage| brokerage.id() == id)
                .unwrap();
            *old = Brokerage::restore(BrokerageRecord {
                id,
                company_id: old.company_id(),
                contract_id: old.contract_id(),
                broker_id: old.broker_id(),
                rate: old.rate(),
                due_on: old.due_on(),
                ended_at: Some(moment(ended_at)),
                created_at: old.created_at(),
                on_net: old.on_net(),
                leftover: old.leftover(),
            });
        });
    }

    pub fn brokerages(&self) -> Vec<crate::enterprise::entities::brokerage::Brokerage> {
        self.store.state().brokerages.clone()
    }

    pub fn commissions(&self) -> Vec<crate::enterprise::entities::commission::Commission> {
        let mut commissions = self.store.state().commissions.clone();
        commissions.sort_by_key(|commission| (commission.created_at(), commission.id()));
        commissions
    }

    pub fn broker_payable(
        &self,
        brokerage_id: Uuid,
    ) -> Option<crate::enterprise::entities::title::Title> {
        use crate::enterprise::value_objects::title_origin::TitleOrigin;

        self.store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Brokerage(brokerage_id))
    }

    pub fn pay(
        &self,
        title: &crate::enterprise::entities::title::Title,
        amount: i64,
    ) -> crate::enterprise::entities::title::Title {
        let mut paid = title.clone();
        paid.settle(1, amount).unwrap();
        self.store_title(&paid);
        paid
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn record(before: Option<Value>, after: Option<Value>, fields: &[&str]) -> ActionPerformed {
        let mut action = ActionPerformed::new(
            &owner(Uuid::now_v7()),
            "finance.test.change",
            "test",
            Uuid::now_v7(),
        )
        .personal_fields(fields.iter().copied());
        action.before = before;
        action.after = after;
        action
    }

    #[test]
    fn accepts_typed_text_only_at_marked_paths_that_resolve() {
        let action = record(
            Some(json!({ "name": "Caixa", "bank": null })),
            Some(json!({ "name": "Sicredi", "bank": { "number": "12345-6" } })),
            &["/name", "/bank/number"],
        );

        assert_typed_text_is_personal(&action, &["Caixa", "Sicredi", "12345-6"]);
    }

    #[test]
    #[should_panic(expected = "does not mark as personal")]
    fn refuses_typed_text_at_a_path_that_is_not_marked() {
        let action = record(
            None,
            Some(json!({ "name": "Caixa", "label": "Caixa" })),
            &["/name"],
        );

        assert_typed_text_is_personal(&action, &["Caixa"]);
    }

    #[test]
    #[should_panic(expected = "holds no text")]
    fn refuses_a_marked_path_that_holds_no_text() {
        let action = record(
            None,
            Some(json!({ "name": "Caixa", "notes": null })),
            &["/name", "/notes"],
        );

        assert_typed_text_is_personal(&action, &["Caixa"]);
    }

    #[test]
    #[should_panic(expected = "holds no text")]
    fn refuses_a_marked_path_that_does_not_exist() {
        let action = record(None, Some(json!({ "name": "Caixa" })), &["/name", "/nme"]);

        assert_typed_text_is_personal(&action, &["Caixa"]);
    }

    #[test]
    #[should_panic(expected = "is not in the record")]
    fn refuses_typed_text_the_record_never_carries() {
        let action = record(None, Some(json!({ "name": "Caixa" })), &["/name"]);

        assert_typed_text_is_personal(&action, &["Caixa", "Sicredi"]);
    }

    #[test]
    #[should_panic(expected = "copies the partner name")]
    fn refuses_a_partner_name_anywhere_in_the_record() {
        let action = record(
            None,
            Some(json!({ "name": "Caixa", "partner": { "name": "Posto Estrada" } })),
            &["/name"],
        );

        assert_typed_text_is_personal(&action, &["Caixa"]);
    }

    #[test]
    fn finds_nothing_when_the_text_is_absent() {
        let action = record(None, Some(json!({ "items": [{ "code": "a" }] })), &[]);

        assert_text_is_absent(&action, &["Conta manual"]);
    }

    #[test]
    #[should_panic(expected = "copies")]
    fn refuses_the_text_when_a_nested_list_item_carries_it() {
        let action = record(
            None,
            Some(json!({ "items": [{ "code": "Conta manual de março" }] })),
            &[],
        );

        assert_text_is_absent(&action, &["Conta manual"]);
    }

    #[test]
    fn lists_what_each_marked_path_holds_in_before_and_after() {
        let action = record(
            Some(json!({ "notes": "a" })),
            Some(json!({ "contract": { "notes": "b" } })),
            &["/notes", "/contract/notes"],
        );

        assert_eq!(personal_values(&action), [json!("a"), json!("b")]);
    }
}
