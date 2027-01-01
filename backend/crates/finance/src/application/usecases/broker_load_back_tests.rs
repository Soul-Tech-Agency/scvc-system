//! A paid broker left with a choice about what he still had to receive (user, 2026-12-30). A load of
//! his launched again stays as the choice left it, and one entered late pays the new broker by the
//! old rate: the contract never owes more than it did.
use chrono::Utc;
use shared_kernel::events::{ActionPerformed, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::Repositories;
use super::broker_debit::confirm::{ConfirmBrokerDebitRequest, ConfirmBrokerDebitUseCase};
use super::brokerage::{
    BrokerageInput, BrokeragePatch, Leftover, RateInput, RateValueInput, purchase_delivery,
};
use super::contract::update::{UpdateContractRequest, UpdateContractUseCase};
use super::fixation::register::{RegisterFixationRequest, RegisterFixationUseCase};
use super::fixation::remove::{RemoveFixationRequest, RemoveFixationUseCase};
use super::fixtures::{Kit, date, inbox, moment, sacks};
use super::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase, MovementOutcome};
use super::not_charged::NotChargedInput;
use super::not_charged::origin_guard::testing::not_charge;
use super::not_charged::preview::PreviewNotChargedUseCase;
use super::not_charged::register::{RegisterNotChargedRequest, RegisterNotChargedUseCase};
use super::not_charged::token::PreviewKey;
use super::purchase::ContractInput;
use super::purchase::update::{UpdatePurchaseRequest, UpdatePurchaseUseCase};
use super::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use super::settlement::register::{RegisterSettlementRequest, RegisterSettlementUseCase};
use super::settlement::remove::{RemoveSettlementRequest, RemoveSettlementUseCase};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::broker_debit::{BrokerDebitCause, BrokerDebitEventKind};
use crate::enterprise::value_objects::calendar::{date_of, today};
use crate::enterprise::value_objects::commission_rate::CommissionRate::{
    self, Fixed, PerSack, Percentage,
};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// A sack of R$ 100,00: 500 of them earn R$ 50,00 at R$ 0,10 a sack or at 0,10%.
const PRICE: i64 = 10_000;
/// The days of the two loads, both of who leaves.
pub const DAYS: [&str; 2] = ["2026-03-07T15:00:00Z", "2026-03-08T15:00:00Z"];

/// Both contracts, by the sack and by the value, with the rate of who leaves and the higher one of
/// who takes his place.
pub fn cases() -> Vec<(ContractKind, CommissionRate, CommissionRate)> {
    [ContractKind::Sale, ContractKind::Purchase]
        .into_iter()
        .flat_map(|kind| {
            [
                (kind, PerSack(10), PerSack(15)),
                (kind, Percentage(10), Percentage(15)),
            ]
        })
        .collect()
}

#[derive(Clone, Copy)]
pub struct Load {
    /// The sale's movement, or the purchase.
    id: Uuid,
    pub ticket: Uuid,
}

pub struct Scene {
    kit: Kit,
    repositories: Repositories,
    contract: Contract,
    old: Brokerage,
    pub loads: Vec<Load>,
}

impl Scene {
    pub async fn empty(
        repositories: Option<Repositories>,
        kind: ContractKind,
        pricing: Pricing,
        rate: CommissionRate,
    ) -> Self {
        let mut kit = Kit::new();
        if let Some(repositories) = repositories {
            kit.repositories = repositories;
        }
        let contract = Contract::new(
            kit.company_id,
            ContractTerms {
                kind,
                partner_id: match kind {
                    ContractKind::Purchase => kit.producer,
                    ContractKind::Sale => kit.buyer,
                },
                product_id: kit.soybean.id,
                harvest_id: kit.harvest.id,
                quantity: Some(sacks(10_000)),
                agreed_value: None,
                pricing,
                premium: None,
                payment_modality: if pricing.is_to_be_fixed() {
                    PaymentModality::OnFixation
                } else {
                    PaymentModality::OnDelivery
                },
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        let old = Brokerage::new(
            kit.company_id,
            contract.id(),
            BrokerageTerms {
                broker_id: kit.broker,
                rate,
                due_on: Some(date("2026-06-30")),
                on_net: false,
            },
        );
        let scene = Self {
            repositories: kit.repositories.clone(),
            kit,
            contract,
            old,
            loads: Vec::new(),
        };
        let contract = scene.contract.clone();
        scene
            .store(|changes| changes.contracts.push(Stored::New(contract)))
            .await;
        let old = scene.old.clone();
        scene
            .store(|changes| changes.brokerages.push(Stored::New(old)))
            .await;
        scene
    }

    /// Two loads of 500 sacks, R$ 50,00 each to the broker, with `paid` of it already paid. In the
    /// fakes, or in the repositories given.
    pub async fn new(
        repositories: Option<Repositories>,
        kind: ContractKind,
        rate: CommissionRate,
        paid: i64,
    ) -> Self {
        let mut scene = Self::empty(repositories, kind, Pricing::Fixed(PRICE), rate).await;
        for day in DAYS {
            let load = scene.launch(Uuid::now_v7(), day, 500).await;
            scene.loads.push(load);
        }
        assert_eq!(scene.owed().await, (10_000, 0));
        scene.pay(paid).await;
        scene
    }

    /// Two loads of R$ 50,00 to a broker who left. He got R$ 40,00 of the first one and forgave
    /// its other R$ 10,00 and R$ 40,00 of the second; the last R$ 10,00 were passed on.
    pub async fn forgiven(repositories: Option<Repositories>) -> Self {
        let scene = Self::new(repositories, ContractKind::Sale, PerSack(10), 4_000).await;
        let bill = scene.bill(scene.old.id()).await.unwrap();
        not_charge(&scene.kit, &bill, 5_000).await;
        scene.replace(PerSack(15), 9_000, Some(1_000)).await;
        scene
    }

    /// What each debit proposed to who left is worth, the oldest first.
    pub async fn debits(&self) -> Vec<i64> {
        self.repositories
            .commissions
            .broker_debits(self.kit.company_id, self.old.id())
            .await
            .unwrap()
            .iter()
            .map(|debit| debit.amount)
            .collect()
    }

    /// The owner confirms the debit at `index`, seen at its first version, due today.
    pub async fn confirm(&self, index: usize) -> Result<(), UseCaseError> {
        let commissions = &self.repositories.commissions;
        let debits = commissions.broker_debits(self.kit.company_id, self.old.id());
        let id = debits.await.unwrap()[index].proposal_id;
        ConfirmBrokerDebitUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .deciding_debits()
            .handle(
                &self.kit.owner(),
                ConfirmBrokerDebitRequest {
                    id,
                    version: 1,
                    due_on: Some(today()),
                },
            )
            .await
            .map(|_| ())
    }

    /// "Não cobrar" of the whole bill of a load with its commission, the debits on.
    pub async fn waive(&self, load: Load) -> Result<(), UseCaseError> {
        let company_id = self.kit.company_id;
        let sales = &self.repositories.sales;
        let sale = sales.by_movement(company_id, load.id).await.unwrap();
        let mut origins = vec![TitleOrigin::Sale(sale.as_ref().unwrap().id())];
        let parts = sale.as_ref().unwrap().allocations().active();
        origins.extend(
            parts
                .iter()
                .map(|part| TitleOrigin::SaleAllocation(part.id())),
        );
        let titles = &self.repositories.titles;
        let bill = titles.by_origins(company_id, &origins).await.unwrap()[0].clone();
        let input = || NotChargedInput {
            title_id: bill.id(),
            amount: bill.amount(),
            settled_on: today(),
            reason: "Combinado com o dono: não será cobrado.".to_string(),
            version: bill.version(),
            reverse_commission: true,
        };
        let key = || PreviewKey::new(&[7u8; 32]).unwrap();
        let (repositories, ports) = (&self.repositories, &self.kit.ports);
        let owner = self.kit.owner();
        let previewed = PreviewNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
            .confirming_debits()
            .handle(&owner, input())
            .await?;
        RegisterNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
            .confirming_debits()
            .handle(
                &owner,
                RegisterNotChargedRequest {
                    input: input(),
                    preview_token: previewed.data.preview_token.unwrap(),
                    retry: None,
                },
            )
            .await
            .map(|_| ())
    }

    /// The broker receives `amount` from an account, and answers the payment.
    pub async fn pay_from_account(&self, amount: i64) -> Uuid {
        let account = self.kit.account("Caixa", 0);
        let account_id = account.id();
        self.store(|changes| changes.accounts.push(Stored::New(account)))
            .await;
        let title_id = self.bill(self.old.id()).await.unwrap().id();
        RegisterSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version: None,
                    installment_number: 1,
                    account_id,
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: today(),
                },
            )
            .await
            .unwrap()
            .data
            .id()
    }

    pub async fn reverse_payment(&self, id: Uuid) -> Result<(), UseCaseError> {
        let reason = "Paguei a pessoa errada.".to_string();
        RemoveSettlementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(&self.kit.owner(), RemoveSettlementRequest { id, reason })
            .await
            .map(|_| ())
    }

    async fn store(&self, fill: impl FnOnce(&mut Changes)) {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            Uuid::now_v7(),
        ));
        fill(&mut changes);
        let stored = self.repositories.unit_of_work.commit(changes).await;
        assert!(stored.unwrap());
    }

    pub async fn pay(&self, amount: i64) {
        let mut bill = self.bill(self.old.id()).await.unwrap();
        bill.settle(1, amount).unwrap();
        self.store(|changes| changes.titles.push(Stored::Changed(bill)))
            .await;
    }

    async fn bill(&self, brokerage_id: Uuid) -> Option<Title> {
        self.repositories
            .titles
            .by_origins(self.kit.company_id, &[TitleOrigin::Brokerage(brokerage_id)])
            .await
            .unwrap()
            .pop()
    }

    /// What who left and who took his place are owed: the same by their bills and by their
    /// commissions.
    pub async fn owed(&self) -> (i64, i64) {
        let company_id = self.kit.company_id;
        let brokerages = self
            .repositories
            .brokerages
            .of_contract(company_id, self.contract.id())
            .await
            .unwrap();
        let mut owed = [0_i64; 2];
        for (index, brokerage) in brokerages.iter().enumerate() {
            let bill = self.bill(brokerage.id()).await;
            let commissions = self
                .repositories
                .commissions
                .of_brokerages(company_id, &[brokerage.id()])
                .await
                .unwrap();
            owed[index] = commissions.iter().map(Commission::counted).sum();
            assert_eq!(bill.map_or(0, |bill| bill.amount()), owed[index]);
        }
        (owed[0], owed[1])
    }

    fn purchase(&self, at: &str, sacks_count: i64) -> Purchase {
        Purchase::new(PurchaseDraft {
            company_id: self.kit.company_id,
            producer_id: self.kit.producer,
            product_id: self.kit.soybean.id,
            quantity: sacks(sacks_count),
            purchased_on: date_of(moment(at)),
            purchased_at: None,
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap()
    }

    /// A purchase of 500 sacks undone by a version that removed its bill, so nothing says when.
    pub async fn undone_by_an_old_version(&self) {
        let mut purchase = self.purchase(DAYS[1], 500);
        purchase
            .price_by_contract(self.contract.id(), PRICE, None)
            .unwrap();
        purchase.undo(false, None);
        let mut commission = Commission::on_delivery(&self.old, &purchase_delivery(&purchase))
            .unwrap()
            .unwrap();
        commission.cancel();
        self.store(|changes| {
            changes.purchases.push(Stored::New(purchase));
            changes.commissions.push(Stored::New(commission));
        })
        .await;
    }

    pub async fn launch(&self, ticket: Uuid, at: &str, sacks_count: i64) -> Load {
        let kit = &self.kit;
        if self.contract.kind() == ContractKind::Purchase {
            let purchase = self.purchase(at, sacks_count);
            let id = purchase.id();
            self.store(|changes| changes.purchases.push(Stored::New(purchase)))
                .await;
            UpdatePurchaseUseCase::new(self.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdatePurchaseRequest {
                        id,
                        contract: Some(ContractInput {
                            contract_id: self.contract.id(),
                            board_price_id: None,
                        }),
                        ..UpdatePurchaseRequest::default()
                    },
                )
                .await
                .unwrap();
            return Load { id, ticket };
        }
        let sale = Sale::new(SaleDraft {
            company_id: kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: Some(ticket),
            buyer_id: Some(kit.buyer),
            product_id: kit.soybean.id,
            quantity: sacks(sacks_count),
            occurred_at: moment(at),
            harvest_id: Some(kit.harvest.id),
        })
        .unwrap();
        let (id, movement_id) = (sale.id(), sale.movement_id());
        self.store(|changes| changes.sales.push(Stored::New(sale)))
            .await;
        UpdateSaleUseCase::new(self.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateSaleRequest {
                    id,
                    buyer_id: None,
                    price_per_sack: None,
                    contract_id: Some(self.contract.id()),
                    due_on: None,
                    version: None,
                    confirm_end_allocations: None,
                    confirm_over_contract: None,
                },
            )
            .await
            .unwrap();
        Load {
            id: movement_id,
            ticket,
        }
    }

    /// The stock undoes the load, as when its ticket or its purchase is reversed.
    pub async fn undo(&self, load: Load) {
        let purchase = self.contract.kind() == ContractKind::Purchase;
        let outcome = ApplyMovementUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.system(),
                ApplyMovementRequest {
                    movement: MovementRegistered {
                        movement_id: Uuid::now_v7(),
                        company_id: self.kit.company_id,
                        product_id: self.kit.soybean.id,
                        category: "grain".to_string(),
                        kind: MovementKind::Reversal,
                        transfer_purpose: None,
                        counterparty_id: None,
                        source_ticket_id: None,
                        input_purchase_id: None,
                        purchase_id: purchase.then_some(load.id),
                        reverses_id: Some(load.id),
                        occurred_at: Utc::now(),
                        changes: Vec::new(),
                        origin: None,
                        grain_debt_action_id: None,
                        price_per_sack: None,
                        due_on: None,
                        residue_of_ticket_id: None,
                        reverses_transfer_purpose: None,
                        actor_user_id: None,
                        covered_quantity: None,
                    },
                    inbox: inbox("finance.MovementRegistered"),
                },
            )
            .await
            .unwrap()
            .data;
        assert!(matches!(
            outcome,
            MovementOutcome::PurchaseUndone(_) | MovementOutcome::SaleUndone(_)
        ));
    }

    /// The broker leaves keeping `keeps`; João takes his place at `rate` and receives `passes`.
    pub async fn replace(&self, rate: CommissionRate, keeps: i64, passes: Option<i64>) {
        let next = Uuid::now_v7();
        self.kit
            .partners
            .set(self.kit.company_id, next, "João da Silva");
        self.change(
            BrokerageInput {
                broker_id: Some(next),
                rate: Some(input_of(rate)),
                ..BrokerageInput::default()
            },
            Some((Leftover { keeps, passes }, "Saiu da região.".to_string())),
        )
        .await;
    }

    async fn change(&self, input: BrokerageInput, leftover: Option<(Leftover, String)>) {
        UpdateContractUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .with_broker_leftover(leftover)
            .handle(
                &self.kit.owner(),
                UpdateContractRequest {
                    id: self.contract.id(),
                    number: None,
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    quality_items: None,
                    brokerage: Some(BrokeragePatch::Set(input)),
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await
            .unwrap();
    }

    /// Fixes the price of 500 sacks, and answers the fixation.
    pub async fn fix(&self) -> Uuid {
        RegisterFixationUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterFixationRequest {
                    contract_id: self.contract.id(),
                    quantity: sacks(500),
                    price_per_sack: PRICE,
                    fixed_on: date("2026-03-12"),
                    retry: None,
                },
            )
            .await
            .unwrap()
            .data
            .fixation
            .id()
    }

    pub async fn unfix(&self, fixation: Uuid) {
        RemoveFixationUseCase::new(
            self.repositories.clone(),
            self.kit.ports.clone(),
            self.kit.fiscal_notes.clone(),
        )
        .handle(
            &self.kit.owner(),
            RemoveFixationRequest {
                id: fixation,
                reason: None,
            },
        )
        .await
        .unwrap();
    }
}

fn input_of(rate: CommissionRate) -> RateInput {
    RateInput {
        kind: rate.kind().as_str().to_string(),
        value: Some(match rate.as_decimal() {
            Some(percentage) => RateValueInput::Text(percentage),
            None => RateValueInput::Cents(rate.stored_value()),
        }),
    }
}

/// R$ 100,00 earned, R$ 60,00 paid and kept, and R$ 40,00 passed on or given up.
#[tokio::test]
async fn a_load_launched_again_after_the_choice_costs_what_it_did() {
    for (kind, rate, next_rate) in cases() {
        for passes in [Some(4_000), None] {
            for redone in [0, 1] {
                let scene = Scene::new(None, kind, rate, 6_000).await;
                scene.replace(next_rate, 6_000, passes).await;
                let wanted = (6_000, passes.unwrap_or(0));
                assert_eq!(scene.owed().await, wanted);
                let load = scene.loads[redone];

                scene.undo(load).await;
                scene.launch(load.ticket, DAYS[redone], 500).await;

                assert_eq!(scene.owed().await, wanted, "{kind:?} {rate:?} {redone}");
            }
        }
    }
}

#[tokio::test]
async fn it_comes_back_the_same_whatever_was_corrected_and_however_many_times() {
    for (kind, rate, next_rate) in cases() {
        for (same_ticket, day, sacks_count) in [
            (true, DAYS[1], 400),
            (false, DAYS[1], 500),
            (false, "2026-03-20T15:00:00Z", 650),
        ] {
            let scene = Scene::new(None, kind, rate, 6_000).await;
            scene.replace(next_rate, 6_000, Some(4_000)).await;
            let mut load = scene.loads[1];

            for _ in 0..2 {
                scene.undo(load).await;
                let ticket = if same_ticket {
                    load.ticket
                } else {
                    Uuid::now_v7()
                };
                load = scene.launch(ticket, day, sacks_count).await;

                assert_eq!(
                    scene.owed().await,
                    (6_000, 4_000),
                    "{kind:?} {rate:?} {day}"
                );
            }
        }
    }
}

/// What he was paid for the load pays it again: nobody asks it back any more.
#[tokio::test]
async fn the_debit_of_a_load_leaves_when_it_is_launched_again() {
    let scene = Scene::new(None, ContractKind::Sale, PerSack(10), 6_000).await;
    scene.replace(PerSack(15), 6_000, Some(4_000)).await;
    let load = scene.loads[0];
    scene.undo(load).await;
    let proposed: Vec<i64> = scene
        .kit
        .store
        .state()
        .broker_debit_proposals
        .iter()
        .map(|proposal| proposal.amount())
        .collect();
    assert_eq!(proposed, [5_000]);

    scene.launch(load.ticket, DAYS[0], 500).await;

    let changes: Vec<_> = scene
        .kit
        .store
        .state()
        .broker_debit_events
        .iter()
        .map(|event| (event.kind, event.cause, event.amount))
        .collect();
    assert_eq!(
        changes,
        [(
            BrokerDebitEventKind::Canceled,
            Some(BrokerDebitCause::LoadBack),
            0
        )]
    );
}

/// R$ 100,00 earned and paid, and the first load of R$ 50,00 undone.
async fn asked_back() -> Scene {
    let scene = Scene::new(None, ContractKind::Sale, PerSack(10), 10_000).await;
    scene
        .kit
        .store
        .seed(|state| state.pays_loads_with_debits = true);
    scene.undo(scene.loads[0]).await;
    assert_eq!(scene.debits().await, [5_000]);
    scene
}

impl Scene {
    async fn billed(&self) -> i64 {
        self.bill(self.old.id()).await.unwrap().amount()
    }

    fn debit_changes(&self) -> Vec<(BrokerDebitEventKind, Option<BrokerDebitCause>, i64)> {
        let state = self.kit.store.state();
        let events = state.broker_debit_events.iter();
        events
            .map(|event| (event.kind, event.cause, event.amount))
            .collect()
    }

    /// The debit confirmed, with its bill due in April and `received` of it.
    fn confirm_debit(&self, received: i64) {
        let proposal = self.kit.store.state().broker_debit_proposals[0].clone();
        let mut bill = Title::new(TitleDraft {
            company_id: self.kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(self.kit.broker),
            description: "Devolução de comissão",
            category_id: self.kit.income().id(),
            origin: TitleOrigin::BrokerDebit(proposal.id()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: proposal.amount(),
            }],
        })
        .unwrap();
        if received > 0 {
            bill.settle(1, received).unwrap();
        }
        self.kit.store_title(&bill);
        self.answer_debit(BrokerDebitEventKind::Confirmed);
    }

    fn answer_debit(&self, kind: BrokerDebitEventKind) {
        self.kit.store.seed(|state| {
            let proposal = &state.broker_debit_proposals[0];
            let answer = BrokerDebitEvent {
                id: Uuid::now_v7(),
                company_id: proposal.company_id(),
                proposal_id: proposal.id(),
                seq: 1,
                kind,
                cause: None,
                amount: proposal.amount(),
                title_id: None,
                reason: None,
                created_by: Some(Uuid::now_v7()),
                created_at: Utc::now(),
            };
            state.broker_debit_events.push(answer);
        });
    }

    /// The bill of the debit, while it stands.
    async fn debit_bill(&self) -> Option<Title> {
        let proposal_id = self.kit.store.state().broker_debit_proposals[0].id();
        let origin = TitleOrigin::BrokerDebit(proposal_id);
        let titles = &self.repositories.titles;
        let found = titles.by_origins(self.kit.company_id, &[origin]).await;
        found.unwrap().pop()
    }
}

/// R$ 50,00 to give back, and the load comes back worth each value.
#[tokio::test]
async fn a_load_back_is_paid_first_with_what_the_broker_still_holds_of_it() {
    for (sacks_count, debit, billed) in [(500, 0, 10_000), (300, 2_000, 10_000), (700, 0, 12_000)] {
        let scene = asked_back().await;

        scene
            .launch(scene.loads[0].ticket, DAYS[0], sacks_count)
            .await;

        assert_eq!(scene.debits().await, [debit], "{sacks_count}");
        assert_eq!(scene.billed().await, billed, "{sacks_count}");
        let kind = match debit {
            0 => BrokerDebitEventKind::Canceled,
            _ => BrokerDebitEventKind::Reduced,
        };
        let change = (kind, Some(BrokerDebitCause::LoadBack), debit);
        assert_eq!(scene.debit_changes(), [change]);
    }
}

#[tokio::test]
async fn another_ticket_a_refused_debit_and_a_release_with_it_off_owe_the_load_whole() {
    for case in ["another ticket", "refused", "off"] {
        let scene = asked_back().await;
        let mut ticket = scene.loads[0].ticket;
        match case {
            "another ticket" => ticket = Uuid::now_v7(),
            "refused" => scene.answer_debit(BrokerDebitEventKind::Declined),
            _ => scene
                .kit
                .store
                .seed(|state| state.pays_loads_with_debits = false),
        }

        scene.launch(ticket, DAYS[0], 500).await;

        assert_eq!(scene.debits().await, [5_000], "{case}");
        assert_eq!(scene.billed().await, 15_000, "{case}");
    }
}

#[tokio::test]
async fn a_percentage_waits_for_the_price_to_take_its_debit() {
    let (kind, rate) = (ContractKind::Sale, Percentage(10));
    let scene = Scene::empty(None, kind, Pricing::ToBeFixed, rate).await;
    scene
        .kit
        .store
        .seed(|state| state.pays_loads_with_debits = true);
    scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
    let fixation = scene.fix().await;
    scene.pay(5_000).await;
    scene.unfix(fixation).await;
    assert_eq!(scene.debits().await, [5_000]);

    scene.fix().await;

    assert_eq!(scene.debits().await, [0]);
    assert_eq!(scene.billed().await, 5_000);
}

#[tokio::test]
async fn a_confirmed_debit_not_received_leaves_with_its_bill() {
    let scene = asked_back().await;
    scene.confirm_debit(0);

    scene.launch(scene.loads[0].ticket, DAYS[0], 500).await;

    assert_eq!(scene.debits().await, [0]);
    assert_eq!(scene.billed().await, 10_000);
    assert_eq!(scene.debit_bill().await, None);
}

/// He gave R$ 10,00 back, or the bill is of a closed month: he is owed the load whole, and the debit
/// stays for a person to check.
#[tokio::test]
async fn a_debit_received_or_of_a_closed_month_stays_whole_to_be_checked() {
    for received in [1_000, 0] {
        let scene = asked_back().await;
        scene.confirm_debit(received);
        if received == 0 {
            let company_id = scene.kit.company_id;
            scene.kit.store.close_month(company_id, date("2026-04-01"));
        }

        scene.launch(scene.loads[0].ticket, DAYS[0], 500).await;

        assert_eq!(scene.billed().await, 15_000, "{received}");
        assert_eq!(scene.debit_bill().await.unwrap().amount(), 5_000);
        let checked = scene.debit_changes()[1];
        let cause = Some(BrokerDebitCause::LoadBack);
        assert_eq!(checked, (BrokerDebitEventKind::ToCheck, cause, 5_000));
    }
}

/// The first load back pays itself with the R$ 40,00 he got for it. The second one, which he forgave,
/// leaves them to be given back.
#[tokio::test]
async fn a_load_that_comes_back_takes_off_the_debit_the_money_it_had() {
    for (back, left) in [(0, 0), (1, 4_000)] {
        let scene = Scene::forgiven(None).await;
        for load in &scene.loads {
            scene.undo(*load).await;
        }
        assert_eq!(scene.debits().await, [4_000]);

        scene
            .launch(scene.loads[back].ticket, DAYS[back], 500)
            .await;

        assert_eq!(scene.debits().await, [left]);
    }
}

#[tokio::test]
async fn both_loads_come_back_in_any_order() {
    for (kind, rate, next_rate) in cases() {
        let scene = Scene::new(None, kind, rate, 6_000).await;
        scene.replace(next_rate, 6_000, Some(4_000)).await;
        for load in &scene.loads {
            scene.undo(*load).await;
        }

        for day in [DAYS[1], DAYS[0]] {
            scene.launch(Uuid::now_v7(), day, 500).await;
        }

        assert_eq!(scene.owed().await, (6_000, 4_000), "{kind:?} {rate:?}");
    }
}

#[tokio::test]
async fn what_he_was_still_to_receive_for_a_load_comes_back_with_it() {
    for (kind, rate, next_rate) in cases() {
        for (paid, keeps) in [(6_000, 8_000), (2_000, 6_000)] {
            let scene = Scene::new(None, kind, rate, paid).await;
            scene.replace(next_rate, keeps, Some(10_000 - keeps)).await;

            scene.undo(scene.loads[1]).await;
            scene.launch(scene.loads[1].ticket, DAYS[1], 500).await;

            assert_eq!(scene.owed().await, (keeps, 10_000 - keeps));
            let bill = scene.bill(scene.old.id()).await.unwrap();
            assert_eq!(bill.settled(), paid);
        }
    }
}

#[tokio::test]
async fn a_load_whose_whole_commission_left_him_earns_nobody_when_it_comes_back() {
    for (kind, rate, next_rate) in cases() {
        for passes in [Some(5_000), None] {
            let scene = Scene::new(None, kind, rate, 5_000).await;
            scene.replace(next_rate, 5_000, passes).await;
            let mut load = scene.loads[1];

            for _ in 0..2 {
                scene.undo(load).await;
                load = scene.launch(load.ticket, DAYS[1], 500).await;

                assert_eq!(scene.owed().await, (5_000, passes.unwrap_or(0)));
            }
        }
    }
}

#[tokio::test]
async fn a_ticket_corrected_to_a_day_of_the_new_broker_stays_with_who_left() {
    let scene = Scene::new(None, ContractKind::Sale, PerSack(10), 6_000).await;
    scene.replace(PerSack(15), 6_000, Some(4_000)).await;
    let (ticket, today) = (scene.loads[1].ticket, Utc::now().to_rfc3339());

    scene.undo(scene.loads[1]).await;
    scene.launch(ticket, &today, 500).await;
    assert_eq!(scene.owed().await, (6_000, 4_000));

    scene.launch(Uuid::now_v7(), &today, 500).await;
    assert_eq!(scene.owed().await, (6_000, 11_500));
}

/// Undone while its broker was there, a load was not in what the choice shared out: launched again
/// it is one more, by his rate.
#[tokio::test]
async fn a_load_undone_before_he_left_comes_back_as_a_late_one() {
    for (kind, rate, next_rate) in cases() {
        for (passes, wanted) in [(Some(2_000), 7_000), (None, 0)] {
            let scene = Scene::new(None, kind, rate, 3_000).await;
            scene.undo(scene.loads[1]).await;
            scene.replace(next_rate, 3_000, passes).await;
            assert_eq!(scene.owed().await, (3_000, passes.unwrap_or(0)));

            scene.launch(scene.loads[1].ticket, DAYS[1], 500).await;

            assert_eq!(scene.owed().await, (3_000, wanted), "{kind:?} {rate:?}");
        }
    }
}

#[tokio::test]
async fn a_purchase_an_old_version_undid_takes_no_late_one() {
    for (passes, wanted) in [(Some(4_000), 14_000), (None, 0)] {
        let scene = Scene::new(None, ContractKind::Purchase, PerSack(10), 6_000).await;
        scene.undone_by_an_old_version().await;
        scene.replace(PerSack(15), 6_000, passes).await;

        scene.launch(Uuid::now_v7(), DAYS[1], 1_000).await;

        assert_eq!(scene.owed().await, (6_000, wanted));
    }
}

/// It enters its contract already with a price, so it has a bill, whose reversal says when it was
/// undone.
#[tokio::test]
async fn a_purchase_of_a_contract_to_be_fixed_is_late_or_comes_back_like_any_other() {
    for (undone_before, keeps, passes, wanted) in [
        (true, 3_000, Some(2_000), (3_000, 7_000)),
        (true, 3_000, None, (3_000, 0)),
        (false, 6_000, Some(4_000), (6_000, 4_000)),
        (false, 6_000, None, (6_000, 0)),
    ] {
        let (kind, pricing) = (ContractKind::Purchase, Pricing::ToBeFixed);
        let scene = Scene::empty(None, kind, pricing, PerSack(10)).await;
        let soybean = scene.kit.soybean.id;
        scene
            .kit
            .board_price(soybean, "2026-03-01T12:00:00Z", PRICE);
        scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
        let load = scene.launch(Uuid::now_v7(), DAYS[1], 500).await;
        scene.pay(1_000).await;

        if undone_before {
            scene.undo(load).await;
        }
        scene.replace(PerSack(15), keeps, passes).await;
        if !undone_before {
            scene.undo(load).await;
            assert_eq!(scene.owed().await.0, 5_000);
        }
        scene.launch(Uuid::now_v7(), DAYS[1], 500).await;

        assert_eq!(scene.owed().await, wanted, "{undone_before} {passes:?}");
    }
}

#[tokio::test]
async fn a_load_given_up_without_a_price_earns_nobody_on_a_day_of_the_new_broker() {
    let scene = Scene::empty(None, ContractKind::Sale, Pricing::ToBeFixed, Percentage(10)).await;
    scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
    scene.fix().await;
    let unpriced = scene.launch(Uuid::now_v7(), DAYS[1], 500).await;
    scene.pay(2_000).await;
    scene.replace(PerSack(15), 2_000, None).await;

    scene.undo(unpriced).await;
    scene
        .launch(unpriced.ticket, &Utc::now().to_rfc3339(), 500)
        .await;

    assert_eq!(scene.owed().await, (2_000, 0));
}

/// The broker left on 01/04 at 22:30 in Brasília, already 02/04 in UTC: 01/04 is of the new one.
#[tokio::test]
async fn a_late_load_of_who_left_pays_the_new_broker_by_the_old_rate() {
    for (kind, rate, next_rate) in cases() {
        let scene = Scene::new(None, kind, rate, 6_000).await;
        scene.replace(next_rate, 6_000, Some(4_000)).await;
        scene
            .kit
            .end_brokerage(scene.old.id(), "2026-04-02T01:30:00Z");

        scene
            .launch(Uuid::now_v7(), "2026-04-01T02:30:00Z", 500)
            .await;
        assert_eq!(scene.owed().await, (6_000, 9_000), "{kind:?} {rate:?}");
        scene
            .launch(Uuid::now_v7(), "2026-04-01T03:30:00Z", 500)
            .await;
        assert_eq!(scene.owed().await, (6_000, 16_500), "{kind:?} {rate:?}");
    }
}

#[tokio::test]
async fn a_late_load_adds_to_a_fixed_amount_and_no_later_rate_changes_it() {
    let scene = Scene::new(None, ContractKind::Sale, PerSack(10), 6_000).await;
    scene.replace(Fixed(30_000), 6_000, Some(4_000)).await;
    scene
        .launch(Uuid::now_v7(), "2026-03-20T15:00:00Z", 500)
        .await;
    assert_eq!(scene.owed().await, (6_000, 39_000));

    for (rate, wanted) in [
        (Fixed(20_000), 29_000),
        (PerSack(15), 9_000),
        (PerSack(20), 9_000),
        (Percentage(15), 9_000),
        (Fixed(10_000), 19_000),
    ] {
        let input = BrokerageInput {
            rate: Some(input_of(rate)),
            ..BrokerageInput::default()
        };
        scene.change(input, None).await;

        assert_eq!(scene.owed().await, (6_000, wanted), "{rate:?}");
    }
}

/// As in a sale undone (CON-09; user, 2026-12-29): what was paid stays paid and is asked back, what
/// he forgave isn't, and the next price of the load is owed whole.
#[tokio::test]
async fn a_fixation_with_a_paid_commission_goes_and_its_debit_is_proposed() {
    for forgiven in [0, 2_000] {
        let scene =
            Scene::empty(None, ContractKind::Sale, Pricing::ToBeFixed, Percentage(10)).await;
        scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
        let fixation = scene.fix().await;
        scene.pay(3_000).await;
        if forgiven > 0 {
            let bill = scene.bill(scene.old.id()).await.unwrap();
            not_charge(&scene.kit, &bill, forgiven).await;
        }

        scene.unfix(fixation).await;

        let settled = 3_000 + forgiven;
        assert_eq!(scene.debits().await, [3_000]);
        let bill = scene.bill(scene.old.id()).await.unwrap();
        assert_eq!((bill.amount(), bill.open_amount()), (settled, 0));

        scene.fix().await;

        assert_eq!(scene.debits().await, [3_000]);
        let bill = scene.bill(scene.old.id()).await.unwrap();
        assert_eq!(
            (bill.amount(), bill.open_amount()),
            (settled + 5_000, 5_000)
        );
    }
}

/// What stayed with him was decided when he left: no price given or taken back later changes it.
#[tokio::test]
async fn a_removed_fixation_changes_nothing_of_who_left_with_a_choice() {
    for passes in [Some(3_000), None] {
        let scene =
            Scene::empty(None, ContractKind::Sale, Pricing::ToBeFixed, Percentage(10)).await;
        scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
        let fixation = scene.fix().await;
        scene.pay(2_000).await;
        scene.replace(PerSack(15), 2_000, passes).await;
        let decided = (2_000, passes.unwrap_or(0));

        scene.unfix(fixation).await;

        assert_eq!(scene.owed().await, decided);
        assert!(scene.debits().await.is_empty());
        scene.fix().await;
        assert_eq!(scene.owed().await, decided);
    }
}

#[tokio::test]
async fn a_load_still_without_a_price_follows_the_choice_by_the_old_percentage() {
    for (passes, priced) in [(Some(3_000), 8_000), (None, 0)] {
        let scene =
            Scene::empty(None, ContractKind::Sale, Pricing::ToBeFixed, Percentage(10)).await;
        scene.launch(Uuid::now_v7(), DAYS[0], 500).await;
        scene.fix().await;
        scene.launch(Uuid::now_v7(), DAYS[1], 500).await;
        scene.pay(2_000).await;
        scene.replace(PerSack(15), 2_000, passes).await;
        let unpriced = (2_000, passes.unwrap_or(0));
        assert_eq!(scene.owed().await, unpriced);

        let fixation = scene.fix().await;
        assert_eq!(scene.owed().await, (2_000, priced));
        scene.unfix(fixation).await;
        assert_eq!(scene.owed().await, unpriced);
        scene.fix().await;

        assert_eq!(scene.owed().await, (2_000, priced));
    }
}
