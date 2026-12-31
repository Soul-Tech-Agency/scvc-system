use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::broker_debits::Debits;
use super::commercial::{GeneratedTitle, generated, title_of};
use super::contract_advance::has_live_advance;
use super::period_lock::{closed_months, due_months, refuse_closed};
use super::{Ports, Repositories, invalid, product_name, require_partner, rule, system_category};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::enterprise::entities::broker_debit::BrokerDebit;
use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms, describe, earner, heirs};
use crate::enterprise::entities::commission::{
    Commission, CommissionLoad, CommissionMark, Delivery, carried, paid_shares,
};
use crate::enterprise::entities::commission_reversal::{BrokerDebitProposal, CommissionReversal};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::sale::{Sale, SaleAllocation};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{
    Installment, InstallmentDraft, Title, title_has_reimbursement, title_has_settlements,
};
use crate::enterprise::value_objects::broker_debit::BrokerDebitCause;
use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;
use crate::enterprise::value_objects::calendar::{add_months, first_of_month, today};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::{CommissionRate, RateValue, missing_rate};
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const COMMISSION_BELOW_PAID: &str =
    "O valor da comissão não pode ficar abaixo do que já foi pago ao corretor.";
const COMMISSION_LINK_KEY: &str = "sale_allocation_legacy_links_commission_fkey";
const BROKER_BILL_PAID: &str = "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato.";
const COMMISSION_LINKED: &str = "Este contrato tem comissão de uma venda antiga, que fica no histórico. Por enquanto não dá para tirar o corretor, trocar entre valor fixo e comissão por entrega, nem excluir o contrato. Você pode trocar por outro corretor, corrigir o valor da comissão sem mudar o tipo ou encerrar o contrato.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RateValueInput {
    Cents(i64),
    Text(String),
}

pub const BROKER_CHOICE_REQUIRED: &str = "Diga se é uma troca de corretor (as cargas já feitas ficam com o anterior) ou uma correção do cadastro.";
pub const RATE_CHOICE_REQUIRED: &str =
    "Diga se a nova comissão vale só para as cargas novas ou também para as antigas não pagas.";
pub const PREVIOUS_DUE_ON_REQUIRED: &str = "O corretor atual ainda não tem data de pagamento. Informe quando ele recebe as comissões que já são dele.";
pub const ONLY_NEW_LOADS: &str =
    "Já há pagamento ao corretor: a mudança vale só para as cargas novas.";
pub const NO_LEFTOVER: &str = "Só há sobra quando um corretor já pago sai ou é trocado.";
pub const LEFTOVER_REQUIRED: &str = "O corretor atual já recebeu parte. Escolha o que fazer com o que falta. Se a pergunta não apareceu, atualize a página.";
pub const LEFTOVER_NEEDS_BILLS: &str = "O corretor atual já recebeu parte. Quem tem acesso às contas e às comissões precisa decidir o que fazer com o que falta.";
pub const LEFTOVER_ON_SCREEN: &str = "O corretor atual já recebeu parte. Essa decisão é feita na tela: abra o contrato e troque o corretor por lá.";
const KEEPS_OUT_OF_RANGE: &str =
    "O corretor fica com no mínimo o que já recebeu e no máximo o valor combinado.";
const PASSES_OUT_OF_RANGE: &str =
    "Só dá para passar ao novo corretor o que o atual deixa de receber.";

/// What a paid broker who leaves keeps, in cents, and how much of the rest the new one receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leftover {
    pub keeps: i64,
    pub passes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateInput {
    pub kind: String,
    pub value: Option<RateValueInput>,
}

impl RateInput {
    pub fn rate(&self) -> Result<CommissionRate, UseCaseError> {
        let value = self.value.as_ref().map(|value| match value {
            RateValueInput::Cents(cents) => RateValue::Cents(*cents),
            RateValueInput::Text(text) => RateValue::Text(text),
        });
        Ok(CommissionRate::parse(&self.kind, value)?)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrokerageInput {
    pub broker_id: Option<Uuid>,
    pub rate: Option<RateInput>,
    pub due_on: Option<Option<NaiveDate>>,
    pub on_net: Option<bool>,
    pub applies_to: Option<AppliesTo>,
    /// The payment date of the brokerage that ends, when it has none yet.
    pub previous_due_on: Option<NaiveDate>,
}

/// Which loads a new broker or rate takes: a replacement, or a correction of everything unpaid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppliesTo {
    NewLoads,
    Unpaid,
}

impl BrokerageInput {
    fn new_terms(&self) -> Result<BrokerageTerms, UseCaseError> {
        let broker_id = self
            .broker_id
            .ok_or_else(|| invalid("broker_id", "Informe o corretor."))?;
        let rate = match &self.rate {
            Some(rate) => rate.rate()?,
            None => return Err(missing_rate().into()),
        };
        Ok(BrokerageTerms {
            broker_id,
            rate,
            due_on: self.due_on.flatten(),
            on_net: on_net(rate, self.on_net.unwrap_or(false)),
        })
    }

    fn merged(&self, current: BrokerageTerms) -> Result<BrokerageTerms, UseCaseError> {
        let rate = match &self.rate {
            Some(rate) => rate.rate()?,
            None => current.rate,
        };
        Ok(BrokerageTerms {
            broker_id: self.broker_id.unwrap_or(current.broker_id),
            rate,
            due_on: self.due_on.unwrap_or(current.due_on),
            on_net: on_net(rate, self.on_net.unwrap_or(current.on_net)),
        })
    }
}

/// Only a percentage has a basis.
fn on_net(rate: CommissionRate, asked: bool) -> bool {
    asked && matches!(rate, CommissionRate::Percentage(_))
}

/// Only a purchase withholds taxes, so only its contract may choose the net.
fn check_basis(contract: &Contract, terms: BrokerageTerms) -> Result<(), UseCaseError> {
    if terms.on_net && contract.kind() != ContractKind::Purchase {
        return Err(invalid(
            "on_net",
            "Na venda não há imposto retido: o percentual é sobre o valor bruto.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrokeragePatch {
    Remove,
    Set(BrokerageInput),
}

pub fn purchase_delivery(purchase: &Purchase) -> Delivery {
    Delivery {
        origin: CommissionOrigin::Purchase(purchase.id()),
        date: purchase.purchased_on(),
        quantity: purchase.quantity(),
        gross: purchase.value(),
        withheld: purchase.withheld_value().unwrap_or(0),
        alternate: None,
        load: None,
    }
}

/// See [`Delivery::load`].
pub fn load_of(sale: &Sale) -> Option<Uuid> {
    Some(sale.ticket_id().unwrap_or(sale.id()))
}

/// Every origin a live commission of the sale may be under.
pub fn sale_commission_origins(sale: &Sale) -> Vec<CommissionOrigin> {
    std::iter::once(CommissionOrigin::Sale(sale.id()))
        .chain(
            sale.allocations()
                .active()
                .iter()
                .map(|allocation| CommissionOrigin::SaleAllocation(allocation.id())),
        )
        .collect()
}

fn allocation_delivery(sale: &Sale, allocation: &SaleAllocation) -> Delivery {
    Delivery {
        origin: CommissionOrigin::SaleAllocation(allocation.id()),
        date: sale.sold_on(),
        quantity: allocation.quantity(),
        gross: sale.allocation_value(allocation.id()),
        alternate: sale
            .holds_legacy_money(allocation.id())
            .then_some(CommissionOrigin::Sale(sale.id())),
        withheld: 0,
        load: load_of(sale),
    }
}

pub fn sale_delivery(sale: &Sale) -> Delivery {
    match sale.whole_allocation() {
        Some(whole) => allocation_delivery(sale, whole),
        None => Delivery {
            origin: CommissionOrigin::Sale(sale.id()),
            date: sale.sold_on(),
            quantity: sale.quantity(),
            gross: sale.value(),
            alternate: None,
            withheld: 0,
            load: load_of(sale),
        },
    }
}

pub fn contract_sale_delivery(sale: &Sale, contract_id: Uuid) -> Delivery {
    sale.allocations()
        .active()
        .iter()
        .find(|allocation| allocation.target_id() == contract_id)
        .map_or_else(
            || sale_delivery(sale),
            |allocation| allocation_delivery(sale, allocation),
        )
}

pub fn rate_json(rate: CommissionRate) -> serde_json::Value {
    json!({
        "kind": rate.kind().as_str(),
        "value": rate.stored_value(),
    })
}

pub fn brokerage_json(brokerage: Option<&Brokerage>) -> serde_json::Value {
    match brokerage {
        None => serde_json::Value::Null,
        Some(brokerage) => json!({
            "id": brokerage.id(),
            "contract_id": brokerage.contract_id(),
            "broker_id": brokerage.broker_id(),
            "rate": rate_json(brokerage.rate()),
            "due_on": brokerage.due_on(),
            "on_net": brokerage.on_net(),
            "ended_at": brokerage.ended_at(),
            "created_at": brokerage.created_at(),
        }),
    }
}

pub fn with_brokerage(
    mut value: serde_json::Value,
    brokerage: Option<&Brokerage>,
) -> serde_json::Value {
    if let Some(object) = value.as_object_mut() {
        object.insert("brokerage".to_string(), brokerage_json(brokerage));
    }
    value
}

pub fn commission_json(commission: &Commission) -> serde_json::Value {
    json!({
        "id": commission.id(),
        "brokerage_id": commission.brokerage_id(),
        "origin": commission.origin().kind().as_str(),
        "origin_id": commission.origin().id(),
        "earned_on": commission.earned_on(),
        "rate": rate_json(commission.rate()),
        "value": commission.value(),
        "status": commission.status().as_str(),
    })
}

fn reversal_json(reversal: &CommissionReversal) -> serde_json::Value {
    json!({
        "id": reversal.id(),
        "commission_id": reversal.commission_id(),
        "amount": reversal.amount(),
        "reason_code": reversal.reason_code().as_str(),
        "reason": reversal.reason(),
        "reversed_on": reversal.reversed_on(),
        "created_by": reversal.created_by(),
        "offset_id": reversal.offset_id(),
    })
}

fn proposal_json(proposal: &BrokerDebitProposal) -> serde_json::Value {
    json!({
        "id": proposal.id(),
        "commission_id": proposal.commission_id(),
        "commission_reversal_id": proposal.commission_reversal_id(),
        "broker_id": proposal.broker_id(),
        "amount": proposal.amount(),
    })
}

fn first_due_on(title: &Title) -> Option<NaiveDate> {
    title
        .installments()
        .first()
        .map(|installment| installment.due_on())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Unchanged,
    New,
    Changed,
    Deleted,
}

/// How sure it is that the load coming back is a commission's: the same load, the same day, the
/// newest commission.
type Closeness = (bool, bool, DateTime<Utc>);

#[derive(Debug, Clone)]
pub struct Book {
    contract: Contract,
    /// All the contract's, in the order they started, as they were stored.
    brokerages: Vec<Brokerage>,
    brokerage: Brokerage,
    broker_before: Uuid,
    due_before: Option<NaiveDate>,
    state: State,
    commissions: Vec<Commission>,
    stored: HashSet<Uuid>,
    changed: HashSet<Uuid>,
    deleted: Vec<Commission>,
    payable: Option<Title>,
    payable_before: Option<Title>,
    /// The bill as the rest of the commit changed it, before this book took it.
    found: Option<Title>,
    removed_payable: Option<Title>,
    /// What the payable keeps above its live commissions: the settled part of reversed ones, which
    /// it can never go below (ADR 0037 R2 12.3).
    carried: i64,
    /// The commissions reversed now that had something settled.
    overpaid: Vec<CommissionOrigin>,
    reversals: Vec<CommissionReversal>,
    proposals: Vec<BrokerDebitProposal>,
    /// What was proposed before to take back from the broker.
    debits: Debits,
    /// What the broker had forgiven of loads that came back, on their new commissions.
    marks: Vec<CommissionMark>,
    /// When what a load adds to a bill of a closed month is due.
    raises_on: Option<NaiveDate>,
    /// The highest installment a payment of the bill undone since names.
    named: i16,
    /// The months, open when they were read, of the bills a load raises or lowers.
    read_open: Vec<NaiveDate>,
}

/// The payments of a broker's bill undone in a commit, as far as they were for loads undone before.
#[derive(Debug, Default)]
pub struct UndonePayments {
    amount: i64,
    /// The commissions they were marked on.
    marked: HashSet<Uuid>,
    /// What the broker still forgives of the bill without them.
    forgiven: Forgiven,
}

impl UndonePayments {
    pub fn is_none(&self) -> bool {
        self.amount == 0
    }
}

/// What a broker forgives of his bill, and what of it each commission had.
#[derive(Debug, Default)]
struct Forgiven {
    amount: i64,
    marks: Vec<CommissionMark>,
}

impl Forgiven {
    /// What he forgave of loads undone: no money of his to give back. One saved before the marks
    /// were counts whole.
    fn of_undone(&self, commissions: &[Commission]) -> i64 {
        let of_standing: i64 = commissions
            .iter()
            .map(|commission| {
                self.marks
                    .iter()
                    .filter(|mark| mark.commission_id == commission.id())
                    .map(|mark| mark.amount)
                    .sum::<i64>()
                    .min(commission.counted())
            })
            .sum();
        (self.amount - of_standing).max(0)
    }
}

impl Book {
    pub fn start(contract: &Contract, terms: BrokerageTerms) -> Self {
        let brokerage = Brokerage::new(contract.company_id(), contract.id(), terms);
        let mut book = Self {
            contract: contract.clone(),
            brokerages: Vec::new(),
            broker_before: brokerage.broker_id(),
            due_before: brokerage.due_on(),
            brokerage,
            state: State::New,
            commissions: Vec::new(),
            stored: HashSet::new(),
            changed: HashSet::new(),
            deleted: Vec::new(),
            payable: None,
            payable_before: None,
            found: None,
            removed_payable: None,
            carried: 0,
            overpaid: Vec::new(),
            reversals: Vec::new(),
            proposals: Vec::new(),
            debits: Debits::default(),
            marks: Vec::new(),
            raises_on: None,
            named: 0,
            read_open: Vec::new(),
        };
        if let Some(fixed) = Commission::fixed(&book.brokerage) {
            book.add(fixed);
        }
        book
    }

    pub async fn load(
        repositories: &Repositories,
        contract: &Contract,
        brokerage: Brokerage,
    ) -> Result<Self, UseCaseError> {
        let company_id = brokerage.company_id();
        let brokerages = repositories
            .brokerages
            .of_contract(company_id, contract.id())
            .await?;
        let commissions = repositories
            .commissions
            .of_brokerages(company_id, &[brokerage.id()])
            .await?;
        let payable = title_of(
            repositories,
            company_id,
            TitleOrigin::Brokerage(brokerage.id()),
        )
        .await?;
        let carried = payable
            .as_ref()
            .map_or(0, |payable| carried(payable, &commissions));
        let reversed = |commission: &Commission| commission.status() == CommissionStatus::Reversed;
        let debits = if commissions.iter().any(reversed) {
            Debits::load(repositories, company_id, brokerage.id()).await?
        } else {
            Debits::default()
        };
        Ok(Self {
            contract: contract.clone(),
            brokerages,
            stored: commissions.iter().map(Commission::id).collect(),
            commissions,
            broker_before: brokerage.broker_id(),
            due_before: brokerage.due_on(),
            brokerage,
            state: State::Unchanged,
            changed: HashSet::new(),
            deleted: Vec::new(),
            payable_before: payable.clone(),
            payable,
            found: None,
            removed_payable: None,
            carried,
            overpaid: Vec::new(),
            reversals: Vec::new(),
            proposals: Vec::new(),
            debits,
            marks: Vec::new(),
            raises_on: None,
            named: 0,
            read_open: Vec::new(),
        })
    }

    pub fn brokerage(&self) -> &Brokerage {
        &self.brokerage
    }

    /// The broker's bill as this commit already changed it, when it did: what it has settled is read
    /// from there, and the bill is written once. So are the debits.
    pub fn take_changed_bill(&mut self, changes: &mut Changes) {
        self.debits.take_changed(changes);
        let Some(bill_id) = self.payable.as_ref().map(Title::id) else {
            return;
        };
        if let Some(index) = changes
            .titles
            .iter()
            .position(|stored| stored.entity().id() == bill_id)
        {
            let bill = changes.titles.remove(index).entity().clone();
            self.carried = carried(&bill, &self.commissions);
            self.found = Some(bill.clone());
            self.payable = Some(bill);
        }
    }

    /// The payments of the bill undone in `changes` that were for loads undone before them: all of
    /// each but what it marked on commissions that stand, and nothing of a payment made after the
    /// last of those loads was undone.
    pub async fn undone_payments(
        &self,
        repositories: &Repositories,
        changes: &Changes,
    ) -> Result<UndonePayments, UseCaseError> {
        let keeps = self.carried > 0
            || self
                .commissions
                .iter()
                .any(|commission| commission.status() == CommissionStatus::Reverted);
        let Some(bill) = self.payable.as_ref().filter(|_| keeps) else {
            return Ok(UndonePayments::default());
        };
        let (company_id, id) = (self.contract.company_id(), self.brokerage.id());
        let last = repositories
            .commissions
            .last_undone_at(company_id, id)
            .await?;
        let in_time = |made_at: DateTime<Utc>| last.is_none_or(|last| made_at <= last);
        let marks = repositories
            .commissions
            .paid_marks(company_id, &[id])
            .await?;
        let of_standing = |settlement: &Settlement| -> i64 {
            marks
                .iter()
                .filter(|mark| mark.settlement_id == settlement.id())
                .filter(|mark| {
                    self.commissions.iter().any(|commission| {
                        commission.id() == mark.commission_id
                            && commission.status() == CommissionStatus::Earned
                    })
                })
                .map(|mark| mark.amount)
                .sum()
        };
        let mut undone = UndonePayments {
            forgiven: self.forgiven(repositories, &changes.settlements).await?,
            ..UndonePayments::default()
        };
        for settlement in changes
            .settlements
            .iter()
            .map(Stored::entity)
            .filter(|settlement| settlement.title_id() == bill.id() && settlement.is_removed())
        {
            if in_time(settlement.created_at()) {
                undone.amount += settlement.amount() - of_standing(settlement);
                undone.marked.extend(
                    marks
                        .iter()
                        .filter(|mark| mark.settlement_id == settlement.id())
                        .map(|mark| mark.commission_id),
                );
            }
        }
        let changed = changes
            .titles
            .iter()
            .map(Stored::entity)
            .find(|title| title.id() == bill.id());
        undone.amount += bill
            .installments()
            .iter()
            .filter(|installment| {
                installment
                    .reimbursement()
                    .is_some_and(|mark| in_time(mark.created_at))
                    && changed
                        .is_some_and(|title| title.reimbursement_of(installment.number()).is_none())
            })
            .map(Installment::open)
            .sum::<i64>();
        Ok(undone)
    }

    /// What the broker forgives of the bill, without what `undone` takes back.
    async fn forgiven(
        &self,
        repositories: &Repositories,
        undone: &[Stored<Settlement>],
    ) -> Result<Forgiven, UseCaseError> {
        let Some(bill) = self.payable.as_ref().filter(|bill| bill.settled() > 0) else {
            return Ok(Forgiven::default());
        };
        let taken_back = |id: Uuid| {
            undone
                .iter()
                .map(Stored::entity)
                .any(|settlement| settlement.id() == id && settlement.is_removed())
        };
        let settlements: Vec<Settlement> = repositories
            .settlements
            .not_charged_of_titles(bill.company_id(), &[bill.id()])
            .await?
            .into_iter()
            .flat_map(|not_charged| not_charged.settlements)
            .filter(|settlement| !settlement.is_removed() && !taken_back(settlement.id()))
            .collect();
        if settlements.is_empty() {
            return Ok(Forgiven::default());
        }
        let marks = repositories
            .commissions
            .paid_marks(bill.company_id(), &[self.brokerage.id()])
            .await?;
        Ok(Forgiven {
            amount: settlements.iter().map(Settlement::amount).sum(),
            marks: marks
                .iter()
                .chain(&self.marks)
                .filter(|mark| {
                    settlements
                        .iter()
                        .any(|settlement| settlement.id() == mark.settlement_id)
                })
                .copied()
                .collect(),
        })
    }

    /// Whether `changes` undid what was settled on the bill of a debit that waits to be checked.
    pub fn debit_is_freed_by(&self, changes: &Changes) -> bool {
        self.debits.is_freed_by(changes)
    }

    /// Takes the bill a payment undone in `changes` left, and off it what was kept only because of
    /// that payment: `undone`, of loads undone before. The commission of an undone purchase stays
    /// only as far as what is still settled needs it. The debits come down to what the bill still
    /// keeps, less what the broker forgave of loads undone.
    pub fn unpay(
        &mut self,
        undone: &UndonePayments,
        changes: &mut Changes,
    ) -> Result<(), DomainError> {
        let kept = self.carried - undone.amount;
        self.take_changed_bill(changes);
        let needed = (self.held() - self.total()).max(0);
        self.carried = self.carried.min(kept).max(needed);
        let mut open = self.agreed() - self.held();
        for commission in self.commissions.iter_mut().rev() {
            let less = commission.counted().min(open);
            if commission.status() != CommissionStatus::Reverted || less <= 0 {
                continue;
            }
            if less == commission.counted() {
                commission.cancel();
            } else {
                commission.keep(commission.counted() - less);
            }
            open -= less;
            self.changed.insert(commission.id());
        }
        self.debits.level(
            self.carried - undone.forgiven.of_undone(&self.commissions),
            BrokerDebitCause::PaymentUndone,
            &undone.marked,
        )
    }

    /// The broker's bill and the ones of his debits, each as the rest of the commit left it and as
    /// this book leaves it, when they differ.
    pub fn bill_changes(&self) -> Vec<(&Title, &Title)> {
        let after = self.payable.as_ref().or(self.removed_payable.as_ref());
        self.found
            .as_ref()
            .zip(after)
            .into_iter()
            .chain(self.debits.bills())
            .filter(|(before, after)| before != after)
            .collect()
    }

    pub fn broker_id(&self) -> Uuid {
        self.brokerage.broker_id()
    }

    pub fn contract(&self) -> &Contract {
        &self.contract
    }

    pub fn debit(&self, proposal_id: Uuid) -> Option<&BrokerDebit> {
        self.debits.find(proposal_id)
    }

    /// The debits come down to what the bill still keeps of loads undone: a payment undone by a
    /// version that didn't know them left them above it.
    pub async fn recount_debits(
        &mut self,
        repositories: &Repositories,
    ) -> Result<(), UseCaseError> {
        let forgiven = self.forgiven(repositories, &[]).await?;
        let kept = self.carried - forgiven.of_undone(&self.commissions);
        if self.debits.worth() > kept {
            self.debits
                .level(kept, BrokerDebitCause::PaymentUndone, &HashSet::new())?;
        }
        Ok(())
    }

    pub fn contract_id(&self) -> Uuid {
        self.contract.id()
    }

    pub fn commissions(&self) -> &[Commission] {
        &self.commissions
    }

    /// The debits the commissions reversed now propose.
    pub fn proposals(&self) -> &[BrokerDebitProposal] {
        &self.proposals
    }

    /// What the commissions reversed now propose to take back from the broker.
    pub fn proposed_debit(&self) -> i64 {
        self.proposals.iter().map(BrokerDebitProposal::amount).sum()
    }

    pub fn is_live(&self) -> bool {
        self.state != State::Deleted && self.brokerage.is_current()
    }

    pub fn has_settlements(&self) -> bool {
        self.payable.as_ref().is_some_and(Title::has_settlements)
    }

    pub fn paid(&self) -> i64 {
        self.payable.as_ref().map_or(0, Title::settled)
    }

    /// A fixed amount partly paid: what is left is decided by a person when its broker leaves.
    pub fn owes_a_choice(&self) -> bool {
        self.brokerage.rate().is_fixed() && self.has_settlements() && self.paid() < self.agreed()
    }

    /// A broker already paid still has something to receive, loads without a price included.
    fn has_leftover(&self) -> bool {
        self.has_settlements()
            && (self.paid() < self.agreed() || self.commissions.iter().any(Commission::is_pending))
    }

    pub fn total(&self) -> i64 {
        self.commissions.iter().map(Commission::counted).sum()
    }

    /// What the payable is of: the live commissions, and what is kept only because it was paid.
    fn agreed(&self) -> i64 {
        self.total() + self.carried
    }

    fn add(&mut self, commission: Commission) {
        self.changed.insert(commission.id());
        self.commissions.push(commission);
    }

    fn mark_changed(&mut self) {
        if self.state == State::Unchanged {
            self.state = State::Changed;
        }
    }

    fn delivery_index(&self, delivery: &Delivery) -> Option<usize> {
        std::iter::once(delivery.origin)
            .chain(delivery.alternate)
            .find_map(|origin| self.live_index(origin))
    }

    fn live_index(&self, origin: CommissionOrigin) -> Option<usize> {
        self.commissions
            .iter()
            .position(|commission| commission.origin() == origin && commission.status().is_active())
    }

    /// The terms of the broker of that day, when his loads were passed on to this one: they still
    /// value them, so the contract owes no more than before (user, 2026-12-30).
    fn passed_terms(&self, date: NaiveDate) -> Option<BrokerageTerms> {
        let id = self.brokerage.id();
        let day = heirs(&self.brokerages, date).first()?;
        (day.id() != id && earner(&self.brokerages, date)?.id() == id).then(|| day.terms())
    }

    /// What values a load of that day here.
    fn terms_on(&self, date: NaiveDate) -> BrokerageTerms {
        self.passed_terms(date)
            .unwrap_or_else(|| self.brokerage.terms())
    }

    /// The delivery with, in `gross`, the value its percentage is taken on here.
    fn based(&self, delivery: &Delivery) -> Delivery {
        let withheld = if self.terms_on(delivery.date).on_net {
            delivery.withheld
        } else {
            0
        };
        Delivery {
            gross: delivery.gross.map(|gross| gross - withheld),
            withheld: 0,
            ..*delivery
        }
    }

    /// The taxes of a priced purchase changed: a net commission follows them, unless what its broker
    /// keeps was decided when he left. When that would leave the brokerage below what was paid,
    /// nothing changes and the new total is returned.
    pub fn restate(&mut self, delivery: &Delivery) -> Result<Option<i64>, UseCaseError> {
        let Some(index) = self.delivery_index(delivery) else {
            return Ok(None);
        };
        let terms = self.terms_on(delivery.date);
        if !terms.on_net
            || self.brokerage.leftover().is_some()
            || self.commissions[index].is_pending()
        {
            return Ok(None);
        }
        let delivery = self.based(delivery);
        let before = self.commissions[index].clone();
        self.commissions[index].revalue(terms.rate, &delivery)?;
        let total = self.total();
        if total < self.paid() && self.commissions[index].counted() < before.counted() {
            self.commissions[index] = before;
            return Ok(Some(total));
        }
        if self.commissions[index] != before {
            self.changed.insert(before.id());
        }
        Ok(None)
    }

    pub fn earn(&mut self, delivery: &Delivery) -> Result<Option<Commission>, UseCaseError> {
        let rate = self.terms_on(delivery.date).rate;
        let delivery = &self.based(delivery);
        let Some(commission) = Commission::by_rate(&self.brokerage, rate, delivery)? else {
            return Ok(None);
        };
        self.add(commission.clone());
        Ok(Some(commission))
    }

    /// The commission of this broker, who left with a choice, that a load coming back takes again,
    /// and how much of it the choice left to him. The same load's first, then one of its day; one of
    /// another day only when the load would be `his`, since nothing tells a load typed again apart.
    /// One undone at no known moment was undone before he left: the versions that kept none knew no
    /// choice.
    fn returning(
        &self,
        delivery: &Delivery,
        loads: &HashMap<Uuid, CommissionLoad>,
        ended: &[CommissionOrigin],
        his: bool,
    ) -> Option<(Closeness, Uuid, i64)> {
        let left_at = self.brokerage.ended_at()?;
        let undone = |commission: &Commission| {
            let load = loads.get(&commission.id())?;
            let now = ended.contains(&commission.origin());
            let since = now || load.undone_at.is_some_and(|at| at > left_at);
            (now || load.undone).then_some((delivery.load == Some(load.id), since))
        };
        let reversed: i64 = self
            .commissions
            .iter()
            .map(|commission| {
                let lost = commission.status() == CommissionStatus::Reversed
                    && matches!(undone(commission), Some((_, true)));
                let given = commission.created_at() > left_at;
                (i64::from(lost) - i64::from(given)) * commission.value().unwrap_or(0)
            })
            .sum();
        self.commissions
            .iter()
            .filter_map(|commission| {
                let (same_load, since) = undone(commission)?;
                let same_day = commission.earned_on() == delivery.date;
                let value = commission.value()?;
                let purchase = matches!(commission.origin(), CommissionOrigin::Purchase(_));
                let left = match commission.status() {
                    CommissionStatus::Reversed => value.min(reversed),
                    _ => value,
                };
                let takes = match commission.status() {
                    CommissionStatus::Reversed => since && left > 0,
                    CommissionStatus::Canceled => value == 0 || (since && purchase),
                    _ => true,
                };
                let close = same_load || (ended.is_empty() && (same_day || his));
                (takes && close).then_some((
                    (same_load, same_day, commission.created_at()),
                    commission.id(),
                    left,
                ))
            })
            .max()
    }

    /// Gives `left` of a commission back to its broker, on the load that came back: what he was paid
    /// for the one undone, and what he forgave of it, pays it.
    fn give_back(
        &mut self,
        id: Uuid,
        left: i64,
        delivery: &Delivery,
        forgiven: &Forgiven,
    ) -> Result<(), DomainError> {
        let Some(commission) = self
            .commissions
            .iter_mut()
            .find(|commission| commission.id() == id)
        else {
            return Ok(());
        };
        if commission.status() == CommissionStatus::Reversed {
            let again = commission.again(left, delivery);
            self.carried -= left.min(self.carried);
            let of_undone = forgiven.of_undone(&self.commissions);
            let mut back = 0;
            for mark in &forgiven.marks {
                let amount = mark.amount.min(of_undone.min(left) - back);
                if mark.commission_id == id && amount > 0 {
                    back += amount;
                    self.marks.push(CommissionMark {
                        commission_id: again.id(),
                        amount,
                        ..*mark
                    });
                }
            }
            self.add(again);
            self.debits.level(
                self.carried - (of_undone - back),
                BrokerDebitCause::LoadBack,
                &HashSet::from([id]),
            )?;
        } else {
            commission.follow(delivery);
            self.changed.insert(id);
        }
        Ok(())
    }

    pub fn price(&mut self, delivery: &Delivery) -> Result<Option<Commission>, UseCaseError> {
        let (Some(index), Some(gross)) =
            (self.delivery_index(delivery), self.based(delivery).gross)
        else {
            return Ok(None);
        };
        if !self.commissions[index].is_pending() {
            return Ok(None);
        }
        self.commissions[index].price(gross)?;
        let commission = self.commissions[index].clone();
        self.changed.insert(commission.id());
        Ok(Some(commission))
    }

    /// A load that comes back worth `value` to the broker it was of is paid first with what he still
    /// holds of it, which nobody asks back any more: only the rest raises his bill (user,
    /// 2026-12-28).
    async fn pay_with_debits(
        &mut self,
        repositories: &Repositories,
        load: Option<Uuid>,
        value: i64,
    ) -> Result<(), UseCaseError> {
        let value = value.min(self.carried);
        let Some(load) = load.filter(|_| {
            value > 0
                && self.debits.worth() > 0
                && repositories.commissions.pays_loads_with_debits()
        }) else {
            return Ok(());
        };
        let company_id = self.contract.company_id();
        let same: HashSet<Uuid> = repositories
            .commissions
            .loads(company_id, &[self.brokerage.id()])
            .await?
            .into_iter()
            .filter(|(_, undone)| undone.id == load)
            .map(|(commission_id, _)| commission_id)
            .collect();
        let due = self.debits.due_months_of(&same);
        let closed = closed_months(repositories, company_id, &due).await?;
        self.carried -= self.debits.pay_load(value, &same, &closed)?;
        self.read_open
            .extend(due.into_iter().filter(|month| !closed.contains(month)));
        Ok(())
    }

    fn can_take_off(&self, value: i64) -> bool {
        let Some(payable) = &self.payable else {
            return true;
        };
        if value <= 0 {
            return true;
        }
        let after = self.agreed() - value;
        match payable.settled() {
            0 => after >= 0,
            paid => after >= paid,
        }
    }

    fn held(&self) -> i64 {
        self.payable.as_ref().map_or(0, Title::held)
    }

    /// Takes back a delivery's commission (ADR 0037 R2 12.2, 12.3). The payable loses its value
    /// down to what is settled on it; of the rest, what was paid (never what the broker forgave of
    /// loads undone, nor what other debits already ask back) becomes a proposal of his debit.
    fn reverse(
        &mut self,
        origin: CommissionOrigin,
        cause: ReversalCause,
        forgiven: &Forgiven,
    ) -> Result<(), UseCaseError> {
        let Some(index) = self.live_index(origin) else {
            return Ok(());
        };
        self.changed.insert(self.commissions[index].id());
        if self.commissions[index].counted() <= 0 {
            self.commissions[index].cancel();
            return Ok(());
        }
        let mut reversal = self.commissions[index].reverse(cause)?;
        let (held, total) = (self.held(), self.total());
        let over = held - total - self.carried;
        if over > 0 {
            self.carried += over;
            self.overpaid.push(origin);
            reversal.mark_paid();
            let asked = self.debits.worth() + self.proposed_debit();
            let forgiven = forgiven.of_undone(&self.commissions);
            let paid = over.min(held - total - forgiven - asked);
            if paid > 0 {
                self.proposals
                    .push(BrokerDebitProposal::new(&self.brokerage, &reversal, paid));
            }
        }
        self.reversals.push(reversal);
        Ok(())
    }

    fn undo(&mut self, origin: CommissionOrigin) {
        let Some(index) = self.live_index(origin) else {
            return;
        };
        let value = self.commissions[index].counted();
        if self.can_take_off(value) {
            self.commissions[index].cancel();
        } else {
            self.commissions[index].revert();
        }
        self.changed.insert(self.commissions[index].id());
    }

    /// Whether the delivery's commission, reversed now, had something settled.
    pub fn overpaid_on(&self, origin: CommissionOrigin) -> bool {
        self.overpaid.contains(&origin)
    }

    /// Before a paid broker leaves: what stays with him, never below what was paid. It covers his
    /// commissions as a payment does, first what payments marked and then the oldest; the rest is no
    /// longer owed to him, and neither are the loads still without a price. Given up, one of those is
    /// worth nothing for good, also when its load is undone and comes back.
    async fn keep(
        &mut self,
        repositories: &Repositories,
        ports: &Ports,
        actor: &Actor,
        leftover: Leftover,
        replaced: bool,
    ) -> Result<(), UseCaseError> {
        let rest = self.agreed() - leftover.keeps;
        if leftover.keeps < self.paid() || rest < 0 {
            return Err(invalid("keeps", KEEPS_OUT_OF_RANGE));
        }
        if let Some(passes) = leftover.passes
            && !(replaced && passes > 0 && passes <= rest)
        {
            return Err(invalid("passes", PASSES_OUT_OF_RANGE));
        }
        if rest > 0 {
            self.brokerage.leave(match leftover.passes {
                Some(_) => BrokerLeftover::Passed,
                None => BrokerLeftover::Dropped,
            });
        }
        let id = self.brokerage.id();
        let own = self.own_fixed(self.brokerage.rate());
        let marks = repositories
            .commissions
            .paid_marks(self.contract.company_id(), &[id])
            .await?;
        let shares = paid_shares(
            &self.commissions,
            &HashMap::from([(id, leftover.keeps - self.carried)]),
            &marks,
        );
        for commission in &mut self.commissions {
            let share = shares.get(&commission.id()).copied().unwrap_or(0);
            let unpriced = rest > 0 && commission.is_pending();
            if unpriced {
                if leftover.passes.is_none() {
                    commission.price(0)?;
                }
                commission.cancel();
            }
            if unpriced || commission.keep(share) {
                self.changed.insert(commission.id());
            }
        }
        let lowered = self
            .commissions
            .iter()
            .find(|commission| Some(commission.id()) == own)
            .map(Commission::rate);
        if let Some(rate) = lowered {
            self.set_terms(BrokerageTerms {
                rate,
                ..self.brokerage.terms()
            });
        }
        self.settle(repositories, ports, actor).await
    }

    /// The fixed commission the brokerage's own rate made. Any other fixed one was passed on to it.
    fn own_fixed(&self, rate: CommissionRate) -> Option<Uuid> {
        self.commissions
            .iter()
            .find(|commission| {
                rate.is_fixed() && commission.status().is_active() && commission.rate() == rate
            })
            .map(Commission::id)
    }

    fn has_live_commissions(&self) -> bool {
        self.commissions
            .iter()
            .any(|commission| commission.status().is_active())
    }

    /// The months of the commissions a new rate or broker would change.
    fn earned_months(&self) -> Vec<PeriodTouch> {
        self.commissions
            .iter()
            .filter(|commission| commission.status().is_active())
            .map(|commission| {
                PeriodTouch::month(self.contract.company_id(), commission.earned_on())
            })
            .collect()
    }

    pub fn end(&mut self) {
        self.brokerage.end();
        self.mark_changed();
    }

    /// Deletes the brokerage and its commissions. One with a reversed commission is ended instead:
    /// that commission stays, and only the live ones go (ADR 0037 R2 14.3).
    pub fn remove(&mut self) {
        if self
            .commissions
            .iter()
            .any(|commission| commission.status() == CommissionStatus::Reversed)
        {
            self.drop_live(|_| true);
            self.brokerage.leave(BrokerLeftover::Dropped);
            self.end();
        } else {
            self.state = State::Deleted;
            let stored = std::mem::take(&mut self.commissions);
            self.deleted = stored
                .into_iter()
                .filter(|commission| self.stored.contains(&commission.id()))
                .collect();
            self.changed.clear();
        }
        if let Some(mut payable) = self.payable.take() {
            payable.remove();
            self.removed_payable = Some(payable);
        }
    }

    fn drop_live(&mut self, goes: impl Fn(&Commission) -> bool) {
        let (live, ended): (Vec<Commission>, Vec<Commission>) =
            std::mem::take(&mut self.commissions)
                .into_iter()
                .partition(|commission| commission.status().is_active() && goes(commission));
        self.commissions = ended;
        for commission in live {
            self.changed.remove(&commission.id());
            if self.stored.contains(&commission.id()) {
                self.deleted.push(commission);
            }
        }
    }

    fn set_terms(&mut self, terms: BrokerageTerms) {
        self.brokerage.set_terms(terms);
        self.mark_changed();
    }

    async fn retune(
        &mut self,
        repositories: &Repositories,
        terms: BrokerageTerms,
    ) -> Result<(), UseCaseError> {
        let old = self.brokerage.rate();
        let same_basis = self.brokerage.on_net() == terms.on_net;
        self.set_terms(terms);
        let rate = terms.rate;
        if old == rate && same_basis {
            return Ok(());
        }
        let own = self.own_fixed(old);
        let passed_on: HashSet<Uuid> = self
            .commissions
            .iter()
            .filter(|commission| match commission.origin() {
                CommissionOrigin::Fixed => Some(commission.id()) != own,
                _ => self.passed_terms(commission.earned_on()).is_some(),
            })
            .map(Commission::id)
            .collect();
        if old.is_fixed() != rate.is_fixed() {
            self.drop_live(|commission| !passed_on.contains(&commission.id()));
            if rate.is_fixed() {
                if let Some(fixed) = Commission::fixed(&self.brokerage) {
                    self.add(fixed);
                }
            } else {
                for delivery in
                    uncovered_deliveries(repositories, &self.contract, self.brokerage.id()).await?
                {
                    self.earn(&delivery)?;
                }
            }
            return Ok(());
        }
        let deliveries: HashMap<CommissionOrigin, Delivery> = if rate.is_fixed() {
            HashMap::new()
        } else {
            contract_deliveries(repositories, &self.contract)
                .await?
                .into_iter()
                .flat_map(|(delivery, _)| {
                    std::iter::once((delivery.origin, delivery))
                        .chain(delivery.alternate.map(|origin| (origin, delivery)))
                })
                .collect()
        };
        for index in 0..self.commissions.len() {
            let commission = &self.commissions[index];
            if !commission.status().is_active() || passed_on.contains(&commission.id()) {
                continue;
            }
            let delivery = match commission.origin() {
                CommissionOrigin::Fixed => Delivery {
                    origin: CommissionOrigin::Fixed,
                    date: commission.earned_on(),
                    quantity: 0,
                    gross: None,
                    alternate: None,
                    withheld: 0,
                    load: None,
                },
                origin => match deliveries.get(&origin) {
                    Some(delivery) => *delivery,
                    None => continue,
                },
            };
            let delivery = self.based(&delivery);
            self.commissions[index].revalue(rate, &delivery)?;
            let id = self.commissions[index].id();
            self.changed.insert(id);
        }
        Ok(())
    }

    pub fn reconcile(&mut self) -> Result<Option<(NaiveDate, i64)>, UseCaseError> {
        if self.state == State::Deleted {
            return Ok(None);
        }
        let target = self.agreed();
        let broker_id = self.brokerage.broker_id();
        match (self.brokerage.due_on(), self.payable.take()) {
            (Some(due_on), Some(mut payable)) => {
                if target == 0 && !payable.has_settlements() {
                    payable.remove();
                    self.removed_payable = Some(payable);
                    return Ok(None);
                }
                if payable.partner_id() != Some(broker_id) {
                    payable.reassign(broker_id)?;
                }
                let delta = target - payable.amount();
                if self.due_before != Some(due_on) && !payable.has_settlements() {
                    payable.revalue(vec![InstallmentDraft {
                        due_on,
                        amount: target,
                    }])?;
                } else if let Some(raises_on) = self.raises_on.filter(|_| delta > 0) {
                    payable.grow_due(raises_on, delta, self.named)?;
                } else if delta < 0 && payable.installments().len() > 1 {
                    take_off(&mut payable, -delta)?;
                } else if delta != 0 {
                    payable.adjust(delta)?;
                }
                self.payable = Some(payable);
                Ok(None)
            }
            (Some(due_on), None) if target > 0 => Ok(Some((due_on, target))),
            (None, Some(mut payable)) => {
                if payable.has_settlements() {
                    let refusal = payable.settled_refusal();
                    self.payable = Some(payable);
                    return Err(refusal.into());
                }
                payable.remove();
                self.removed_payable = Some(payable);
                Ok(None)
            }
            (_, payable) => {
                self.payable = payable;
                Ok(None)
            }
        }
    }

    pub async fn settle(
        &mut self,
        repositories: &Repositories,
        ports: &Ports,
        actor: &Actor,
    ) -> Result<(), UseCaseError> {
        if let Some((due_on, amount)) = self.reconcile()? {
            let due_on = self.raises_on.unwrap_or(due_on);
            self.payable = Some(
                self.new_payable(repositories, ports, actor, due_on, amount)
                    .await?,
            );
        }
        Ok(())
    }

    /// A load never raises a bill of a closed month (user, 2026-12-30): the difference is due apart,
    /// on the last day of the current month. A month read as open has to be so when this is saved.
    async fn raise_apart(&mut self, repositories: &Repositories) -> Result<(), UseCaseError> {
        let billed = self.payable.as_ref().map_or(0, Title::amount);
        let last = self
            .payable
            .as_ref()
            .and_then(|payable| payable.installments().last());
        let Some(due_on) = last.map(Installment::due_on).or(self.brokerage.due_on()) else {
            return Ok(());
        };
        if self.agreed() <= billed {
            return Ok(());
        }
        let company_id = self.contract.company_id();
        let month = first_of_month(due_on);
        if closed_months(repositories, company_id, &[month])
            .await?
            .is_empty()
        {
            self.read_open.push(month);
            return Ok(());
        }
        self.raises_on = add_months(first_of_month(today()), 1).pred_opt();
        if let Some(payable) = &self.payable {
            self.named = repositories
                .settlements
                .reversed_payments(company_id, payable.id())
                .await?
                .iter()
                .map(Settlement::installment_number)
                .max()
                .unwrap_or(0);
        }
        Ok(())
    }

    async fn new_payable(
        &self,
        repositories: &Repositories,
        ports: &Ports,
        actor: &Actor,
        due_on: NaiveDate,
        amount: i64,
    ) -> Result<Title, UseCaseError> {
        let company_id = self.contract.company_id();
        let category =
            system_category(repositories, actor, SystemCategory::BrokerCommission).await?;
        let description = describe_account(ports, "Comissão de corretagem", &self.contract).await?;
        Ok(generated(GeneratedTitle {
            company_id,
            kind: TitleKind::Payable,
            partner_id: self.brokerage.broker_id(),
            description: &description,
            category_id: category.id(),
            origin: TitleOrigin::Brokerage(self.brokerage.id()),
            installments: vec![InstallmentDraft { due_on, amount }],
        })?)
    }

    fn payable_changed(&self) -> bool {
        self.removed_payable.is_some() || self.payable != self.payable_before
    }

    pub fn has_changes(&self) -> bool {
        self.state != State::Unchanged
            || !self.deleted.is_empty()
            || !self.changed.is_empty()
            || self.payable_changed()
            || self.debits.is_changed()
    }

    /// The due months of the installments of the broker's bill, and of the ones of his debits, whose
    /// open part an act on a delivery lowers, moves or takes away. One that only raises it touches
    /// none: see [`raise_apart`](Self::raise_apart).
    fn lowered_bill_months(&self) -> Vec<PeriodTouch> {
        let own = self.found.as_ref().or(self.payable_before.as_ref());
        let debits = self.debits.bills();
        own.map(|before| (before, self.payable.as_ref()))
            .into_iter()
            .chain(
                debits
                    .map(|(before, after)| (before, Some(after).filter(|bill| !bill.is_removed()))),
            )
            .flat_map(|(before, after)| lowered_months(before, after))
            .collect()
    }

    /// The months of the commissions these changes add, value again, delete or give to another
    /// broker.
    pub fn commission_months(&self) -> Vec<PeriodTouch> {
        let new_broker = self.broker_id() != self.broker_before;
        self.commissions
            .iter()
            .filter(|commission| {
                self.changed.contains(&commission.id())
                    || (new_broker && commission.status().is_active())
            })
            .chain(&self.deleted)
            .map(|commission| {
                PeriodTouch::month(self.contract.company_id(), commission.earned_on())
            })
            .collect()
    }

    /// The months of [`commission_months`](Self::commission_months) and of the due dates of the
    /// broker's bill, old and new, when it changes.
    pub fn touched_months(&self) -> Vec<PeriodTouch> {
        let mut months = self.commission_months();
        if self.payable_changed() {
            months.extend(
                self.payable_before
                    .iter()
                    .chain(&self.payable)
                    .flat_map(due_months),
            );
        }
        months
    }

    pub fn payable(&self) -> Option<&Title> {
        self.payable.as_ref()
    }

    pub fn write(&self, changes: &mut Changes) {
        if !self.has_changes() {
            return;
        }
        match self.state {
            State::New => changes.brokerages.push(Stored::New(self.brokerage.clone())),
            State::Changed => changes
                .brokerages
                .push(Stored::Changed(self.brokerage.clone())),
            State::Deleted => changes.deleted_brokerages.push(self.brokerage.clone()),
            State::Unchanged => {}
        }
        changes
            .deleted_commissions
            .extend(self.deleted.iter().cloned());
        for commission in &self.commissions {
            if !self.changed.contains(&commission.id()) {
                continue;
            }
            if self.stored.contains(&commission.id()) {
                changes
                    .commissions
                    .push(Stored::Changed(commission.clone()));
            } else {
                changes.commissions.push(Stored::New(commission.clone()));
            }
        }
        changes.periods.extend(
            self.reversals
                .iter()
                .map(|reversal| PeriodTouch::month(reversal.company_id(), reversal.reversed_on())),
        );
        changes.periods.extend(
            self.read_open
                .iter()
                .map(|month| PeriodTouch::month(self.contract.company_id(), *month)),
        );
        changes
            .commission_reversals
            .extend(self.reversals.iter().cloned());
        changes
            .broker_debit_proposals
            .extend(self.proposals.iter().cloned());
        if let Some(removed) = &self.removed_payable {
            changes.titles.push(Stored::Changed(removed.clone()));
        }
        if let Some(payable) = &self.payable
            && (!self.overpaid.is_empty() || self.payable != self.payable_before)
        {
            let known = self
                .payable_before
                .as_ref()
                .is_some_and(|before| before.id() == payable.id());
            changes.titles.push(if known {
                Stored::Changed(payable.clone())
            } else {
                Stored::New(payable.clone())
            });
        }
        self.debits.write(changes);
        changes.commission_marks.extend(&self.marks);
        let contract_id = self.contract.id();
        let present = changes
            .contracts
            .iter()
            .any(|stored| stored.entity().id() == contract_id)
            || changes
                .touched_contracts
                .iter()
                .any(|touched| touched.id() == contract_id);
        if !present {
            changes.touched_contracts.push(self.contract.clone());
        }
    }

    /// What the broker before still had to receive and was passed on to this one: the `amount`, and
    /// his loads still without a price, by his rate.
    fn receive(&mut self, amount: i64, before: &Book) {
        self.add(Commission::passed_on(&self.brokerage, amount));
        for commission in &before.commissions {
            if before.changed.contains(&commission.id())
                && commission.status() == CommissionStatus::Canceled
                && commission.value().is_none()
            {
                self.add(commission.passed_to(&self.brokerage));
            }
        }
    }

    fn payable_json(&self) -> serde_json::Value {
        let after = self.payable.as_ref();
        let Some(title) = after
            .or(self.removed_payable.as_ref())
            .filter(|_| self.payable_changed())
        else {
            return serde_json::Value::Null;
        };
        let before = self.payable_before.as_ref();
        let mut value = json!({
            "title_id": title.id(),
            "amount_before": before.map(Title::amount),
            "amount_after": after.map(Title::amount),
            "due_on_before": before.and_then(first_due_on),
            "due_on_after": after.and_then(first_due_on),
        });
        if let Some(raises_on) = self.raises_on.filter(|_| before.is_some()) {
            value["difference_due_on"] = json!(raises_on);
        }
        value
    }

    pub fn json(&self) -> serde_json::Value {
        json!({
            "brokerage": brokerage_json(Some(&self.brokerage)),
            "removed": self.state == State::Deleted,
            "commissions": self
                .commissions
                .iter()
                .filter(|commission| self.changed.contains(&commission.id()))
                .map(commission_json)
                .collect::<Vec<_>>(),
            "removed_commission_ids": self
                .deleted
                .iter()
                .map(Commission::id)
                .collect::<Vec<_>>(),
            "title_id": self
                .payable
                .as_ref()
                .or(self.removed_payable.as_ref())
                .map(Title::id),
            "payable": self.payable_json(),
            "reversals": self.reversals.iter().map(reversal_json).collect::<Vec<_>>(),
            "broker_debit_proposals": self.proposals.iter().map(proposal_json).collect::<Vec<_>>(),
            "broker_debit_changes": self.debits.json(),
        })
    }
}

/// The description of an account with the broker of a contract.
pub async fn describe_account(
    ports: &Ports,
    what: &str,
    contract: &Contract,
) -> Result<String, UseCaseError> {
    let company_id = contract.company_id();
    let product = product_name(ports, company_id, contract.product_id()).await?;
    let harvest = ports
        .harvests
        .find(company_id, &[contract.harvest_id()])
        .await?
        .into_iter()
        .find(|harvest| harvest.id == contract.harvest_id())
        .map(|harvest| harvest.name);
    Ok(describe(
        what,
        contract.kind(),
        product.as_deref(),
        harvest.as_deref(),
    ))
}

fn lowered_months(before: &Title, after: Option<&Title>) -> Vec<PeriodTouch> {
    let after = after.map_or(&[][..], Title::installments);
    let stays = |old: &Installment| {
        after.iter().any(|new| {
            new.number() == old.number()
                && new.due_on() == old.due_on()
                && new.amount() >= old.amount()
        })
    };
    before
        .installments()
        .iter()
        .filter(|old| !stays(old))
        .map(|old| PeriodTouch::month(before.company_id(), old.due_on()))
        .collect()
}

/// Takes `value` off the open part of a bill in several installments, the newest first: what was
/// added after a month closed goes before the closed month's.
pub fn take_off(payable: &mut Title, value: i64) -> Result<(), DomainError> {
    if payable.is_reimbursed() || payable.force_shrink(value, &[])? > 0 {
        return Err(payable.settled_refusal());
    }
    Ok(())
}

/// The book's payable refusal: `paid` when a payment holds it, with the NC-19 text when its payable
/// has a live `creditor_forgave` (#140 A2.5 D2.7, A11.2).
async fn payable_refusal(
    repositories: &Repositories,
    book: &Book,
    paid: UseCaseError,
) -> UseCaseError {
    let ids: Vec<Uuid> = book.payable().map(Title::id).into_iter().collect();
    let refusal = if book.paid() > 0 {
        paid
    } else {
        title_has_reimbursement().into()
    };
    crate::application::usecases::not_charged::origin_guard::settled_refusal(
        repositories,
        book.contract.company_id(),
        &ids,
        refusal,
    )
    .await
}

pub fn books_json(books: &[Book]) -> serde_json::Value {
    json!(books.iter().map(Book::json).collect::<Vec<_>>())
}

pub fn brokers(books: &[Book]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = books.iter().map(Book::broker_id).collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The closed months an act on a delivery may not touch through the brokers' bills. Never for an
/// event, which can't be refused.
pub fn bill_months(books: &[Book]) -> Vec<PeriodTouch> {
    books.iter().flat_map(Book::lowered_bill_months).collect()
}

pub fn write_books(books: &[Book], changes: &mut Changes) {
    for book in books {
        book.write(changes);
    }
}

/// The bills after what deliveries changed.
pub async fn settle_books(
    books: &mut [Book],
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
) -> Result<(), UseCaseError> {
    for book in books.iter_mut() {
        book.raise_apart(repositories).await?;
        book.settle(repositories, ports, actor).await?;
    }
    Ok(())
}

async fn contract_deliveries(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<Vec<(Delivery, bool)>, UseCaseError> {
    let company_id = contract.company_id();
    Ok(match contract.kind() {
        ContractKind::Purchase => repositories
            .purchases
            .of_contract(company_id, contract.id())
            .await?
            .iter()
            .map(|purchase| {
                let undone = matches!(
                    purchase.status(),
                    CommercialStatus::Canceled | CommercialStatus::Reverted
                );
                (purchase_delivery(purchase), !undone)
            })
            .collect(),
        ContractKind::Sale => repositories
            .sales
            .of_contract(company_id, contract.id())
            .await?
            .iter()
            .map(|sale| {
                let share = sale.allocation_of(contract.id()).map(|share| share.id());
                (
                    contract_sale_delivery(sale, contract.id()),
                    sale.stands(share),
                )
            })
            .collect(),
    })
}

/// The contract's deliveries of this brokerage's own days that another doesn't cover, not even with
/// a commission given up or passed on when its broker left. A delivery still active whose own
/// commission was reversed had it taken back by a "Não cobrar", for good: it earns no other. The
/// commission of a load older than its parts is under the load, so there only a "Não cobrar"
/// counts: a load split again has the one of the load reversed too, and owes its part's.
async fn uncovered_deliveries(
    repositories: &Repositories,
    contract: &Contract,
    brokerage_id: Uuid,
) -> Result<Vec<Delivery>, UseCaseError> {
    let company_id = contract.company_id();
    let brokerages = repositories
        .brokerages
        .of_contract(company_id, contract.id())
        .await?;
    let ids: Vec<Uuid> = brokerages.iter().map(Brokerage::id).collect();
    let commissions = if ids.is_empty() {
        Vec::new()
    } else {
        repositories
            .commissions
            .of_brokerages(company_id, &ids)
            .await?
    };
    let reversed: HashSet<CommissionOrigin> = commissions
        .iter()
        .filter(|commission| commission.status() == CommissionStatus::Reversed)
        .map(Commission::origin)
        .collect();
    let not_charged: HashSet<CommissionOrigin> = if reversed.is_empty() {
        HashSet::new()
    } else {
        let taken_back = repositories
            .commissions
            .not_charged(company_id, &ids)
            .await?;
        commissions
            .iter()
            .filter(|commission| taken_back.contains(&commission.id()))
            .map(Commission::origin)
            .collect()
    };
    let others: Vec<&Brokerage> = brokerages
        .iter()
        .filter(|other| other.id() != brokerage_id)
        .collect();
    let active: Vec<&Commission> = commissions
        .iter()
        .filter(|commission| {
            commission.brokerage_id() != brokerage_id && commission.status().is_active()
        })
        .collect();
    let left = |id: Uuid| {
        others
            .iter()
            .any(|other| other.id() == id && other.leftover().is_some())
    };
    let covered: HashSet<CommissionOrigin> = active
        .iter()
        .copied()
        .chain(
            commissions
                .iter()
                .filter(|commission| left(commission.brokerage_id())),
        )
        .map(Commission::origin)
        .collect();
    Ok(contract_deliveries(repositories, contract)
        .await?
        .into_iter()
        .filter(|(delivery, stands)| {
            *stands
                && heirs(&brokerages, delivery.date)
                    .first()
                    .is_some_and(|day| day.id() == brokerage_id)
                && !covered.contains(&delivery.origin)
                && !reversed.contains(&delivery.origin)
                && delivery.alternate.is_none_or(|origin| {
                    !covered.contains(&origin) && !not_charged.contains(&origin)
                })
        })
        .map(|(delivery, _)| delivery)
        .collect())
}

pub async fn current_book(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<Option<Book>, UseCaseError> {
    let current = repositories
        .brokerages
        .current_of(contract.company_id(), &[contract.id()])
        .await?
        .into_iter()
        .next();
    match current {
        Some(brokerage) => Ok(Some(Book::load(repositories, contract, brokerage).await?)),
        None => Ok(None),
    }
}

/// Where the brokerage's book is in `books`, which gets it when it lacks it.
async fn open_book(
    repositories: &Repositories,
    contract: &Contract,
    brokerage: &Brokerage,
    books: &mut Vec<Book>,
) -> Result<usize, UseCaseError> {
    if let Some(index) = books
        .iter()
        .position(|book| book.brokerage.id() == brokerage.id())
    {
        return Ok(index);
    }
    books.push(Book::load(repositories, contract, brokerage.clone()).await?);
    Ok(books.len() - 1)
}

/// Gives a load's commission to whom it is of, in `books`. One that comes back after its broker left
/// with a choice is his again, as far as the choice left it to him: what he was paid for it stays
/// his, and what was passed on or given up is not owed twice. Any other is of its [`earner`].
async fn assign(
    repositories: &Repositories,
    contract: &Contract,
    delivery: &Delivery,
    ended: &[CommissionOrigin],
    books: &mut Vec<Book>,
) -> Result<(), UseCaseError> {
    let company_id = contract.company_id();
    let brokerages = repositories
        .brokerages
        .of_contract(company_id, contract.id())
        .await?;
    let left: Vec<&Brokerage> = brokerages
        .iter()
        .filter(|brokerage| brokerage.leftover().is_some() && !brokerage.rate().is_fixed())
        .collect();
    if !left.is_empty() {
        let ids: Vec<Uuid> = left.iter().map(|brokerage| brokerage.id()).collect();
        let loads = repositories.commissions.loads(company_id, &ids).await?;
        let mut found: Option<(Closeness, Uuid, i64, usize)> = None;
        for brokerage in left {
            let index = open_book(repositories, contract, brokerage, books).await?;
            let his = heirs(&brokerages, delivery.date)
                .iter()
                .any(|heir| heir.id() == brokerage.id());
            let here = books[index].returning(delivery, &loads, ended, his);
            found = found.max(here.map(|(closeness, id, amount)| (closeness, id, amount, index)));
        }
        if let Some((_, id, amount, index)) = found {
            let forgiven = books[index].forgiven(repositories, &[]).await?;
            books[index].give_back(id, amount, delivery, &forgiven)?;
            return Ok(());
        }
    }
    if let Some(brokerage) = earner(&brokerages, delivery.date) {
        let index = open_book(repositories, contract, brokerage, books).await?;
        if let Some(commission) = books[index].earn(delivery)? {
            books[index]
                .pay_with_debits(repositories, delivery.load, commission.counted())
                .await?;
        }
    }
    Ok(())
}

/// The books a load of the contract changes: see [`assign`].
pub async fn earn(
    repositories: &Repositories,
    contract: &Contract,
    delivery: &Delivery,
) -> Result<Vec<Book>, UseCaseError> {
    let earned = [(contract.clone(), *delivery)];
    move_deliveries(repositories, contract.company_id(), &[], None, &earned).await
}

pub async fn books_of_deliveries(
    repositories: &Repositories,
    company_id: Uuid,
    origins: &[CommissionOrigin],
) -> Result<Vec<Book>, UseCaseError> {
    if origins.is_empty() {
        return Ok(Vec::new());
    }
    let mut brokerage_ids: Vec<Uuid> = repositories
        .commissions
        .of_deliveries(company_id, origins)
        .await?
        .iter()
        .filter(|commission| commission.status().is_active())
        .map(Commission::brokerage_id)
        .collect();
    brokerage_ids.sort();
    brokerage_ids.dedup();
    if brokerage_ids.is_empty() {
        return Ok(Vec::new());
    }
    books_of(repositories, company_id, &brokerage_ids).await
}

pub async fn books_of(
    repositories: &Repositories,
    company_id: Uuid,
    brokerage_ids: &[Uuid],
) -> Result<Vec<Book>, UseCaseError> {
    let brokerages = repositories
        .brokerages
        .find_many(company_id, brokerage_ids)
        .await?;
    let mut contract_ids: Vec<Uuid> = brokerages.iter().map(Brokerage::contract_id).collect();
    contract_ids.sort();
    contract_ids.dedup();
    let contracts = repositories
        .contracts
        .find_many(company_id, &contract_ids)
        .await?;
    let mut books = Vec::new();
    for brokerage in brokerages {
        let Some(contract) = contracts
            .iter()
            .find(|contract| contract.id() == brokerage.contract_id())
        else {
            continue;
        };
        books.push(Book::load(repositories, contract, brokerage).await?);
    }
    Ok(books)
}

pub async fn restate(
    repositories: &Repositories,
    company_id: Uuid,
    delivery: &Delivery,
) -> Result<Vec<Book>, UseCaseError> {
    let origins: Vec<CommissionOrigin> = std::iter::once(delivery.origin)
        .chain(delivery.alternate)
        .collect();
    let mut books = books_of_deliveries(repositories, company_id, &origins).await?;
    for book in &mut books {
        if let Some(total) = book.restate(delivery)? {
            return Err(below_paid(repositories, book, total).await);
        }
    }
    books.retain(Book::has_changes);
    Ok(books)
}

pub async fn price(
    repositories: &Repositories,
    company_id: Uuid,
    deliveries: &[Delivery],
) -> Result<Vec<Book>, UseCaseError> {
    let priced: Vec<&Delivery> = deliveries
        .iter()
        .filter(|delivery| delivery.gross.is_some())
        .collect();
    let origins: Vec<CommissionOrigin> = priced
        .iter()
        .flat_map(|delivery| std::iter::once(delivery.origin).chain(delivery.alternate))
        .filter(|origin| origin.id().is_some())
        .collect();
    let mut books = books_of_deliveries(repositories, company_id, &origins).await?;
    for book in &mut books {
        for delivery in &priced {
            if let Some(commission) = book.price(delivery)? {
                book.pay_with_debits(repositories, delivery.load, commission.counted())
                    .await?;
            }
        }
    }
    books.retain(Book::has_changes);
    Ok(books)
}

/// Undoes the commissions of deliveries, under any of the origins each may have. With a cause (a
/// sale's) they are reversed; without one (a purchase's) they are canceled, or reverted when paid.
pub async fn undo(
    repositories: &Repositories,
    company_id: Uuid,
    origins: &[CommissionOrigin],
    cause: Option<ReversalCause>,
) -> Result<Vec<Book>, UseCaseError> {
    move_deliveries(repositories, company_id, origins, cause, &[]).await
}

/// Before the stock undoes deliveries: refused when a broker's bill it would lower is due in a
/// closed month. Writes nothing.
pub async fn refuse_closed_bills(
    repositories: &Repositories,
    company_id: Uuid,
    origins: &[CommissionOrigin],
    cause: Option<ReversalCause>,
) -> Result<(), UseCaseError> {
    let mut books = undo(repositories, company_id, origins, cause).await?;
    for book in &mut books {
        book.reconcile()?;
    }
    refuse_closed(repositories, &bill_months(&books)).await
}

/// Takes the commissions of the deliveries `ended` back in their books.
pub async fn take_back(
    repositories: &Repositories,
    books: &mut [Book],
    ended: &[CommissionOrigin],
    cause: Option<ReversalCause>,
) -> Result<(), UseCaseError> {
    for book in books {
        let forgiven = match cause {
            Some(_) => book.forgiven(repositories, &[]).await?,
            None => Forgiven::default(),
        };
        for origin in ended {
            match cause {
                Some(cause) => book.reverse(*origin, cause, &forgiven)?,
                None => book.undo(*origin),
            }
        }
    }
    Ok(())
}

/// [`undo`] for `ended`, and the commissions `earned` on each contract, in the same books.
pub async fn move_deliveries(
    repositories: &Repositories,
    company_id: Uuid,
    ended: &[CommissionOrigin],
    cause: Option<ReversalCause>,
    earned: &[(Contract, Delivery)],
) -> Result<Vec<Book>, UseCaseError> {
    let ended: Vec<CommissionOrigin> = ended
        .iter()
        .copied()
        .filter(|origin| origin.id().is_some())
        .collect();
    let mut books = books_of_deliveries(repositories, company_id, &ended).await?;
    take_back(repositories, &mut books, &ended, cause).await?;
    for (contract, delivery) in earned {
        assign(repositories, contract, delivery, &ended, &mut books).await?;
    }
    books.retain(Book::has_changes);
    Ok(books)
}

pub async fn register_brokerage(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    contract: &Contract,
    input: &BrokerageInput,
) -> Result<Book, UseCaseError> {
    let terms = input.new_terms()?;
    check_basis(contract, terms)?;
    require_partner(ports, contract.company_id(), terms.broker_id).await?;
    let mut book = Book::start(contract, terms);
    book.settle(repositories, ports, actor).await?;
    Ok(book)
}

pub const CONTRACT_STARTED: &str =
    "O contrato já começou: para incluir um corretor, use outro contrato.";

pub async fn change_brokerage(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    contract: &Contract,
    patch: &BrokeragePatch,
    leftover: Option<Leftover>,
) -> Result<Vec<Book>, UseCaseError> {
    let mut current = current_book(repositories, contract).await?;
    let by_assistant = actor.caller().assistant_connection_id().is_some();
    if current.as_ref().is_some_and(|book| {
        let asks = book.owes_a_choice() || (by_assistant && book.has_leftover());
        (leftover.is_some() || asks) && leaves(book, patch)
    }) {
        let refused = if by_assistant {
            Some(LEFTOVER_ON_SCREEN)
        } else if !(actor.has("title:read") && actor.has("commission:read")) {
            Some(LEFTOVER_NEEDS_BILLS)
        } else {
            leftover.is_none().then_some(LEFTOVER_REQUIRED)
        };
        if let Some(message) = refused {
            return Err(invalid("brokerage_leftover", message));
        }
    }
    if let Some(leftover) = leftover {
        let book = current
            .as_mut()
            .filter(|book| book.has_settlements() && leaves(book, patch))
            .ok_or_else(|| invalid("brokerage_leftover", NO_LEFTOVER))?;
        let replaced = matches!(patch, BrokeragePatch::Set(_));
        book.keep(repositories, ports, actor, leftover, replaced)
            .await?;
    }
    let (input, mut book) = match (patch, current) {
        (BrokeragePatch::Remove, None) => return Ok(Vec::new()),
        (BrokeragePatch::Set(input), None) => {
            if !contract.barter_purchase_ids().is_empty()
                || contract.shortfall().is_some()
                || repositories
                    .contracts
                    .in_use(contract.company_id(), contract.id())
                    .await?
                || has_live_advance(repositories, contract).await?
            {
                return Err(invalid("broker_id", CONTRACT_STARTED));
            }
            let terms = input.new_terms()?;
            check_basis(contract, terms)?;
            require_partner(ports, contract.company_id(), terms.broker_id).await?;
            let mut book = Book::start(contract, terms);
            book.settle(repositories, ports, actor).await?;
            return Ok(vec![book]);
        }
        (BrokeragePatch::Remove, Some(mut book)) => {
            if book.has_settlements() {
                book.end();
            } else {
                book.remove();
            }
            return Ok(vec![book]);
        }
        (BrokeragePatch::Set(input), Some(book)) => (input, book),
    };
    let before = book.brokerage().terms();
    let terms = input.merged(before)?;
    check_basis(contract, terms)?;
    if terms == before {
        return Ok(Vec::new());
    }
    if terms.broker_id != before.broker_id {
        require_partner(ports, contract.company_id(), terms.broker_id).await?;
    }
    let broker_changes = terms.broker_id != before.broker_id;
    let rate_changes = (terms.rate, terms.on_net) != (before.rate, before.on_net)
        && !(before.rate.is_fixed() && terms.rate.is_fixed());
    let choice = (broker_changes || rate_changes) && book.has_live_commissions();
    if !book.has_settlements() {
        let by_machine = actor.user_id().is_none() || by_assistant;
        if choice && by_machine && input.applies_to.is_none() {
            let message = if broker_changes {
                BROKER_CHOICE_REQUIRED
            } else {
                RATE_CHOICE_REQUIRED
            };
            return Err(invalid("brokerage_applies_to", message));
        }
        if !(choice && input.applies_to == Some(AppliesTo::NewLoads)) {
            book.retune(repositories, terms).await?;
            book.settle(repositories, ports, actor).await?;
            return Ok(vec![book]);
        }
    } else if choice
        && input.applies_to == Some(AppliesTo::Unpaid)
        && !(before.rate.is_fixed() && terms.rate.is_fixed())
    {
        refuse_closed(repositories, &book.earned_months()).await?;
        return Err(invalid("brokerage_applies_to", ONLY_NEW_LOADS));
    }
    if book.has_settlements()
        && let (CommissionRate::Fixed(old), CommissionRate::Fixed(new)) = (before.rate, terms.rate)
        && terms.broker_id == before.broker_id
    {
        let amount = book.agreed() - old + new;
        if terms.due_on != before.due_on {
            let months: Vec<PeriodTouch> = [before.due_on, terms.due_on]
                .into_iter()
                .flatten()
                .map(|due_on| PeriodTouch::month(contract.company_id(), due_on))
                .collect();
            refuse_closed(repositories, &months).await?;
            let paid = title_has_settlements().into();
            return Err(payable_refusal(repositories, &book, paid).await);
        }
        if amount < book.paid() {
            refuse_closed(repositories, &book.earned_months()).await?;
            return Err(below_paid(repositories, &book, amount).await);
        }
        book.retune(repositories, terms).await?;
        book.settle(repositories, ports, actor).await?;
        return Ok(vec![book]);
    }
    if terms.rate.is_fixed() && input.rate.is_none() {
        return Err(missing_rate().into());
    }
    if before.due_on.is_none() && book.has_live_commissions() {
        let Some(due_on) = input.previous_due_on else {
            return Err(invalid(
                "brokerage_previous_due_on",
                PREVIOUS_DUE_ON_REQUIRED,
            ));
        };
        let dated = BrokerageTerms {
            due_on: Some(due_on),
            ..before
        };
        book.retune(repositories, dated).await?;
        book.settle(repositories, ports, actor).await?;
    }
    book.end();
    let mut next = Book::start(contract, terms);
    if let Some(amount) = leftover.and_then(|leftover| leftover.passes) {
        next.receive(amount, &book);
    }
    next.settle(repositories, ports, actor).await?;
    Ok(vec![book, next])
}

fn leaves(book: &Book, patch: &BrokeragePatch) -> bool {
    match patch {
        BrokeragePatch::Remove => true,
        BrokeragePatch::Set(input) => input
            .broker_id
            .is_some_and(|broker_id| broker_id != book.brokerage().broker_id()),
    }
}

/// `commission_below_paid`, with the NC-19 text when the amount stays above what was paid with
/// money and only the forgiven part puts it below (#140 A11.2).
async fn below_paid(repositories: &Repositories, book: &Book, amount: i64) -> UseCaseError {
    let forgiven = match book.payable() {
        Some(payable) => match repositories
            .settlements
            .live_not_charged_amount(book.contract.company_id(), payable.id())
            .await
        {
            Ok(forgiven) => forgiven,
            Err(error) => return error.into(),
        },
        None => 0,
    };
    let message = if forgiven > 0 && amount >= book.paid() - forgiven {
        crate::application::usecases::not_charged::origin_guard::NOT_CHARGED_LIVE
    } else {
        COMMISSION_BELOW_PAID
    };
    rule("commission_below_paid", message)
}

/// A commit that would delete a commission linked to a sale's allocation (ADR 0037 R2 8.1) answers
/// why, with the act's `code`; the whole change is undone.
pub fn linked_refusal(code: &'static str) -> impl Fn(RepositoryError) -> UseCaseError {
    move |error| match error {
        RepositoryError::Conflict(name) if name == COMMISSION_LINK_KEY => {
            rule(code, COMMISSION_LINKED)
        }
        other => other.into(),
    }
}

pub async fn remove_brokerages(
    repositories: &Repositories,
    contract: &Contract,
) -> Result<Vec<Book>, UseCaseError> {
    let mut books = Vec::new();
    let mut paid = None;
    for brokerage in repositories
        .brokerages
        .of_contract(contract.company_id(), contract.id())
        .await?
    {
        let mut book = Book::load(repositories, contract, brokerage).await?;
        if paid.is_none() && book.has_settlements() {
            let refusal = rule("title_has_settlements", BROKER_BILL_PAID);
            paid = Some(payable_refusal(repositories, &book, refusal).await);
        }
        book.remove();
        books.push(book);
    }
    let months: Vec<PeriodTouch> = books.iter().flat_map(Book::touched_months).collect();
    refuse_closed(repositories, &months).await?;
    match paid {
        Some(refusal) => Err(refusal),
        None => Ok(books),
    }
}

#[cfg(test)]
mod basis_tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date, sacks};
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;
    use crate::enterprise::value_objects::title_kind::TitleKind;

    #[test]
    fn a_net_percentage_is_taken_on_the_gross_less_the_taxes() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(10_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        for (on_net, wanted) in [(false, 5_000), (true, 4_925)] {
            let mut book = Book::start(
                &contract,
                BrokerageTerms {
                    broker_id: kit.broker,
                    rate: CommissionRate::Percentage(50),
                    due_on: None,
                    on_net,
                },
            );
            let delivery = Delivery {
                origin: CommissionOrigin::Purchase(Uuid::now_v7()),
                date: date("2026-03-10"),
                quantity: sacks(100),
                gross: Some(1_000_000),
                withheld: 15_000,
                alternate: None,
                load: None,
            };

            let commission = book.earn(&delivery).unwrap().unwrap();

            assert_eq!(commission.value(), Some(wanted));
        }
    }

    fn net_book(kit: &Kit) -> (Book, Delivery) {
        let contract = kit.contract(
            ContractKind::Purchase,
            1_000,
            Pricing::Fixed(10_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let mut book = Book::start(
            &contract,
            BrokerageTerms {
                broker_id: kit.broker,
                rate: CommissionRate::Percentage(50),
                due_on: None,
                on_net: true,
            },
        );
        let delivery = Delivery {
            origin: CommissionOrigin::Purchase(Uuid::now_v7()),
            date: date("2026-03-10"),
            quantity: sacks(100),
            gross: Some(1_000_000),
            withheld: 15_000,
            alternate: None,
            load: None,
        };
        book.earn(&delivery).unwrap().unwrap();
        (book, delivery)
    }

    #[test]
    fn taxes_removed_after_a_payment_still_restate_a_net_commission_never_below_the_paid() {
        let kit = Kit::new();
        let (mut book, delivery) = net_book(&kit);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 4_925);
        book.payable = Some(kit.pay(&title, 100));
        let untaxed = Delivery {
            withheld: 0,
            ..delivery
        };

        assert_eq!(book.restate(&untaxed).unwrap(), None);
        assert_eq!(book.total(), 5_000);

        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 5_000);
        book.payable = Some(kit.pay(&title, 5_000));

        assert_eq!(book.restate(&delivery).unwrap(), Some(4_925));
        assert_eq!(book.total(), 5_000);
    }

    #[test]
    fn undoing_a_purchase_takes_off_its_net_commission() {
        let kit = Kit::new();
        let (mut book, delivery) = net_book(&kit);

        book.undo(delivery.origin);

        assert_eq!(book.total(), 0);
    }

    #[test]
    fn a_net_percentage_is_refused_on_a_sale_contract() {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(10_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        let terms = BrokerageTerms {
            broker_id: kit.broker,
            rate: CommissionRate::Percentage(50),
            due_on: None,
            on_net: true,
        };

        assert!(matches!(
            check_basis(&contract, terms),
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "on_net",
                ..
            }))
        ));
    }
}
