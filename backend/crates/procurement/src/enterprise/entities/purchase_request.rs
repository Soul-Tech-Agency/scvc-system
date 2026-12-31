use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use shared_kernel::DomainError;
use uuid::Uuid;

use super::quote::{Quote, QuoteChanges};
use crate::enterprise::value_objects::approval::{Approval, ApprovalDecision};
use crate::enterprise::value_objects::bought::Bought;
use crate::enterprise::value_objects::cancellation::Cancellation;
use crate::enterprise::value_objects::choice::Choice;
use crate::enterprise::value_objects::expense_link::ExpenseLink;
use crate::enterprise::value_objects::mark::Mark;
use crate::enterprise::value_objects::purchase_unit::PurchaseUnit;
use crate::enterprise::value_objects::quantity::Quantity;
use crate::enterprise::value_objects::request_number::RequestNumber;
use crate::enterprise::value_objects::request_status::PurchaseRequestStatus;
use crate::enterprise::value_objects::text::{
    APPROVAL_NOTE, BOUGHT_BY, CANCEL_REASON, CHOICE_REASON, ITEM, NOTES, REQUESTED_BY, STORE_NAME,
};

use PurchaseRequestStatus::{
    Approved, AwaitingApproval, Bought as BoughtStatus, Canceled, Quoting, Rejected, Waiting,
};

pub const PRODUCT_IS_GRAIN: (&str, &str) = (
    "product_is_grain",
    "Um pedido de compra não leva grão: a compra de grão do produtor é registrada em Compras.",
);
const CHOICE_MADE: (&str, &str) = (
    "purchase_request_choice_made",
    "A loja já foi escolhida. Desfaça a escolha antes.",
);
const ALREADY_BOUGHT: (&str, &str) = (
    "purchase_request_bought",
    "O pedido já foi comprado. Desfaça a compra antes.",
);
const CANCELED: (&str, &str) = ("purchase_request_canceled", "O pedido está cancelado.");
const NOT_BOUGHT: (&str, &str) = (
    "purchase_request_not_bought",
    "O pedido ainda não foi comprado.",
);
const APPROVAL_REQUIRED: (&str, &str) = (
    "approval_required",
    "A companhia exige aprovação antes da compra. Escolha a loja e envie para aprovação.",
);
const APPROVAL_NOT_REQUIRED: (&str, &str) = (
    "approval_not_required",
    "A companhia não exige aprovação para esta compra. Marque a compra direto.",
);
const AWAITING_APPROVAL: (&str, &str) = (
    "purchase_request_awaiting_approval",
    "O pedido aguarda aprovação.",
);
const NOT_AWAITING_APPROVAL: (&str, &str) = (
    "purchase_request_not_awaiting_approval",
    "O pedido não está aguardando aprovação.",
);
const NO_CHOICE: (&str, &str) = (
    "purchase_request_no_choice",
    "O pedido não tem loja escolhida.",
);
const CHOICE_NOT_APPROVED: (&str, &str) = (
    "choice_not_approved",
    "Compre na loja aprovada, ou desfaça a escolha antes.",
);
const HAS_EXPENSE: (&str, &str) = (
    "purchase_request_has_expense",
    "O pedido já tem despesa lançada. Desfaça a despesa antes.",
);

pub const TASK_REQUEST_LIMIT: i64 = 20;
pub const TASK_REQUESTS_FULL: (&str, &str) = (
    "task_request_limit",
    "Esta tarefa já tem 20 itens para comprar.",
);
const REQUEST_QUOTE_LIMIT: usize = 30;
const REQUEST_QUOTES_FULL: (&str, &str) = ("request_quote_limit", "Este item já tem 30 cotações.");

pub fn rule((code, message): (&'static str, &str)) -> DomainError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn requested_on(date: NaiveDate, today: NaiveDate) -> Result<NaiveDate, DomainError> {
    if date > today {
        return Err(invalid(
            "requested_on",
            "A data do pedido não pode ser futura.",
        ));
    }
    Ok(date)
}

fn bought_on(date: NaiveDate, today: NaiveDate) -> Result<NaiveDate, DomainError> {
    if date > today {
        return Err(invalid(
            "bought_on",
            "A data da compra não pode ser futura.",
        ));
    }
    Ok(date)
}

fn quantity(value: Option<Decimal>) -> Result<Quantity, DomainError> {
    Quantity::new(
        value.ok_or_else(|| invalid("quantity", "Informe uma quantidade maior que zero."))?,
    )
}

fn unit(value: Option<&str>) -> Result<PurchaseUnit, DomainError> {
    value
        .ok_or_else(|| invalid("unit", "Escolha uma unidade da lista."))?
        .parse()
}

pub struct RequestInput {
    pub task_id: Option<Uuid>,
    pub requested_on: Option<NaiveDate>,
    pub item: Option<String>,
    pub product_id: Option<Uuid>,
    pub quantity: Option<Decimal>,
    pub unit: Option<String>,
    pub requested_by: Option<String>,
    pub notes: Option<String>,
}

#[derive(Default)]
pub struct RequestChanges {
    pub requested_on: Option<NaiveDate>,
    pub item: Option<String>,
    pub product_id: Option<Option<Uuid>>,
    pub quantity: Option<Decimal>,
    pub unit: Option<String>,
    pub requested_by: Option<String>,
    pub notes: Option<Option<String>>,
    pub bought_on: Option<NaiveDate>,
    pub bought_by: Option<String>,
}

#[derive(Default)]
pub struct Selection {
    pub quote_id: Option<Uuid>,
    pub store_name: Option<String>,
    pub amount: Option<i64>,
    pub reason: Option<String>,
}

pub struct Purchase {
    pub selection: Selection,
    pub bought_on: Option<NaiveDate>,
    pub bought_by: Option<String>,
}

pub struct RestoredPurchaseRequest {
    pub id: Uuid,
    pub company_id: Uuid,
    pub task_id: Option<Uuid>,
    pub number: RequestNumber,
    pub requested_on: NaiveDate,
    pub item: String,
    pub product_id: Option<Uuid>,
    pub quantity: Decimal,
    pub unit: PurchaseUnit,
    pub requested_by: String,
    pub notes: Option<String>,
    pub status: PurchaseRequestStatus,
    pub quotes: Vec<Quote>,
    pub mark: Option<Mark>,
    pub choice: Option<Choice>,
    pub approval: Option<Approval>,
    pub approval_refused: bool,
    pub bought: Option<Bought>,
    pub cancellation: Option<Cancellation>,
    pub expense: Option<ExpenseLink>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseRequest {
    id: Uuid,
    company_id: Uuid,
    task_id: Option<Uuid>,
    number: RequestNumber,
    requested_on: NaiveDate,
    item: String,
    product_id: Option<Uuid>,
    quantity: Quantity,
    unit: PurchaseUnit,
    requested_by: String,
    notes: Option<String>,
    status: PurchaseRequestStatus,
    quotes: Vec<Quote>,
    totals: Vec<i64>,
    mark: Option<Mark>,
    choice: Option<Choice>,
    approval: Option<Approval>,
    approval_refused: bool,
    bought: Option<Bought>,
    cancellation: Option<Cancellation>,
    expense: Option<ExpenseLink>,
    version: i64,
    created_at: DateTime<Utc>,
}

struct TotalRules {
    field: &'static str,
    too_large: &'static str,
    zero: &'static str,
}

const QUOTE_TOTAL: TotalRules = TotalRules {
    field: "product_unit_price",
    too_large: "O total desta cotação passa do limite. Confira a quantidade e os preços.",
    zero: "O total desta cotação fica em R$ 0,00. Confira a quantidade e os preços.",
};

const QUANTITY_TOTAL: TotalRules = TotalRules {
    field: "quantity",
    too_large: "Com essa quantidade, o total de uma cotação passa do limite. Confira a quantidade e os preços.",
    zero: "Com essa quantidade, o total de uma cotação fica em R$ 0,00. Confira a quantidade e os preços.",
};

fn priced(quote: &Quote, quantity: Quantity, rules: &TotalRules) -> Result<i64, DomainError> {
    if quote.goods_total(quantity) == Some(0) {
        return Err(invalid(rules.field, rules.zero));
    }
    quote
        .total(quantity)
        .ok_or_else(|| invalid(rules.field, rules.too_large))
}

impl PurchaseRequest {
    pub fn new(
        company_id: Uuid,
        number: RequestNumber,
        input: RequestInput,
        today: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let item = ITEM.required(input.item.as_deref())?;
        let quantity = quantity(input.quantity)?;
        let unit = unit(input.unit.as_deref())?;
        let requested_by = REQUESTED_BY.required(input.requested_by.as_deref())?;
        let requested_on = requested_on(input.requested_on.unwrap_or(today), today)?;
        let notes = NOTES.optional(input.notes.as_deref())?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            task_id: input.task_id,
            number,
            requested_on,
            item,
            product_id: input.product_id,
            quantity,
            unit,
            requested_by,
            notes,
            status: Waiting,
            quotes: Vec::new(),
            totals: Vec::new(),
            mark: None,
            choice: None,
            approval: None,
            approval_refused: false,
            bought: None,
            cancellation: None,
            expense: None,
            version: 0,
            created_at: now,
        })
    }

    pub fn restore(data: RestoredPurchaseRequest) -> Result<Self, DomainError> {
        let quantity = Quantity::new(data.quantity)?;
        let totals = data
            .quotes
            .iter()
            .map(|quote| {
                quote
                    .total(quantity)
                    .ok_or_else(|| invalid(QUANTITY_TOTAL.field, QUANTITY_TOTAL.too_large))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let request = Self {
            id: data.id,
            company_id: data.company_id,
            task_id: data.task_id,
            number: data.number,
            requested_on: data.requested_on,
            item: data.item,
            product_id: data.product_id,
            quantity,
            unit: data.unit,
            requested_by: data.requested_by,
            notes: data.notes,
            status: data.status,
            quotes: data.quotes,
            totals,
            mark: data.mark,
            choice: data.choice,
            approval: data.approval,
            approval_refused: data.approval_refused || data.status == Rejected,
            bought: data.bought,
            cancellation: data.cancellation,
            expense: data.expense,
            version: data.version,
            created_at: data.created_at,
        };
        let mark_is_known = request
            .mark
            .as_ref()
            .is_none_or(|mark| request.quote(mark.quote_id()).is_some());
        if !mark_is_known || !request.is_consistent() {
            return Err(invalid(
                "status",
                "A situação do pedido não confere com os seus dados.",
            ));
        }
        Ok(request)
    }

    fn is_consistent(&self) -> bool {
        let decision = self.approval.as_ref().map(Approval::decision);
        let open = self.bought.is_none() && self.cancellation.is_none();
        match self.status {
            Waiting => {
                open && self.quotes.is_empty() && self.choice.is_none() && decision.is_none()
            }
            Quoting => {
                open && !self.quotes.is_empty() && self.choice.is_none() && decision.is_none()
            }
            AwaitingApproval => open && self.choice.is_some() && decision.is_none(),
            Approved => {
                open && self.choice.is_some() && decision == Some(ApprovalDecision::Approved)
            }
            Rejected => {
                open && self.choice.is_none() && decision == Some(ApprovalDecision::Rejected)
            }
            BoughtStatus => {
                self.cancellation.is_none() && self.choice.is_some() && self.bought.is_some()
            }
            Canceled => self.cancellation.is_some() && self.bought.is_none(),
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn task_id(&self) -> Option<Uuid> {
        self.task_id
    }

    pub fn number(&self) -> RequestNumber {
        self.number
    }

    pub fn requested_on(&self) -> NaiveDate {
        self.requested_on
    }

    pub fn item(&self) -> &str {
        &self.item
    }

    pub fn product_id(&self) -> Option<Uuid> {
        self.product_id
    }

    pub fn quantity(&self) -> Quantity {
        self.quantity
    }

    pub fn unit(&self) -> PurchaseUnit {
        self.unit
    }

    pub fn requested_by(&self) -> &str {
        &self.requested_by
    }

    pub fn notes(&self) -> Option<&str> {
        self.notes.as_deref()
    }

    pub fn status(&self) -> PurchaseRequestStatus {
        self.status
    }

    pub fn quotes(&self) -> &[Quote] {
        &self.quotes
    }

    pub fn mark(&self) -> Option<&Mark> {
        self.mark.as_ref()
    }

    pub fn choice(&self) -> Option<&Choice> {
        self.choice.as_ref()
    }

    pub fn approval(&self) -> Option<&Approval> {
        self.approval.as_ref()
    }

    pub fn approval_refused(&self) -> bool {
        self.approval_refused
    }

    pub fn bought(&self) -> Option<&Bought> {
        self.bought.as_ref()
    }

    pub fn cancellation(&self) -> Option<&Cancellation> {
        self.cancellation.as_ref()
    }

    pub fn expense(&self) -> Option<&ExpenseLink> {
        self.expense.as_ref()
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn quote(&self, id: Uuid) -> Option<&Quote> {
        self.quotes.iter().find(|quote| quote.id() == id)
    }

    pub fn quote_totals(&self) -> impl Iterator<Item = (&Quote, i64)> {
        self.quotes.iter().zip(self.totals.iter().copied())
    }

    pub fn total_of(&self, quote: &Quote) -> Option<i64> {
        self.quotes
            .iter()
            .position(|stored| stored.id() == quote.id())
            .and_then(|index| self.totals.get(index).copied())
    }

    pub fn lowest_total(&self) -> Option<i64> {
        self.totals.iter().copied().min()
    }

    pub fn is_lowest(&self, quote: &Quote) -> bool {
        self.total_of(quote)
            .is_some_and(|total| self.lowest_total() == Some(total))
    }

    pub fn choice_is_lowest(&self) -> Option<bool> {
        self.choice
            .as_ref()
            .and_then(Choice::quote_id)
            .and_then(|id| self.quote(id))
            .map(|quote| self.is_lowest(quote))
    }

    pub fn pending_expense(&self) -> bool {
        self.status == BoughtStatus && !self.expense.as_ref().is_some_and(ExpenseLink::recorded)
    }

    pub fn saved(&mut self) {
        self.version += 1;
    }

    pub fn renumber(&mut self, number: RequestNumber) {
        if self.version == 0 {
            self.number = number;
        }
    }

    pub fn check_open(&self) -> Result<(), DomainError> {
        match self.status {
            Waiting | Quoting | Rejected => Ok(()),
            AwaitingApproval | Approved => Err(rule(CHOICE_MADE)),
            BoughtStatus => Err(rule(ALREADY_BOUGHT)),
            Canceled => Err(rule(CANCELED)),
        }
    }

    pub fn check_not_canceled(&self) -> Result<(), DomainError> {
        if self.status == Canceled {
            return Err(rule(CANCELED));
        }
        Ok(())
    }

    pub fn update(
        &mut self,
        changes: RequestChanges,
        today: NaiveDate,
    ) -> Result<bool, DomainError> {
        if self.status == Canceled {
            return Err(rule(CANCELED));
        }
        let new_requested_on = changes
            .requested_on
            .map(|date| requested_on(date, today))
            .transpose()?;
        let item = changes
            .item
            .as_deref()
            .map(|item| ITEM.required(Some(item)))
            .transpose()?;
        let new_quantity = changes.quantity.map(Quantity::new).transpose()?;
        let new_unit = changes
            .unit
            .as_deref()
            .map(str::parse::<PurchaseUnit>)
            .transpose()?;
        let requested_by = changes
            .requested_by
            .as_deref()
            .map(|name| REQUESTED_BY.required(Some(name)))
            .transpose()?;
        let notes = changes
            .notes
            .map(|notes| NOTES.optional(notes.as_deref()))
            .transpose()?;
        let new_bought_on = changes
            .bought_on
            .map(|date| bought_on(date, today))
            .transpose()?;
        let bought_by = changes
            .bought_by
            .as_deref()
            .map(|name| BOUGHT_BY.required(Some(name)))
            .transpose()?;

        let core_changed = item.as_ref().is_some_and(|item| *item != self.item)
            || changes
                .product_id
                .is_some_and(|product_id| product_id != self.product_id)
            || new_quantity.is_some_and(|quantity| quantity != self.quantity)
            || new_unit.is_some_and(|unit| unit != self.unit);
        let details_changed = new_requested_on.is_some_and(|date| date != self.requested_on)
            || requested_by
                .as_ref()
                .is_some_and(|name| *name != self.requested_by)
            || notes.as_ref().is_some_and(|notes| *notes != self.notes);
        let purchase_changed = match &self.bought {
            Some(bought) => {
                new_bought_on.is_some_and(|date| date != bought.bought_on())
                    || bought_by
                        .as_ref()
                        .is_some_and(|name| name != bought.bought_by())
            }
            None => new_bought_on.is_some() || bought_by.is_some(),
        };
        if !(core_changed || details_changed || purchase_changed) {
            return Ok(false);
        }
        if core_changed {
            self.check_open()?;
        }
        if purchase_changed && self.status != BoughtStatus {
            return Err(rule(NOT_BOUGHT));
        }
        let totals = new_quantity
            .map(|quantity| {
                self.quotes
                    .iter()
                    .map(|quote| priced(quote, quantity, &QUANTITY_TOTAL))
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()?;

        if let Some(item) = item {
            self.item = item;
        }
        if let Some(product_id) = changes.product_id {
            self.product_id = product_id;
        }
        if let Some(quantity) = new_quantity {
            self.quantity = quantity;
        }
        if let Some(totals) = totals {
            let marked = self.marked_index();
            if marked.is_some_and(|index| self.totals.get(index) != totals.get(index)) {
                self.mark = None;
            }
            self.totals = totals;
        }
        if let Some(unit) = new_unit {
            self.unit = unit;
        }
        if let Some(date) = new_requested_on {
            self.requested_on = date;
        }
        if let Some(name) = requested_by {
            self.requested_by = name;
        }
        if let Some(notes) = notes {
            self.notes = notes;
        }
        if let Some(bought) = &self.bought {
            self.bought = Some(Bought::new(
                new_bought_on.unwrap_or(bought.bought_on()),
                bought_by.unwrap_or_else(|| bought.bought_by().to_string()),
            ));
        }
        Ok(true)
    }

    pub fn check_room_for_quote(&self) -> Result<(), DomainError> {
        if self.quotes.len() >= REQUEST_QUOTE_LIMIT {
            return Err(rule(REQUEST_QUOTES_FULL));
        }
        Ok(())
    }

    pub fn add_quote(&mut self, quote: Quote) -> Result<(), DomainError> {
        self.check_open()?;
        let total = priced(&quote, self.quantity, &QUOTE_TOTAL)?;
        self.quotes.push(quote);
        self.totals.push(total);
        if self.status == Waiting {
            self.status = Quoting;
        }
        Ok(())
    }

    fn position(&self, quote_id: Uuid) -> Result<usize, DomainError> {
        self.quotes
            .iter()
            .position(|quote| quote.id() == quote_id)
            .ok_or_else(|| invalid("quote_id", "Escolha uma das cotações do pedido."))
    }

    pub fn change_quote(
        &mut self,
        quote_id: Uuid,
        changes: &QuoteChanges,
    ) -> Result<bool, DomainError> {
        self.check_open()?;
        let index = self.position(quote_id)?;
        let mut changed = self.quotes[index].clone();
        let differs = changed.change(changes)?;
        let total = priced(&changed, self.quantity, &QUOTE_TOTAL)?;
        let another_offer =
            changed.store_name() != self.quotes[index].store_name() || total != self.totals[index];
        if another_offer && self.marked_index() == Some(index) {
            self.mark = None;
        }
        self.quotes[index] = changed;
        self.totals[index] = total;
        Ok(differs)
    }

    pub fn remove_quote(&mut self, quote_id: Uuid) -> Result<Quote, DomainError> {
        self.check_open()?;
        let index = self.position(quote_id)?;
        if self.marked_index() == Some(index) {
            self.mark = None;
        }
        let removed = self.quotes.remove(index);
        self.totals.remove(index);
        if self.status == Quoting && self.quotes.is_empty() {
            self.status = Waiting;
        }
        Ok(removed)
    }

    fn marked_index(&self) -> Option<usize> {
        let marked = self.mark.as_ref()?.quote_id();
        self.quotes.iter().position(|quote| quote.id() == marked)
    }

    pub fn mark_quote(
        &mut self,
        quote_id: Uuid,
        reason: Option<&str>,
        marked_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<bool, DomainError> {
        self.check_open()?;
        self.position(quote_id)?;
        let reason = CHOICE_REASON.optional(reason)?;
        let same = self
            .mark
            .as_ref()
            .is_some_and(|mark| mark.quote_id() == quote_id && mark.reason() == reason.as_deref());
        if same {
            return Ok(false);
        }
        self.mark = Some(Mark::new(quote_id, reason, marked_by, now));
        Ok(true)
    }

    pub fn unmark(&mut self) -> Result<bool, DomainError> {
        self.check_open()?;
        Ok(self.mark.take().is_some())
    }

    fn take_choice(&mut self, choice: Choice) {
        if self
            .mark
            .as_ref()
            .is_some_and(|mark| Some(mark.quote_id()) != choice.quote_id())
        {
            self.mark = None;
        }
        self.choice = Some(choice);
    }

    fn select(
        &self,
        selection: &Selection,
        chosen_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<Choice, DomainError> {
        let (quote_id, store_name, amount) = if self.quotes.is_empty() {
            if selection.quote_id.is_some() {
                return Err(invalid("quote_id", "Escolha uma das cotações do pedido."));
            }
            let store_name = STORE_NAME.required(selection.store_name.as_deref())?;
            let amount = selection
                .amount
                .filter(|amount| *amount > 0)
                .ok_or_else(|| invalid("amount", "Informe o valor da compra."))?;
            (None, store_name, amount)
        } else {
            let (quote, total) = selection
                .quote_id
                .and_then(|id| self.quote_totals().find(|(quote, _)| quote.id() == id))
                .ok_or_else(|| invalid("quote_id", "Escolha uma das cotações do pedido."))?;
            (Some(quote.id()), quote.store_name().to_string(), total)
        };
        let above_lowest =
            quote_id.is_some() && self.lowest_total().is_some_and(|lowest| amount > lowest);
        let reason = if above_lowest {
            Some(CHOICE_REASON.required(selection.reason.as_deref())?)
        } else {
            CHOICE_REASON.optional(selection.reason.as_deref())?
        };
        Choice::new(quote_id, store_name, amount, reason, chosen_by, now)
    }

    pub fn amount_of(&self, selection: &Selection) -> Option<i64> {
        if self.quotes.is_empty() {
            return selection.amount;
        }
        selection
            .quote_id
            .and_then(|id| self.quote(id))
            .and_then(|quote| self.total_of(quote))
    }

    pub fn amount_to_approve(&self, selection: &Selection) -> Option<i64> {
        if self.approval_refused {
            return None;
        }
        self.amount_of(selection)
    }

    pub fn check_choose(&self, approval_required: bool) -> Result<(), DomainError> {
        self.check_open()?;
        if !approval_required {
            return Err(rule(APPROVAL_NOT_REQUIRED));
        }
        Ok(())
    }

    pub fn choose(
        &mut self,
        selection: &Selection,
        approval_required: bool,
        chosen_by: Option<Uuid>,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.check_choose(approval_required)?;
        let choice = self.select(selection, chosen_by, now)?;
        self.take_choice(choice);
        self.approval = None;
        self.status = AwaitingApproval;
        Ok(())
    }

    pub fn undo_choice(&mut self) -> Result<(), DomainError> {
        match self.status {
            AwaitingApproval | Approved => {
                self.choice = None;
                self.approval = None;
                self.status = self.status_without_choice();
                Ok(())
            }
            Waiting | Quoting | Rejected => Err(rule(NO_CHOICE)),
            BoughtStatus => Err(rule(ALREADY_BOUGHT)),
            Canceled => Err(rule(CANCELED)),
        }
    }

    fn status_without_choice(&self) -> PurchaseRequestStatus {
        if self.quotes.is_empty() {
            Waiting
        } else {
            Quoting
        }
    }

    fn awaiting_choice(&self) -> Result<Choice, DomainError> {
        if self.status == Canceled {
            return Err(rule(CANCELED));
        }
        if self.status != AwaitingApproval {
            return Err(rule(NOT_AWAITING_APPROVAL));
        }
        self.choice
            .clone()
            .ok_or_else(|| rule(NOT_AWAITING_APPROVAL))
    }

    pub fn approve(
        &mut self,
        note: Option<&str>,
        decided_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Choice, DomainError> {
        let choice = self.awaiting_choice()?;
        let note = APPROVAL_NOTE.optional(note)?;
        self.approval = Some(Approval::of(
            ApprovalDecision::Approved,
            &choice,
            note,
            decided_by,
            now,
        ));
        self.status = Approved;
        Ok(choice)
    }

    pub fn reject(
        &mut self,
        note: Option<&str>,
        decided_by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Choice, DomainError> {
        let choice = self.awaiting_choice()?;
        let note = APPROVAL_NOTE.optional(note)?;
        self.approval = Some(Approval::of(
            ApprovalDecision::Rejected,
            &choice,
            note,
            decided_by,
            now,
        ));
        self.choice = None;
        self.approval_refused = true;
        self.status = Rejected;
        Ok(choice)
    }

    pub fn check_buy(&self, approval_required: bool) -> Result<(), DomainError> {
        match self.status {
            Waiting | Quoting | Rejected if approval_required => Err(rule(APPROVAL_REQUIRED)),
            Waiting | Quoting | Rejected | Approved => Ok(()),
            AwaitingApproval => Err(rule(AWAITING_APPROVAL)),
            BoughtStatus => Err(rule(ALREADY_BOUGHT)),
            Canceled => Err(rule(CANCELED)),
        }
    }

    pub fn buys_approved_choice(&self) -> bool {
        self.status == Approved
    }

    fn check_approved(&self, selection: &Selection) -> Result<Choice, DomainError> {
        let choice = self
            .choice
            .clone()
            .ok_or_else(|| rule(CHOICE_NOT_APPROVED))?;
        let store_name = STORE_NAME.optional(selection.store_name.as_deref())?;
        let differs = selection
            .quote_id
            .is_some_and(|id| Some(id) != choice.quote_id())
            || store_name
                .as_deref()
                .is_some_and(|name| name != choice.store_name())
            || selection
                .amount
                .is_some_and(|amount| amount != choice.amount());
        if differs {
            return Err(rule(CHOICE_NOT_APPROVED));
        }
        Ok(choice)
    }

    pub fn buy(
        &mut self,
        purchase: &Purchase,
        approval_required: bool,
        chosen_by: Option<Uuid>,
        today: NaiveDate,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.check_buy(approval_required)?;
        let choice = if self.buys_approved_choice() {
            self.check_approved(&purchase.selection)?
        } else {
            self.select(&purchase.selection, chosen_by, now)?
        };
        let date = bought_on(purchase.bought_on.unwrap_or(today), today)?;
        let bought_by = BOUGHT_BY.required(purchase.bought_by.as_deref())?;
        if !self.buys_approved_choice() {
            self.approval = None;
        }
        self.take_choice(choice);
        self.bought = Some(Bought::new(date, bought_by));
        self.status = BoughtStatus;
        Ok(())
    }

    pub fn undo_buy(&mut self) -> Result<(), DomainError> {
        match self.status {
            BoughtStatus => {
                if self.expense.as_ref().is_some_and(ExpenseLink::recorded) {
                    return Err(rule(HAS_EXPENSE));
                }
                self.bought = None;
                let approved = self
                    .approval
                    .as_ref()
                    .is_some_and(|approval| approval.decision() == ApprovalDecision::Approved);
                if approved {
                    self.status = Approved;
                } else {
                    self.choice = None;
                    self.approval = None;
                    self.status = self.status_without_choice();
                }
                Ok(())
            }
            Canceled => Err(rule(CANCELED)),
            _ => Err(rule(NOT_BOUGHT)),
        }
    }

    pub fn cancel(&mut self, reason: Option<&str>, now: DateTime<Utc>) -> Result<(), DomainError> {
        match self.status {
            BoughtStatus => return Err(rule(ALREADY_BOUGHT)),
            Canceled => return Err(rule(CANCELED)),
            _ => {}
        }
        let reason = CANCEL_REASON.required(reason)?;
        self.cancellation = Some(Cancellation::new(reason, now));
        self.status = Canceled;
        Ok(())
    }

    pub fn record_expense(&mut self, link: ExpenseLink) -> bool {
        let replace = match &self.expense {
            None => true,
            Some(stored) => link.replaces(stored),
        };
        if !replace || self.expense.as_ref() == Some(&link) {
            return false;
        }
        self.expense = Some(link);
        true
    }
}

#[cfg(test)]
mod tests;
